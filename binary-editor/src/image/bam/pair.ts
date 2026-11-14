/** Direction metadata and compatibility entries for owned BAM pair operations. */
import type { IndexedAnimation } from "../model/animation.ts";
import { interpretIeDirections } from "../model/ie-direction.ts";
import { combineBamSourcesCore } from "../ie-pair.ts";
import { parseBamCore, serializeBamCore } from "../ie-core.ts";
import { openBamLazy, freeBamPixels, writeBamLazy } from "../ie-lazy.ts";

export { splitBamBlocksCore as splitIeBamBlocks, splitBamPairCore as splitIeBamPair } from "../ie-pair.ts";
export interface PairBlocks {
    stride: number;
    baseSlots: number;
}
export function combineIeBamPair(base: IndexedAnimation, east: IndexedAnimation): IndexedAnimation | undefined {
    const b = interpretIeDirections(base.sequences, base.frames.length);
    const e = interpretIeDirections(east.sequences, east.frames.length);
    if (
        b?.scheme !== "ie8" ||
        !b.detected ||
        !e?.groups.some((g) => g.some((s) => ["NE", "E", "SE"].includes(s.facing)))
    )
        return;
    const normalize = (a: IndexedAnimation): IndexedAnimation => ({
        ...a,
        sequences: a.sequences.map((s) => ({
            ...s,
            frameRefs: s.frameRefs.filter((i) => i >= 0 && i < a.frames.length),
        })),
    });
    const left = openBamLazy(serializeBamCore(normalize(base)));
    try {
        const right = openBamLazy(serializeBamCore(normalize(east)));
        try {
            const combined = combineBamSourcesCore(left, right);
            if (!combined) return;
            try {
                const bytes = writeBamLazy(combined, false);
                if (!bytes) throw new Error("Combined BAM handle has no source");
                const result = parseBamCore(bytes);
                result.meta = { ...base.meta, directionLayout: "ie8" };
                return result;
            } finally {
                freeBamPixels(combined);
            }
        } finally {
            freeBamPixels(right);
        }
    } finally {
        freeBamPixels(left);
    }
}
