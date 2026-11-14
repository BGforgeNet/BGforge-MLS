/** BAM pair operations over owned source handles. Direction labels remain host metadata. */
import { defaultCore, type ImageMetadata } from "@bgforge/binary/core";
import { parseBamCore, serializeBamCore } from "./ie-core.ts";
import { bamAnimationFromMetadata, bamMetadata, prepareBamPixels } from "./ie-lazy.ts";
import { interpretIeDirections } from "./model/ie-direction.ts";
import type { IndexedAnimation } from "./model/animation.ts";
import type { PairBlocks } from "./bam/pair.ts";

export function combineBamSourcesCore(base: IndexedAnimation, east: IndexedAnimation): IndexedAnimation | undefined {
    const b = bamMetadata(base),
        e = bamMetadata(east);
    if (!b || !e) return;
    const analysis = interpretIeDirections(base.sequences, b.frames.length);
    if (analysis?.scheme !== "ie8" || !analysis.detected) return;
    const groups = interpretIeDirections(east.sequences, e.frames.length)?.groups;
    if (!groups?.some((g) => g.some((s) => s.facing === "NE" || s.facing === "E" || s.facing === "SE"))) return;
    try {
        const metadata = defaultCore().imageCall<ImageMetadata>(b.handle, { op: "bam-combine", east: e.handle });
        const animation = bamAnimationFromMetadata(metadata);
        animation.meta.directionLayout = "ie8";
        return animation;
    } catch {
        return undefined;
    }
}

export function splitBamPairCore(
    combined: IndexedAnimation,
): { base: IndexedAnimation; east: IndexedAnimation } | undefined {
    if (interpretIeDirections(combined.sequences, combined.frames.length)?.scheme !== "ie8") return;
    return splitBamBlocksCore(combined);
}
const EIGHT_POINT: PairBlocks = { stride: 8, baseSlots: 5 };
export function splitBamBlocksCore(
    combined: IndexedAnimation,
    blocks: PairBlocks = EIGHT_POINT,
): { base: IndexedAnimation; east: IndexedAnimation } | undefined {
    if (
        !Number.isInteger(blocks.stride) ||
        !Number.isInteger(blocks.baseSlots) ||
        blocks.stride <= 0 ||
        blocks.baseSlots <= 0 ||
        blocks.baseSlots >= blocks.stride ||
        combined.sequences.length === 0 ||
        combined.sequences.length % blocks.stride !== 0
    )
        return;
    prepareBamPixels(combined);
    // The pair format drops the no-frame sentinel before compacting each side's frame pool.
    const normalized: IndexedAnimation = {
        ...combined,
        sequences: combined.sequences.map((s) => ({
            ...s,
            frameRefs: s.frameRefs.filter((i) => i >= 0 && i < combined.frames.length),
        })),
    };
    const opened = defaultCore().imageOpen(serializeBamCore(normalized), "bam");
    if (!opened.ok) throw new Error(opened.diagnostics.map((d) => d.message).join("; "));
    const handles = [opened.value.handle];
    try {
        const parts = defaultCore().imageCall<ImageMetadata[]>(opened.value.handle, {
            op: "bam-split",
            stride: blocks.stride,
            baseSlots: blocks.baseSlots,
        });
        handles.push(...parts.map((p) => p.handle));
        const base = parseBamCore(defaultCore().imageBytes(parts[0]!.handle));
        const east = parseBamCore(defaultCore().imageBytes(parts[1]!.handle));
        base.meta = { ...combined.meta };
        east.meta = { ...combined.meta };
        return { base, east };
    } finally {
        for (const handle of handles) defaultCore().imageFree(handle);
    }
}
