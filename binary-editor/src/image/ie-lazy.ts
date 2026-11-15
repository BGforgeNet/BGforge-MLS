/** Deferred BAM projections. Immutable source handles are shared by editable snapshots. */
import { defaultCore, type CoreSource, type ImageMetadata } from "@bgforge/binary/core";
import { packetFrames, packetPalette } from "./packet.ts";
import {
    type Animation,
    type Frame,
    type IndexedAnimation,
    type RgbaAnimation,
    type Rgba,
    emptyPalette,
    FRM_FACINGS,
    isRgbaAnimation,
} from "./model/animation.ts";
import { directionLayoutOf, interpretIeDirections } from "./model/ie-direction.ts";
import { openBamMetadata } from "./ie-open.ts";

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
            (packet) => new Uint8Array(packetFrames(packet, backing.metadata.model === "rgba")[0]!.pixels),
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
        if (backing.metadata.format !== "bam") return undefined;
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
        meta:
            metadata.format === "frm"
                ? {
                      sourceFormat: "frm",
                      frmVersion: 4,
                      directionLayout: "frm6",
                      fps: metadata.fps ?? 0,
                      actionFrame: metadata.actionFrame ?? 0,
                      dirOffsetsX: [...(metadata.directionX ?? [0, 0, 0, 0, 0, 0])],
                      dirOffsetsY: [...(metadata.directionY ?? [0, 0, 0, 0, 0, 0])],
                  }
                : {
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
    if (metadata.format === "frm")
        animation.sequences = sequences.map((s, i) => ({ ...s, facing: FRM_FACINGS[i] ?? "none" }));
    sources.set(animation, source);
    return animation;
}
export function bamMetadata(animation: Animation): ImageMetadata | undefined {
    const source = sources.get(animation);
    return source?.active ? source.backing.metadata : undefined;
}
/** Deferred pixel lengths reserve a temporary save buffer without reading editable pixels. */
export function retainedPixelLength(frame: Frame): number | undefined {
    const source = pending.get(frame);
    return source ? frame.width * frame.height * (source.backing.metadata.model === "rgba" ? 4 : 1) : undefined;
}
export function frameMatchesRetained(animation: Animation, index: number): boolean {
    const source = sources.get(animation);
    const target = animation.frames[index];
    const frame = target ? pending.get(target) : undefined;
    return source?.active === true && frame?.backing === source.backing && frame.index === index;
}
/** RGBA frames share the same immutable source lifetime as indexed frames. */
export function rgbaAnimationFromMetadata(metadata: ImageMetadata): RgbaAnimation {
    const indexed = bamAnimationFromMetadata(metadata);
    const animation: RgbaAnimation = {
        colorModel: "rgba",
        frames: indexed.frames,
        sequences: indexed.sequences.map((sequence) => ({ ...sequence, facing: "none" })),
        meta: {
            sourceFormat: "bamv2",
            fps: 15,
            directionLayout: directionLayoutOf(interpretIeDirections(indexed.sequences, metadata.frames.length)),
        },
    };
    sources.set(animation, sources.get(indexed)!);
    return animation;
}
/** Compose in the core when all parts have retained sources. */
export function composeRetained(parts: readonly Animation[]): { animation: Animation | undefined } | undefined {
    const first = parts[0];
    if (!first) return;
    const metadata = parts.map((part) => bamMetadata(part));
    if (metadata.some((m) => !m)) return;
    const result = defaultCore().imageCall<ImageMetadata | null>(metadata[0]!.handle, {
        op: "compose",
        handles: metadata.map((m) => m!.handle),
        transparent: isRgbaAnimation(first) ? 0 : (first.meta.transparentIndex ?? 0),
    });
    if (!result) return { animation: undefined };
    const animation = result.model === "rgba" ? rgbaAnimationFromMetadata(result) : bamAnimationFromMetadata(result);
    if (isRgbaAnimation(animation)) {
        animation.meta = isRgbaAnimation(first) ? { ...first.meta } : { ...animation.meta, fps: first.meta.fps ?? 15 };
    } else {
        animation.meta = isRgbaAnimation(first) ? { sourceFormat: "bam", transparentIndex: 0 } : { ...first.meta };
    }
    animation.sequences = animation.sequences.map((sequence) => ({ ...sequence, facing: "none" }));
    return { animation };
}
/** Read-only batches end before another core call. Copy pixels that must survive the callback. */
export function withBamFrames(
    animation: Animation,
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
                if (source && !source.palette && !isRgbaAnimation(animation))
                    source.palette = packetPalette(packet) ?? emptyPalette();
                const decoded = packetFrames(packet, isRgbaAnimation(animation));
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
    if (!source?.active) return;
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
    if (!source?.active) return;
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
    if (original.every((frame) => frame?.backing === backing)) {
        if (!backing.references) throw new Error("BAM source has been released");
        if (backing.metadata.format === "frm" && animation.meta.sourceFormat !== "frm") {
            return defaultCore().withImageSourceFrames(backing.metadata.handle, (packet) => {
                if (!isRgbaAnimation(animation)) source.palette ??= packetPalette(packet) ?? emptyPalette();
                const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
                let size = 0;
                indices.forEach((index, i) => {
                    const at = 32 + original[i]!.index * 40;
                    const length = view.getUint32(at + 36, true);
                    frames[index]!.span = { start: size, length };
                    size += length;
                });
                const pixels = new ArrayBuffer(size);
                const target = new Uint8Array(pixels);
                indices.forEach((index, i) => {
                    const at = 32 + original[i]!.index * 40;
                    const span = frames[index]!.span!;
                    target.set(
                        packet.subarray(view.getUint32(at + 32, true), view.getUint32(at + 32, true) + span.length),
                        span.start,
                    );
                });
                return { frames, pixels };
            });
        }
        return defaultCore().withImageFrames(
            backing.metadata.handle,
            original.map((frame) => frame!.index),
            (packet) => {
                if (!isRgbaAnimation(animation)) source.palette ??= packetPalette(packet) ?? emptyPalette();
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
        frame.span = { start: size, length: frame.width * frame.height * (isRgbaAnimation(animation) ? 4 : 1) };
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
    if (source && !source.active) return;
    const backing =
        source?.backing ?? animation.frames.map((f) => origins.get(f)?.backing).find((b) => b !== undefined);
    if (!backing) return;
    const backings = new Set([backing]);
    const common = {
        sequences: animation.sequences.map((s) => ({ ...s, frameRefs: [...s.frameRefs] })),
        meta: structuredClone(animation.meta),
        frames: animation.frames.map((frame) => {
            const lazy = pending.get(frame);
            if (lazy) {
                backings.add(lazy.backing);
                const copy = lazyFrame(geometry(frame), lazy.backing, lazy.index);
                if ("sourceBlocks" in frame) Object.assign(copy, { sourceBlocks: structuredClone(frame.sourceBlocks) });
                const raw = Object.getOwnPropertyDescriptor(frame, "rawEncoding");
                if (raw) Object.defineProperty(copy, "rawEncoding", raw);
                return copy;
            }
            const copy = { ...geometry(frame), pixels: new Uint8Array(frame.pixels) };
            if ("sourceBlocks" in frame) Object.assign(copy, { sourceBlocks: structuredClone(frame.sourceBlocks) });
            const origin = origins.get(frame);
            if (origin) origins.set(copy, origin);
            return copy;
        }),
    };
    const cloned: Animation = isRgbaAnimation(animation)
        ? {
              ...common,
              colorModel: "rgba",
              meta: { ...animation.meta },
              sourceBytes: animation.sourceBytes,
              sourcePages: animation.sourcePages,
          }
        : { ...common, palette: animation.palette.map((c) => ({ ...c })), meta: { ...animation.meta } };
    for (const retained of backings) retained.references++;
    sources.set(cloned, {
        backing,
        backings,
        active: true,
        palette: isRgbaAnimation(cloned) ? undefined : cloned.palette,
    });
    return cloned;
}
export function writeBamLazy(animation: IndexedAnimation, compressed: boolean): Uint8Array | undefined {
    const source = sources.get(animation);
    if (!source?.active) return;
    // Reserve the save input without materializing any retained frame. Batches fill this one owned copy.
    let size = 1024;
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
    animation.palette.forEach((color, index) => bytes.set([color.r, color.g, color.b, color.a], index * 4));
    withBamFrames(animation, [...animation.frames.keys()], (decoded) => {
        for (const [index, frame] of decoded) bytes.set(frame.pixels, frames[index]!.start);
    });
    return defaultCore().imageEncode(bytes, {
        format: compressed ? "bamc" : "bam",
        model: "indexed",
        palette: 0,
        sequences: animation.sequences.map((sequence) => sequence.frameRefs),
        frames,
        transparentIndex: animation.meta.transparentIndex ?? 0,
        rle: animation.frames.map((f) => f.rleEncoded ?? false),
        ...(source.backing.metadata.format === "bam" ? { sourceHandle: source.backing.metadata.handle } : {}),
    });
}
