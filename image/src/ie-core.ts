/** IE byte codecs over the owned image boundary. */
import { defaultCore, type ImageEncode, type ImageMetadata } from "@bgforge/binary/core";
import { modelInput, packetFrames, packetPalette } from "./core.ts";
import { type IndexedAnimation, type Rgba, emptyPalette } from "./model/animation.ts";
import { directionLayoutOf, interpretIeDirections } from "./model/ie-direction.ts";
import type { BamV1Reader } from "./bam/selective.ts";
import type { BamV1Tables } from "./bam/parse.ts";
import type { CreatureColors } from "./palette/creature-colors.ts";

function open(bytes: Uint8Array, format: "bam" | "bmp"): ImageMetadata {
    const result = defaultCore().imageOpen(bytes, format);
    if (!result.ok) throw new Error(result.diagnostics.map((d) => d.message).join("; "));
    return result.value;
}
const emptyInput = { model: "indexed", frames: [], palette: null } as const;
export function ieBytes(bytes: Uint8Array, format: ImageEncode["format"]): Uint8Array {
    return defaultCore().imageEncode(bytes, { ...emptyInput, format });
}
export function readBamCore(bytes: Uint8Array): BamV1Reader & { readonly metadata: ImageMetadata; dispose(): void } {
    const metadata = open(bytes, "bam");
    const table = metadata.frameTable;
    const frameCount = table ? table.byteLength / 28 : metadata.frames.length;
    let palette: Rgba[] | undefined;
    const tables: BamV1Tables = {
        get palette() {
            return (palette ??= packetPalette(defaultCore().imageFrames(metadata.handle, [])) ?? emptyPalette());
        },
        sequences: metadata.sequences.map((frameRefs) => ({ frameRefs: [...frameRefs], facing: "none" })),
        frameCount,
        transparentIndex: metadata.transparentIndex ?? 0,
        frameEntryOffset: metadata.frameEntryOffset ?? 0,
        frameAreas: table
            ? Array.from(
                  { length: frameCount },
                  (_, i) => table.getUint32(i * 28, true) * table.getUint32(i * 28 + 4, true),
              )
            : metadata.frames.map((f) => f.width * f.height),
    };
    return {
        metadata,
        tables,
        decode(indices) {
            const wanted = [...new Set(indices)].filter((i) => i >= 0 && i < tables.frameCount);
            const packet = defaultCore().imageFrames(metadata.handle, wanted, palette ? 1 : 0);
            palette ??= packetPalette(packet);
            const frames = packetFrames(packet);
            return new Map(
                wanted.map((index, i) => {
                    const frame = frames[i];
                    if (!frame) throw new Error("Missing BAM frame in selected packet");
                    frame.rleEncoded = table
                        ? table.getUint32(index * 28 + 24, true) !== 0
                        : (metadata.frames[index]?.rleEncoded ?? false);
                    // Encoded spans are needed only by serializers. Pixel consumers keep the one owned packet.
                    Object.defineProperty(frame, "rawEncoding", {
                        configurable: true,
                        enumerable: true,
                        get: () => {
                            const raw = defaultCore().imageData(metadata.handle, { op: "raw-frame", index });
                            Object.defineProperty(frame, "rawEncoding", {
                                value: raw,
                                writable: true,
                                configurable: true,
                                enumerable: true,
                            });
                            return raw;
                        },
                    });
                    return [index, frame];
                }),
            );
        },
        dispose() {
            defaultCore().imageFree(metadata.handle);
        },
    };
}
const sources = new WeakMap<IndexedAnimation, Uint8Array>();
export function parseBamCore(bytes: Uint8Array): IndexedAnimation {
    const reader = readBamCore(bytes);
    try {
        const selected = reader.decode(Array.from({ length: reader.tables.frameCount }, (_, i) => i));
        const frames = [...selected.values()].map((f) => ({
            width: f.width,
            height: f.height,
            offsetX: f.offsetX,
            offsetY: f.offsetY,
            pixels: f.pixels,
            rleEncoded: f.rleEncoded,
            rawEncoding: f.rawEncoding,
        }));
        const sequences = reader.tables.sequences;
        const animation: IndexedAnimation = {
            palette: reader.tables.palette,
            sequences,
            frames,
            meta: {
                sourceFormat: reader.metadata.compressed ? "bamc" : "bam",
                transparentIndex: reader.tables.transparentIndex,
                directionLayout: directionLayoutOf(interpretIeDirections(sequences, frames.length)),
                fps: 15,
            },
        };
        sources.set(animation, new Uint8Array(bytes));
        return animation;
    } finally {
        reader.dispose();
    }
}
export function serializeBamCore(animation: IndexedAnimation, compressed = false): Uint8Array {
    const source = sources.get(animation);
    const input = modelInput(animation, compressed ? "bamc" : "bam");
    let bytes = input.bytes;
    if (source) {
        bytes = new Uint8Array(input.bytes.length + source.length);
        bytes.set(input.bytes);
        bytes.set(source, input.bytes.length);
    }
    return defaultCore().imageEncode(bytes, {
        ...input.options,
        transparentIndex: animation.meta.transparentIndex ?? 0,
        rle: animation.frames.map((f) => f.rleEncoded ?? false),
        ...(source ? { original: input.bytes.length } : {}),
    });
}
export function readBmpCore(bytes: Uint8Array): { width: number; height: number; rgba: Uint8Array } {
    const metadata = open(bytes, "bmp");
    try {
        const frame = packetFrames(defaultCore().imageFrames(metadata.handle, [0]))[0];
        if (!frame) throw new Error("Missing BMP frame");
        return { width: frame.width, height: frame.height, rgba: frame.pixels };
    } finally {
        defaultCore().imageFree(metadata.handle);
    }
}
export function readBmpPaletteCore(bytes: Uint8Array): Rgba[] | undefined {
    const result = defaultCore().imageOpen(bytes, "bmp");
    if (!result.ok) return undefined;
    try {
        const palette = packetPalette(defaultCore().imageFrames(result.value.handle, []));
        return palette?.slice(0, result.value.paletteLength ?? 0).map((c) => ({ ...c, a: 255 }));
    } finally {
        defaultCore().imageFree(result.value.handle);
    }
}
function rgba(bytes: Uint8Array): Rgba[] {
    return Array.from({ length: bytes.length / 4 }, (_, i) => ({
        r: bytes[i * 4]!,
        g: bytes[i * 4 + 1]!,
        b: bytes[i * 4 + 2]!,
        a: bytes[i * 4 + 3]!,
    }));
}
export function parseGradientCore(bytes: Uint8Array): Rgba[][] {
    const packed = ieBytes(bytes, "gradients");
    return Array.from({ length: packed.length / 48 }, (_, i) => rgba(packed.subarray(i * 48, (i + 1) * 48)));
}
export function applyCreatureCore(
    palette: readonly Rgba[],
    table: readonly (readonly Rgba[])[],
    colors: CreatureColors,
): Rgba[] {
    const bytes = new Uint8Array(1024 + table.length * 48);
    palette.slice(0, 256).forEach((c, i) => bytes.set([c.r, c.g, c.b, c.a], i * 4));
    table.forEach((row, y) =>
        row.slice(0, 12).forEach((c, x) => bytes.set([c.r, c.g, c.b, c.a], 1024 + y * 48 + x * 4)),
    );
    return rgba(
        defaultCore().imageEncode(bytes, {
            ...emptyInput,
            format: "creature-colours",
            colors: [colors.metal, colors.minor, colors.major, colors.skin, colors.leather, colors.armor, colors.hair],
        }),
    );
}
