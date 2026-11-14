/**
 * A member's cycle table, merged from the files it draws from.
 *
 * Its own module because two things rest on it and both got it wrong while it was a private helper: the
 * band reader below it, and the pixel composer in the image library, which must agree about which part
 * supplies a given cycle or the bands describe a picture the viewer does not draw.
 */
import { defaultCore } from "@bgforge/binary/core";
import type { SequenceShape } from "../../image/model/ie-direction.ts";

export function mergeParts(parts: readonly PartTables[]): MergedTables | undefined {
    const tables = parts.map(({ sequences, frameCount, frameAreas }) => ({
        sequences,
        frameCount,
        frameAreas: Array.from({ length: frameAreas.length }, (_, index) => frameAreas[index] ?? 0),
    }));
    return (
        defaultCore().animationCall<MergedTables | null>(new TextEncoder().encode(JSON.stringify(tables)), {
            op: "merge-parts",
        }) ?? undefined
    );
}

/** One file's cycle table, which is all the band reading needs - no frame is decoded here. */
export interface PartTables {
    sequences: SequenceShape[];
    frameCount: number;
    /** Each frame's pixel count, so a cycle can be asked whether it draws anything without decoding one. */
    frameAreas: number[];
}

/**
 * The cycle table of a whole member, plus which of its cycles hold art at all.
 *
 * No frame areas of its own: a merged cycle's refs index the frame table of the PART it came from, so the
 * areas are only meaningful beside their own part and the reading they support is already taken below.
 */
export interface MergedTables {
    sequences: SequenceShape[];
    frameCount: number;
    holdsArt: boolean[];
    /**
     * How many of the parts actually supplied a cycle.
     *
     * More than one means the files divide the picture between them, which only the unmirrored schemes do -
     * a spatial split hands every cycle to the same part, since its quarters all draw the same moments. So
     * this says the scheme was identified, where the block structure of the merged table no longer can.
     */
    contributors: number;
}
