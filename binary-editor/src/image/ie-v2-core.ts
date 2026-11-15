/** Owned PVRZ and BAM v2 artifacts; resource lookup and page caches remain host-owned. */
import { defaultCore } from "@bgforge/binary/core";
import { packArtifacts, unpackArtifacts } from "./core-artifacts.ts";
import { modelInput, packetFrames } from "./core.ts";
import type { Frame, RgbaAnimation, RgbaFrame } from "./model/animation.ts";
import { directionLayoutOf, interpretIeDirections } from "./model/ie-direction.ts";
import type { BamV2Structure } from "./bam/v2-structure.ts";
import type { PvrzResolver, PvrzPageCache } from "./bam/v2-parse.ts";
import { pvrzResourceName } from "./pvrz/resource.ts";
import type { BamV2SaveOptions, BamV2SaveResult } from "./bam/v2-serialize.ts";
import type { PvrTexture } from "./pvrz/texture.ts";
import { MAX_ANIMATION_PIXELS, MAX_INFLATED_BYTES } from "./limits.ts";
import { rgbaAnimationFromMetadata, withBamFrames, retainedPixelLength } from "./ie-lazy.ts";

/** Open directly into a retained core document; display requests copy only selected frame batches. */
export function openBamV2Lazy(bytes: Uint8Array, resolve: PvrzResolver): RgbaAnimation {
    const sourceBytes = new Uint8Array(bytes);
    const structure = readBamV2StructureCore(sourceBytes);
    const sourcePages = new Map<number, Uint8Array>();
    const files = new Map<string, Uint8Array>([["source.bam", sourceBytes]]);
    for (const page of structure.requiredPages) {
        const pageBytes = resolve(page);
        if (pageBytes) {
            const owned = new Uint8Array(pageBytes);
            sourcePages.set(page, owned);
            files.set(`page-${page}.pvrz`, owned);
        }
    }
    const metadata = defaultCore().imageCreate(packArtifacts(files), { ...empty, format: "bamv2-source" });
    const animation = rgbaAnimationFromMetadata(metadata);
    Object.assign(animation, { diagnostics: metadata.diagnostics });
    animation.sourceBytes = sourceBytes;
    animation.sourcePages = sourcePages;
    animation.frames.forEach((frame, i) => {
        const entry = structure.frames[i]!;
        frame.sourceBlocks = structure.blocks.slice(entry.blockStart, entry.blockStart + entry.blockCount);
    });
    return animation;
}

export interface ImageDiagnostic {
    code: string;
    frame: number | null;
    message: string;
}
export interface BamV2CoreStructure extends BamV2Structure {
    diagnostics: ImageDiagnostic[];
}
const empty = { model: "rgba", frames: [], palette: null } as const;
function json<T>(bytes: Uint8Array): T {
    // The core serializes these typed records; the generic supplies their host projection.
    return JSON.parse(new TextDecoder().decode(bytes)) as T;
}
function artifact(files: ReadonlyMap<string, Uint8Array>, name: string): Uint8Array {
    const bytes = files.get(name);
    if (!bytes) throw new Error(`Missing image artifact ${name}`);
    return bytes;
}
export function readPvrzCore(bytes: Uint8Array): {
    width: number;
    height: number;
    format: "bc1" | "bc3" | null;
    readable: boolean;
    diagnostics: ImageDiagnostic[];
    rgba: Uint8Array;
} {
    const files = unpackArtifacts(defaultCore().imageEncode(bytes, { ...empty, format: "pvrz-read" }));
    return {
        ...json<Omit<ReturnType<typeof readPvrzCore>, "rgba">>(artifact(files, "metadata.json")),
        rgba: artifact(files, "texture.rgba"),
    };
}
export function decodePvrzCore(bytes: Uint8Array): PvrTexture {
    const d = readPvrzCore(bytes);
    if (!d.readable || !d.format) throw new Error(d.diagnostics.map((issue) => issue.message).join("; "));
    return {
        width: d.width,
        height: d.height,
        format: d.format,
        rgba: d.rgba,
        ...(d.diagnostics.length ? { diagnostics: d.diagnostics } : {}),
    };
}
export function encodePvrzCore(texture: Omit<PvrTexture, "format">): Uint8Array {
    return defaultCore().imageEncode(texture.rgba, {
        ...empty,
        format: "pvrz",
        frames: [
            {
                width: texture.width,
                height: texture.height,
                offsetX: 0,
                offsetY: 0,
                start: 0,
                length: texture.rgba.length,
            },
        ],
    });
}
export function decodeBcCore(blocks: Uint8Array, width: number, height: number, format: "bc1" | "bc3"): Uint8Array {
    return defaultCore().imageEncode(blocks, {
        ...empty,
        format: format === "bc1" ? "bc1-read" : "bc3-read",
        frames: [{ width, height, offsetX: 0, offsetY: 0, start: 0, length: blocks.length }],
    });
}
export function encodeBc3Core(rgba: Uint8Array, width: number, height: number): Uint8Array {
    return defaultCore().imageEncode(rgba, {
        ...empty,
        format: "bc3",
        frames: [{ width, height, offsetX: 0, offsetY: 0, start: 0, length: rgba.length }],
    });
}
export function createPvrzCoreCache(): PvrzPageCache {
    let last: { bytes: Uint8Array; texture: PvrTexture } | undefined;
    return {
        decode(bytes) {
            if (last?.bytes !== bytes) last = { bytes, texture: decodePvrzCore(bytes) };
            return last.texture;
        },
    };
}
export function readBamV2StructureCore(bytes: Uint8Array, indices?: readonly number[]): BamV2CoreStructure {
    return json(
        defaultCore().imageEncode(bytes, { ...empty, format: "bamv2-tables", ...(indices ? { indices } : {}) }),
    );
}
export function decodeBamV2FramesCore(
    bytes: Uint8Array,
    indices: readonly number[],
    resolve: PvrzResolver,
    cache?: PvrzPageCache,
): ReturnType<typeof decodeFrames> {
    return decodeFrames(bytes, indices, resolve, cache, false);
}
function decodeFrames(
    bytes: Uint8Array,
    indices: readonly number[],
    resolve: PvrzResolver,
    cache: PvrzPageCache | undefined,
    allPages: boolean,
): {
    structure: BamV2CoreStructure;
    frames: Map<number, RgbaFrame>;
    diagnostics: ImageDiagnostic[];
    sourcePages: Map<number, Uint8Array>;
} {
    const wanted = [...new Set(indices)].filter((i) => Number.isInteger(i) && i >= 0);
    const structure = readBamV2StructureCore(bytes, allPages ? undefined : wanted);
    const selected = wanted.filter((i) => i < structure.frames.length);
    const files = new Map<string, Uint8Array>([["source.bam", bytes]]);
    const sourcePages = new Map<number, Uint8Array>();
    const hostIssues: ImageDiagnostic[] = [];
    let pagePixels = 0;
    const unreadable = new Set(
        structure.diagnostics.filter((d) => d.code === "frame-limit" || d.code === "frame-blocks").map((d) => d.frame),
    );
    const limited =
        structure.diagnostics.some((d) => d.code === "animation-limit") ||
        (selected.length > 0 && selected.every((i) => unreadable.has(i)));
    for (const page of limited ? [] : structure.requiredPages) {
        try {
            const source = resolve(page);
            if (!source) {
                hostIssues.push({
                    code: "missing-page",
                    frame: null,
                    message: `Cannot resolve PVRZ page ${page} (${pvrzResourceName(page)})`,
                });
                continue;
            }
            sourcePages.set(page, new Uint8Array(source));
            const texture = cache ? cache.decode(source) : decodePvrzCore(source);
            hostIssues.push(
                ...(texture.diagnostics ?? []).map((d) => ({ ...d, message: `PVRZ page ${page}: ${d.message}` })),
            );
            pagePixels += texture.width * texture.height;
            if (pagePixels > MAX_ANIMATION_PIXELS) {
                hostIssues.push({
                    code: "page-limit",
                    frame: null,
                    message: "BAM v2 pages exceed the animation pixel limit",
                });
                break;
            }
            const packed = new Uint8Array(texture.rgba.length + 8);
            const view = new DataView(packed.buffer);
            view.setUint32(0, texture.width, true);
            view.setUint32(4, texture.height, true);
            packed.set(texture.rgba, 8);
            files.set(`page-${page}.rgba`, packed);
        } catch (error) {
            hostIssues.push({
                code: "page-data",
                frame: null,
                message: `PVRZ page ${page}: ${error instanceof Error ? error.message : String(error)}`,
            });
        }
    }
    let decoded: RgbaFrame[] = [];
    let diagnostics = structure.diagnostics;
    try {
        const output = unpackArtifacts(
            defaultCore().imageEncode(packArtifacts(files), { ...empty, format: "bamv2-frames", indices: selected }),
        );
        decoded = packetFrames(artifact(output, "frames.img"), true);
        diagnostics = json<ImageDiagnostic[]>(artifact(output, "diagnostics.json"));
    } catch (error) {
        hostIssues.push({
            code: "frame-data",
            frame: null,
            message: error instanceof Error ? error.message : String(error),
        });
    }
    const frames = new Map<number, RgbaFrame>();
    selected.forEach((index, i) => {
        const entry = structure.frames[index];
        if (entry)
            frames.set(index, {
                ...(decoded[i] ?? {
                    width: entry.width,
                    height: entry.height,
                    offsetX: entry.centerX,
                    offsetY: entry.centerY,
                    pixels: new Uint8Array(),
                }),
                sourceBlocks: structure.blocks.slice(entry.blockStart, entry.blockStart + entry.blockCount),
            });
    });
    return {
        structure,
        frames,
        diagnostics: [...diagnostics, ...hostIssues],
        sourcePages,
    };
}
export function decodeBamV2Core(
    bytes: Uint8Array,
    resolve: PvrzResolver,
    cache?: PvrzPageCache,
): RgbaAnimation & { diagnostics: ImageDiagnostic[] } {
    const source = new Uint8Array(bytes);
    const structure = readBamV2StructureCore(source);
    const result = decodeFrames(
        source,
        structure.frames.map((_, i) => i),
        resolve,
        cache,
        true,
    );
    let references = 0;
    let referenceLimit = false;
    const sequences = structure.cycles.map((c) => {
        references += c.frameCount;
        const limited = references > MAX_INFLATED_BYTES / 4;
        if (limited && !referenceLimit) {
            result.diagnostics.push({
                code: "cycle-limit",
                frame: null,
                message: "BAM v2 cycle references exceed the projection limit",
            });
            referenceLimit = true;
        }
        return {
            frameRefs: limited ? [] : Array.from({ length: c.frameCount }, (_, i) => c.frameStart + i),
            facing: "none" as const,
        };
    });
    return {
        colorModel: "rgba",
        frames: [...result.frames.values()],
        sequences,
        sourcePages: result.sourcePages,
        sourceBytes: source,
        diagnostics: result.diagnostics,
        meta: {
            sourceFormat: "bamv2",
            fps: 15,
            directionLayout: directionLayoutOf(interpretIeDirections(sequences, structure.frames.length)),
        },
    };
}
export function serializeBamV2Core(animation: RgbaAnimation, options: BamV2SaveOptions = {}): BamV2SaveResult {
    const unchanged =
        animation.sourcePages !== undefined && animation.frames.every((f) => f.sourceBlocks !== undefined);
    const referencedPages = new Set(
        animation.frames.flatMap((frame) => frame.sourceBlocks?.map((block) => block.page) ?? []),
    );
    const retained =
        animation.sourcePages !== undefined && (options.emitUnchangedPages || !unchanged)
            ? [...animation.sourcePages!]
                  .filter(([page]) => unchanged || referencedPages.has(page))
                  .map(([page, bytes]) => ({ page, bytes }))
            : [];
    if (unchanged && animation.sourceBytes) return { bam: animation.sourceBytes, pages: retained };
    const input = modelInput(animation, "bamv2");
    const files = unpackArtifacts(
        defaultCore().imageEncode(input.bytes, {
            ...input.options,
            ...(animation.sourcePages !== undefined
                ? {
                      sourceBlocks: animation.frames.map((f) => f.sourceBlocks ?? []),
                      retainedFrames: animation.frames.map((f) => f.sourceBlocks !== undefined),
                  }
                : {}),
            ...(options.basePage === undefined ? {} : { basePage: options.basePage }),
        }),
    );
    const bam = artifact(files, "image.bam");
    files.delete("image.bam");
    if (retained.some(({ page }) => files.has(`MOS${String(page).padStart(4, "0")}.PVRZ`))) {
        throw new Error("BAM v2 page allocation overlaps original pages");
    }
    return {
        bam,
        pages: [...retained, ...[...files].map(([name, bytes]) => ({ page: Number(name.slice(3, -5)), bytes }))],
    };
}

/** Restore source block provenance only for imported frames with equal decoded pixels. */
export function retainBamV2Frames(current: RgbaAnimation, next: RgbaAnimation): RgbaAnimation {
    if (!current.sourcePages) return next;
    const matched = new Map<number, number>();
    // Cycle positions disambiguate equal-pixel frames stored at different atlas positions.
    const preferred = new Map<number, number>();
    next.sequences.forEach((sequence, cycle) =>
        sequence.frameRefs.forEach((index, position) => {
            const source = current.sequences[cycle]?.frameRefs[position];
            if (source !== undefined && current.frames[source] !== undefined && !preferred.has(index))
                preferred.set(index, source);
        }),
    );
    const incoming = new Map<number, Frame>();
    // Source leases cannot nest. Own borrowed incoming pixels before reading the
    // original document; ordinary PNG pixels already have independent storage.
    withBamFrames(next, [...next.frames.keys()], (decoded) => {
        for (const [i, frame] of decoded)
            incoming.set(
                i,
                retainedPixelLength(next.frames[i]!) === undefined
                    ? frame
                    : { ...frame, pixels: new Uint8Array(frame.pixels) },
            );
    });
    withBamFrames(current, [...current.frames.keys()], (original) => {
        for (const [i, frame] of incoming) {
            if (matched.has(i)) continue;
            const candidates = [...original];
            const own = original.get(i);
            if (own) candidates.unshift([i, own]);
            const preferredSource = preferred.get(i);
            const atPosition = preferredSource === undefined ? undefined : original.get(preferredSource);
            if (preferredSource !== undefined && atPosition) candidates.unshift([preferredSource, atPosition]);
            for (const [j, source] of candidates) {
                if (
                    current.frames[j]?.sourceBlocks === undefined ||
                    frame.width !== source.width ||
                    frame.height !== source.height ||
                    frame.pixels.length !== source.pixels.length
                )
                    continue;
                if (frame.pixels.every((byte, at) => byte === source.pixels[at])) {
                    matched.set(i, j);
                    break;
                }
            }
        }
    });
    const identical =
        next.frames.length === current.frames.length &&
        next.frames.every(
            (frame, i) =>
                matched.get(i) === i &&
                frame.offsetX === current.frames[i]?.offsetX &&
                frame.offsetY === current.frames[i]?.offsetY,
        ) &&
        next.sequences.length === current.sequences.length &&
        next.sequences.every((sequence, i) => {
            const refs = current.sequences[i]?.frameRefs;
            return (
                refs !== undefined &&
                sequence.frameRefs.length === refs.length &&
                sequence.frameRefs.every((ref, at) => ref === refs[at])
            );
        });
    return {
        ...next,
        sourcePages: current.sourcePages,
        sourceBytes: identical ? current.sourceBytes : undefined,
        frames: next.frames.map((frame, i) => {
            const sourceBlocks = current.frames[matched.get(i) ?? -1]?.sourceBlocks;
            if (sourceBlocks === frame.sourceBlocks) return frame;
            return { ...frame, pixels: frame.pixels, sourceBlocks };
        }),
    };
}
