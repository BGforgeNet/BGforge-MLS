/** Deferred BAM host projections over one owned source handle. */
import { defaultCore, type CoreSource, type ImageMetadata } from "@bgforge/binary/core";
import { modelInput, packetFrames, packetPalette } from "./core.ts";
import { type Animation, type Frame, type IndexedAnimation, type Rgba, emptyPalette } from "./model/animation.ts";
import { directionLayoutOf, interpretIeDirections } from "./model/ie-direction.ts";
import { openBamMetadata } from "./ie-core.ts";

interface Source {
    metadata: ImageMetadata;
    active: boolean;
    materialized: boolean;
    palette?: Rgba[];
    knownPalette: number;
    frames: Map<number, Frame>;
    original?: Uint8Array;
}
const sources = new WeakMap<Animation, Source>();
const originals = new WeakMap<Animation, Uint8Array>();
export function openBamLazy(bytes: Uint8Array | CoreSource): IndexedAnimation {
    return bamAnimationFromMetadata(openBamMetadata(bytes));
}
export function bamAnimationFromMetadata(metadata: ImageMetadata): IndexedAnimation {
    const source: Source = { metadata, active: true, materialized: false, knownPalette: 0, frames: new Map() };
    const sequences = metadata.sequences.map((frameRefs) => ({ frameRefs: [...frameRefs], facing: "none" as const }));
    const animation: IndexedAnimation = {
        get palette() {
            if (!source.palette)
                defaultCore().withImageFrames(
                    metadata.handle,
                    [],
                    (packet) => installPalette(source, packet),
                    source.knownPalette,
                );
            return source.palette ?? emptyPalette();
        },
        set palette(palette: Rgba[]) {
            source.palette = palette;
        },
        get frames() {
            source.materialized = true;
            const frames = metadata.frames.map((f, index): Frame => {
                const frame: Frame = {
                    width: f.width,
                    height: f.height,
                    offsetX: f.offsetX,
                    offsetY: f.offsetY,
                    rleEncoded: f.rleEncoded ?? false,
                    get pixels() {
                        prepareBamPixels(animation, new Set([index]));
                        return source.frames.get(index)?.pixels ?? new Uint8Array();
                    },
                };
                return frame;
            });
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
    return source?.active ? source.metadata : undefined;
}
function installPalette(source: Source, packet: Uint8Array): void {
    const palette = packetPalette(packet);
    if (palette) {
        source.palette = palette;
        source.knownPalette = 1;
    }
}
export function prepareBamPixels(animation: Animation, include?: ReadonlySet<number>): Uint8Array | undefined {
    const source = sources.get(animation);
    if (!source?.active) return;
    const frames = animation.frames;
    const indices = [...(include ?? frames.keys())].filter(
        (i) => Number.isInteger(i) && i >= 0 && i < frames.length && !source.frames.has(i),
    );
    if (!indices.length) return;
    const packet = defaultCore().imageFrames(source.metadata.handle, indices, source.knownPalette);
    installPalette(source, packet);
    const decoded = packetFrames(packet);
    indices.forEach((index, i) => {
        const frame = decoded[i]!;
        const target = frames[index]!;
        source.frames.set(index, frame);
        Object.defineProperties(target, {
            pixels: { value: frame.pixels, writable: true, configurable: true, enumerable: true },
            rawEncoding: {
                configurable: true,
                enumerable: true,
                get() {
                    if (!source.active) throw new Error("BAM source has been released");
                    const raw = defaultCore().imageData(source.metadata.handle, { op: "raw-frame", index });
                    Object.defineProperty(target, "rawEncoding", {
                        value: raw,
                        writable: true,
                        configurable: true,
                        enumerable: true,
                    });
                    return raw;
                },
            },
        });
    });
    return packet;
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
    if (!source?.active || source.materialized) return;
    const table = source.metadata.frameTable;
    const count = table ? table.byteLength / 28 : source.metadata.frames.length;
    const indices = include
        ? [...include].filter((i) => Number.isInteger(i) && i >= 0 && i < count)
        : Array.from({ length: count }, (_, i) => i);
    const packet = defaultCore().imageFrames(source.metadata.handle, indices, source.knownPalette);
    installPalette(source, packet);
    const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
    const frames = table
        ? Array.from(
              { length: count },
              (_, i) =>
                  ({
                      width: table.getUint32(i * 28, true),
                      height: table.getUint32(i * 28 + 4, true),
                      offsetX: table.getInt32(i * 28 + 8, true),
                      offsetY: table.getInt32(i * 28 + 12, true),
                  }) as {
                      width: number;
                      height: number;
                      offsetX: number;
                      offsetY: number;
                      span?: { start: number; length: number };
                  },
          )
        : source.metadata.frames.map(
              (f) =>
                  ({ width: f.width, height: f.height, offsetX: f.offsetX, offsetY: f.offsetY }) as {
                      width: number;
                      height: number;
                      offsetX: number;
                      offsetY: number;
                      span?: { start: number; length: number };
                  },
          );
    indices.forEach((index, i) => {
        if (!view.getUint32(32 + i * 40 + 28, true)) throw new Error(`Frame ${index} is unreadable`);
        frames[index]!.span = {
            start: packet.byteOffset + view.getUint32(32 + i * 40 + 32, true),
            length: view.getUint32(32 + i * 40 + 36, true),
        };
    });
    if (!(packet.buffer instanceof ArrayBuffer)) throw new Error("Expected an owned image buffer");
    return { frames, pixels: packet.buffer };
}
export function freeBamPixels(animation: Animation): void {
    const source = sources.get(animation);
    if (source?.active) {
        defaultCore().imageFree(source.metadata.handle);
        source.active = false;
    }
}
export function cloneBamAnimation(animation: Animation): Animation | undefined {
    const source = sources.get(animation);
    const original = source?.active
        ? (source.original ??= defaultCore().imageBytes(source.metadata.handle))
        : originals.get(animation);
    if (!original) return;
    prepareBamPixels(animation);
    const copy = structuredClone(animation);
    originals.set(copy, original);
    originals.set(animation, original);
    freeBamPixels(animation);
    return copy;
}
export function writeBamLazy(animation: IndexedAnimation, compressed: boolean): Uint8Array | undefined {
    const source = sources.get(animation);
    const original = originals.get(animation);
    if (!source?.active && !original) return;
    prepareBamPixels(animation);
    const input = modelInput(animation, compressed ? "bamc" : "bam");
    let bytes = input.bytes;
    if (original) {
        bytes = new Uint8Array(input.bytes.length + original.length);
        bytes.set(input.bytes);
        bytes.set(original, input.bytes.length);
    }
    return defaultCore().imageEncode(bytes, {
        ...input.options,
        transparentIndex: animation.meta.transparentIndex ?? 0,
        rle: animation.frames.map((f) => f.rleEncoded ?? false),
        ...(source?.active ? { sourceHandle: source.metadata.handle } : { original: input.bytes.length }),
    });
}
