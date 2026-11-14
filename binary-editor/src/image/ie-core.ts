/** IE byte codecs with owned results and scoped pixel reads. */
import { defaultCore, type CoreSource, type ImageEncode, type ImageMetadata } from "@bgforge/binary/core";
import { inflateSync } from "node:zlib";
import { MAX_INFLATED_BYTES } from "./limits.ts";
import { modelInput, packetFrames, packetPalette } from "./core.ts";
import { type Frame, type IndexedAnimation, type Rgba, emptyPalette } from "./model/animation.ts";
import { directionLayoutOf, interpretIeDirections } from "./model/ie-direction.ts";
import type { BamV1Reader } from "./bam/selective.ts";
import type { BamV1Tables } from "./bam/parse.ts";
import type { CreatureColors } from "./palette/creature-colors.ts";

function open(bytes: Uint8Array | CoreSource, format: "bam" | "bmp"): ImageMetadata {
    let inner: Uint8Array | undefined;
    if (format === "bam" && bytes instanceof Uint8Array && bytes[3] === 0x43) {
        try {
            inner = inflateBamHost(bytes);
        } catch {
            /* The core reports malformed wrappers and streams on the opened document. */
        }
    }
    const result = inner
        ? defaultCore().imageOpenInflated(bytes, inner)
        : defaultCore().imageOpen(
              bytes,
              format,
              format === "bam" && !(bytes instanceof Uint8Array)
                  ? (source): Uint8Array | undefined => {
                        let inflated: Uint8Array | undefined;
                        if (source[3] === 0x43) {
                            try {
                                inflated = inflateSync(source.subarray(12), { maxOutputLength: MAX_INFLATED_BYTES });
                            } catch {
                                // Let the core produce the same diagnostics for damaged wrappers and streams.
                            }
                        }
                        return inflated;
                    }
                  : undefined,
          );
    if (!result.ok) throw new Error(result.diagnostics.map((d) => d.message).join("; "));
    return result.value;
}
const emptyInput = { model: "indexed", frames: [], palette: null } as const;
function inflateBamHost(bytes: Uint8Array): Uint8Array {
    defaultCore().imageEncode(bytes.subarray(0, 12), { ...emptyInput, format: "bamc-header" });
    return inflateSync(bytes.subarray(12), { maxOutputLength: MAX_INFLATED_BYTES });
}
export function openBamMetadata(bytes: Uint8Array | CoreSource): ImageMetadata {
    return open(bytes, "bam");
}
export function ieBytes(bytes: Uint8Array, format: ImageEncode["format"]): Uint8Array {
    if (format === "bamc-inner") {
        try {
            return inflateBamHost(bytes);
        } catch {
            /* Preserve the core's refusal and diagnostic for damaged streams. */
        }
    }
    return defaultCore().imageEncode(bytes, { ...emptyInput, format });
}
function encodedFrame(frame: Frame, rle: boolean, raw: () => Uint8Array): Frame {
    frame.rleEncoded = rle;
    if (rle)
        Object.defineProperty(frame, "rawEncoding", {
            configurable: true,
            enumerable: true,
            get() {
                const value = raw();
                Object.defineProperty(frame, "rawEncoding", {
                    value,
                    writable: true,
                    configurable: true,
                    enumerable: true,
                });
                return value;
            },
            set(value: Uint8Array | undefined) {
                Object.defineProperty(frame, "rawEncoding", {
                    value,
                    writable: true,
                    configurable: true,
                    enumerable: true,
                });
            },
        });
    return frame;
}
class BamReader implements BamV1Reader, BamV1Tables {
    readonly metadata: ImageMetadata;
    readonly tables = this;
    private colors: Rgba[] | undefined;
    private palettePacket: Uint8Array | undefined;
    private areas: number[] | undefined;
    private cycles: BamV1Tables["sequences"] | undefined;
    constructor(bytes: Uint8Array | CoreSource) {
        this.metadata = open(bytes, "bam");
    }
    get frameCount(): number {
        return this.metadata.frameTable ? this.metadata.frameTable.byteLength / 28 : this.metadata.frames.length;
    }
    get transparentIndex(): number {
        return this.metadata.transparentIndex ?? 0;
    }
    get frameEntryOffset(): number {
        return this.metadata.frameEntryOffset ?? 0;
    }
    get palette(): Rgba[] {
        return (this.colors ??= this.palettePacket
            ? (packetPalette(this.palettePacket) ?? emptyPalette())
            : defaultCore().withImageFrames(
                  this.metadata.handle,
                  [],
                  (packet) => packetPalette(packet) ?? emptyPalette(),
              ));
    }
    get sequences(): BamV1Tables["sequences"] {
        return (this.cycles ??= this.metadata.sequences.map((frameRefs) => ({
            frameRefs: [...frameRefs],
            facing: "none",
        })));
    }
    get frameAreas(): number[] {
        const table = this.metadata.frameTable;
        return (this.areas ??= table
            ? Array.from(
                  { length: this.frameCount },
                  (_, i) => table.getUint32(i * 28, true) * table.getUint32(i * 28 + 4, true),
              )
            : this.metadata.frames.map((f) => f.width * f.height));
    }
    decode(indices: readonly number[]): Map<number, Frame> {
        const wanted = [...new Set(indices)].filter((i) => i >= 0 && i < this.frameCount);
        const packet = defaultCore().imageFrames(
            this.metadata.handle,
            wanted,
            this.colors || this.palettePacket ? 1 : 0,
        );
        this.palettePacket ??= packet;
        const frames = packetFrames(packet);
        const table = this.metadata.frameTable;
        const out = new Map<number, Frame>();
        for (let i = 0; i < wanted.length; i++) {
            const index = wanted[i]!;
            const frame = frames[i];
            if (!frame) throw new Error("Missing BAM frame in selected packet");
            out.set(
                index,
                encodedFrame(
                    frame,
                    table
                        ? table.getUint32(index * 28 + 24, true) !== 0
                        : (this.metadata.frames[index]?.rleEncoded ?? false),
                    () => defaultCore().imageData(this.metadata.handle, { op: "raw-frame", index }),
                ),
            );
        }
        return out;
    }
    /** Sample borrowed pixels synchronously. Retain only owned results; the reader cannot call the core. */
    withDecoded<T>(indices: readonly number[], read: (frames: Map<number, Frame>) => T): T {
        const wanted = [...new Set(indices)].filter((i) => i >= 0 && i < this.frameCount);
        return defaultCore().withImageFrames(this.metadata.handle, wanted, (packet) => {
            this.colors ??= packetPalette(packet) ?? emptyPalette();
            const frames = packetFrames(packet);
            return read(new Map(wanted.map((index, i) => [index, frames[i]!])));
        });
    }
    dispose(): void {
        defaultCore().imageFree(this.metadata.handle);
    }
}
export function readBamCore(bytes: Uint8Array | CoreSource): BamReader {
    return new BamReader(bytes);
}
const sources = new WeakMap<IndexedAnimation, Uint8Array>();
/** Retain the source container of a model decoded in a set batch. */
export function retainBamSource(animation: IndexedAnimation, bytes: Uint8Array): void {
    sources.set(animation, bytes);
}
export function parseBamCore(bytes: Uint8Array): IndexedAnimation {
    let inner: Uint8Array | undefined;
    if (bytes[3] === 0x43) {
        try {
            inner = inflateBamHost(bytes);
        } catch {
            /* The core retains the stream diagnostics. */
        }
    }
    const { packet, source: original, metadata } = defaultCore().imageBamRead(bytes, inner);
    let encoded: Uint8Array[] | undefined;
    const raw = (index: number): Uint8Array => {
        if (!encoded) {
            const reopened = open(original, "bam");
            try {
                const encodedPacket = defaultCore().imageData(reopened.handle, { op: "raw-frames" });
                const view = new DataView(encodedPacket.buffer, encodedPacket.byteOffset, encodedPacket.byteLength);
                const count = view.getUint32(0, true);
                let cursor = 4 + count * 4;
                encoded = Array.from({ length: count }, (_, i) => {
                    const length = view.getUint32(4 + i * 4, true);
                    const span = encodedPacket.subarray(cursor, cursor + length);
                    cursor += length;
                    return span;
                });
            } finally {
                defaultCore().imageFree(reopened.handle);
            }
        }
        return encoded[index]!;
    };
    const frames = packetFrames(packet);
    const table = metadata.frameTable;
    for (let i = 0; i < frames.length; i++)
        encodedFrame(
            frames[i]!,
            table ? table.getUint32(i * 28 + 24, true) !== 0 : (metadata.frames[i]?.rleEncoded ?? false),
            () => raw(i),
        );
    const sequences = metadata.sequences.map((frameRefs) => ({ frameRefs: [...frameRefs], facing: "none" as const }));
    const animation: IndexedAnimation = {
        palette: packetPalette(packet) ?? emptyPalette(),
        sequences,
        frames,
        meta: {
            sourceFormat: metadata.compressed ? "bamc" : "bam",
            transparentIndex: metadata.transparentIndex ?? 0,
            directionLayout: directionLayoutOf(interpretIeDirections(sequences, frames.length)),
            fps: 15,
        },
    };
    sources.set(animation, original);
    return animation;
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
        if (!metadata.frames[0]?.readable) throw new Error(metadata.diagnostics.map((d) => d.message).join("; "));
        const frame = packetFrames(defaultCore().imageFrames(metadata.handle, [0]))[0];
        if (!frame) throw new Error("Missing BMP frame");
        return { width: frame.width, height: frame.height, rgba: frame.pixels };
    } finally {
        defaultCore().imageFree(metadata.handle);
    }
}
export function readBmpPaletteCore(bytes: Uint8Array): Rgba[] | undefined {
    const packed = ieBytes(bytes, "bmp-palette");
    return packed.length ? rgba(packed) : undefined;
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
