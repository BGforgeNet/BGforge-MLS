/** Deferred BAM projections. Immutable source handles are shared by editable snapshots. */
import { defaultCore, type CoreSource, type ImageMetadata } from "@bgforge/binary/core";
import { modelInput, packetFrames, packetPalette } from "./core.ts";
import { type Animation, type Frame, type IndexedAnimation, type Rgba, emptyPalette } from "./model/animation.ts";
import { directionLayoutOf, interpretIeDirections } from "./model/ie-direction.ts";
import { openBamMetadata } from "./ie-core.ts";

interface Backing {
    metadata: ImageMetadata;
    references: number;
}
interface Source {
    backing: Backing;
    backings: Set<Backing>;
    active: boolean;
    palette?: Rgba[];
}
interface PendingFrame {
    backing: Backing;
    index: number;
}
const sources = new WeakMap<Animation, Source>();
const pending = new WeakMap<Frame, PendingFrame>();
const origins = new WeakMap<Frame, PendingFrame>();
function ownedPixels(frame: Frame, pixels: Uint8Array): void {
    Object.defineProperty(frame, "pixels", { value: pixels, writable: true, configurable: true, enumerable: true });
    pending.delete(frame);
}
function geometry(frame: Omit<Frame, "pixels">): Omit<Frame, "pixels" | "rawEncoding"> {
    return {
        width: frame.width,
        height: frame.height,
        offsetX: frame.offsetX,
        offsetY: frame.offsetY,
        rleEncoded: frame.rleEncoded,
    };
}
function lazyFrame(shape: Omit<Frame, "pixels">, backing: Backing, index: number): Frame {
    const frame = new RetainedFrame(shape);
    const origin = { backing, index };
    pending.set(frame, origin);
    origins.set(frame, origin);
    return frame;
}
class RetainedFrame implements Frame {
    width: number;
    height: number;
    offsetX: number;
    offsetY: number;
    rleEncoded: boolean;
    constructor(shape: Omit<Frame, "pixels">) {
        this.width = shape.width;
        this.height = shape.height;
        this.offsetX = shape.offsetX;
        this.offsetY = shape.offsetY;
        this.rleEncoded = shape.rleEncoded ?? false;
    }
    get pixels(): Uint8Array {
        const { backing, index } = origins.get(this)!;
        if (!backing.references) throw new Error("BAM source has been released");
        const pixels = defaultCore().withImageFrames(
            backing.metadata.handle,
            [index],
            (packet) => new Uint8Array(packetFrames(packet)[0]!.pixels),
            1,
        );
        ownedPixels(this, pixels);
        return pixels;
    }
    set pixels(value: Uint8Array) {
        ownedPixels(this, value);
    }
    get rawEncoding(): Uint8Array | undefined {
        const { backing, index } = origins.get(this)!;
        if (!backing.references) throw new Error("BAM source has been released");
        const value = defaultCore().imageData(backing.metadata.handle, { op: "raw-frame", index });
        Object.defineProperty(this, "rawEncoding", {
            value,
            writable: true,
            configurable: true,
            enumerable: true,
        });
        return value;
    }
    set rawEncoding(value: Uint8Array | undefined) {
        Object.defineProperty(this, "rawEncoding", {
            value,
            writable: true,
            configurable: true,
            enumerable: true,
        });
    }
}
/** Retain a core source until freeBamPixels. Editable pixel access owns only the requested frame. */
export function openBamLazy(bytes: Uint8Array | CoreSource): IndexedAnimation {
    return bamAnimationFromMetadata(openBamMetadata(bytes));
}
export function bamAnimationFromMetadata(metadata: ImageMetadata): IndexedAnimation {
    const backing: Backing = { metadata, references: 1 };
    const source: Source = { backing, backings: new Set([backing]), active: true };
    const sequences = metadata.sequences.map((frameRefs) => ({ frameRefs: [...frameRefs], facing: "none" as const }));
    const animation: IndexedAnimation = {
        get palette() {
            if (!source.palette)
                defaultCore().withImageFrames(metadata.handle, [], (packet) => {
                    source.palette = packetPalette(packet) ?? emptyPalette();
                });
            return source.palette ?? emptyPalette();
        },
        set palette(palette: Rgba[]) {
            source.palette = palette;
        },
        get frames() {
            const frames = metadata.frames.map((f, i) => lazyFrame(f, backing, i));
            Object.defineProperty(animation, "frames", {
                value: frames,
                writable: true,
                configurable: true,
                enumerable: true,
            });
            return frames;
        },
        sequences,
        meta: {
            sourceFormat: metadata.compressed ? "bamc" : "bam",
            transparentIndex: metadata.transparentIndex ?? 0,
            fps: 15,
            directionLayout: directionLayoutOf(
                interpretIeDirections(
                    sequences,
                    metadata.frameTable ? metadata.frameTable.byteLength / 28 : metadata.frames.length,
                ),
            ),
        },
    };
    sources.set(animation, source);
    return animation;
}
export function bamMetadata(animation: Animation): ImageMetadata | undefined {
    const source = sources.get(animation);
    return source?.active ? source.backing.metadata : undefined;
}
/** Read-only batches end before another core call. Copy pixels that must survive the callback. */
export function withBamFrames(
    animation: IndexedAnimation,
    indices: readonly number[],
    read: (frames: Map<number, Frame>) => void,
): void {
    const source = sources.get(animation);
    const frames = animation.frames;
    const groups = new Map<Backing, number[]>();
    const owned = new Map<number, Frame>();
    for (const i of indices) {
        const frame = frames[i]!;
        const lazy = pending.get(frame);
        if (lazy) {
            const group = groups.get(lazy.backing) ?? [];
            group.push(i);
            groups.set(lazy.backing, group);
        } else owned.set(i, frame);
    }
    read(owned);
    for (const [backing, wanted] of groups) {
        if (!backing.references) throw new Error("BAM source has been released");
        defaultCore().withImageFrames(
            backing.metadata.handle,
            wanted.map((i) => pending.get(frames[i]!)!.index),
            (packet) => {
                if (source && !source.palette) source.palette = packetPalette(packet) ?? emptyPalette();
                const decoded = packetFrames(packet);
                return read(
                    new Map(
                        wanted.map((index, i) => [index, { ...geometry(frames[index]!), pixels: decoded[i]!.pixels }]),
                    ),
                );
            },
            source?.palette ? 1 : 0,
        );
    }
}
export function prepareBamPixels(animation: Animation, include?: ReadonlySet<number>): undefined {
    const source = sources.get(animation);
    if (!source?.active || animation.colorModel === "rgba") return;
    const frames = animation.frames;
    const indices = [...(include ?? frames.keys())].filter(
        (i) => Number.isInteger(i) && i >= 0 && i < frames.length && pending.has(frames[i]!),
    );
    withBamFrames(animation, indices, (decoded) => {
        for (const [index, frame] of decoded) ownedPixels(frames[index]!, new Uint8Array(frame.pixels));
    });
}
export function bamPacketView(
    animation: Animation,
    include?: ReadonlySet<number>,
):
    | {
          frames: {
              width: number;
              height: number;
              offsetX: number;
              offsetY: number;
              span?: { start: number; length: number };
          }[];
          pixels: ArrayBuffer;
      }
    | undefined {
    const source = sources.get(animation);
    if (!source?.active || animation.colorModel === "rgba") return;
    const frames = animation.frames.map((f) => ({
        width: f.width,
        height: f.height,
        offsetX: f.offsetX,
        offsetY: f.offsetY,
        span: undefined as { start: number; length: number } | undefined,
    }));
    const indices = [...(include ?? frames.keys())].filter((i) => Number.isInteger(i) && i >= 0 && i < frames.length);
    const original = indices.map((i) => pending.get(animation.frames[i]!));
    const backing = original[0]?.backing ?? source.backing;
    if (indices.length === frames.length && original.every((frame) => frame?.backing === backing)) {
        if (!backing.references) throw new Error("BAM source has been released");
        return defaultCore().withImageFrames(
            backing.metadata.handle,
            original.map((frame) => frame!.index),
            (packet) => {
                source.palette ??= packetPalette(packet) ?? emptyPalette();
                // Copy the contiguous packet once for the message, rather than each wasm pixel span.
                const owned = new Uint8Array(packet);
                const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
                indices.forEach((index, i) => {
                    const at = 32 + i * 40;
                    if (!view.getUint32(at + 28, true)) throw new Error(`Frame ${index} is unreadable`);
                    frames[index]!.span = {
                        start: view.getUint32(at + 32, true),
                        length: view.getUint32(at + 36, true),
                    };
                });
                return { frames, pixels: owned.buffer };
            },
            source.palette ? 1 : 0,
        );
    }
    let size = 0;
    for (const i of indices) {
        const frame = frames[i]!;
        frame.span = { start: size, length: frame.width * frame.height };
        size += frame.span.length;
    }
    const pixels = new ArrayBuffer(size);
    const target = new Uint8Array(pixels);
    withBamFrames(animation, indices, (decoded) => {
        for (const [index, frame] of decoded) target.set(frame.pixels, frames[index]!.span!.start);
    });
    return { frames, pixels };
}
export function freeBamPixels(animation: Animation): void {
    const source = sources.get(animation);
    if (source?.active) {
        source.active = false;
        for (const backing of source.backings) {
            if (--backing.references === 0) defaultCore().imageFree(backing.metadata.handle);
        }
    }
}
/** Copy editable state and share immutable sources. Release the copy with freeBamPixels. */
export function cloneBamAnimation(animation: Animation): Animation | undefined {
    const source = sources.get(animation);
    if (animation.colorModel === "rgba" || (source && !source.active)) return;
    const backing =
        source?.backing ?? animation.frames.map((f) => origins.get(f)?.backing).find((b) => b !== undefined);
    if (!backing) return;
    const backings = new Set([backing]);
    const cloned: IndexedAnimation = {
        palette: animation.palette.map((c) => ({ ...c })),
        sequences: animation.sequences.map((s) => ({ ...s, frameRefs: [...s.frameRefs] })),
        meta: structuredClone(animation.meta),
        frames: animation.frames.map((frame) => {
            const lazy = pending.get(frame);
            if (lazy) {
                backings.add(lazy.backing);
                const copy = lazyFrame(geometry(frame), lazy.backing, lazy.index);
                const raw = Object.getOwnPropertyDescriptor(frame, "rawEncoding");
                if (raw) Object.defineProperty(copy, "rawEncoding", raw);
                return copy;
            }
            const copy = { ...geometry(frame), pixels: new Uint8Array(frame.pixels) };
            const origin = origins.get(frame);
            if (origin) origins.set(copy, origin);
            return copy;
        }),
    };
    for (const retained of backings) retained.references++;
    sources.set(cloned, { backing, backings, active: true, palette: cloned.palette });
    return cloned;
}
export function writeBamLazy(animation: IndexedAnimation, compressed: boolean): Uint8Array | undefined {
    const source = sources.get(animation);
    if (!source?.active) return;
    // Reserve the save input without materializing any retained frame. Batches fill this one owned copy.
    const shapes = animation.frames.map((f) => ({ ...geometry(f), pixels: new Uint8Array() }));
    const empty = modelInput({ ...animation, frames: shapes }, compressed ? "bamc" : "bam");
    let size = empty.bytes.length;
    const frames = animation.frames.map((f) => {
        const result = {
            width: f.width,
            height: f.height,
            offsetX: f.offsetX,
            offsetY: f.offsetY,
            start: size,
            length: f.width * f.height,
        };
        size += result.length;
        return result;
    });
    const bytes = new Uint8Array(size);
    bytes.set(empty.bytes);
    withBamFrames(animation, [...animation.frames.keys()], (decoded) => {
        for (const [index, frame] of decoded) bytes.set(frame.pixels, frames[index]!.start);
    });
    return defaultCore().imageEncode(bytes, {
        ...empty.options,
        frames,
        transparentIndex: animation.meta.transparentIndex ?? 0,
        rle: animation.frames.map((f) => f.rleEncoded ?? false),
        sourceHandle: source.backing.metadata.handle,
    });
}
