/**
 * BAM v2's on-disk tables, read without touching the PVRZ pages the frames are composed from.
 *
 * Split from decoding because `loadImage` is synchronous and cannot fetch pages: a caller reads the
 * structure, resolves `requiredPages` by whatever means it has, then decodes. It also answers "which
 * PVRZ does this file depend on" without decoding anything.
 */

/** One rectangle copied out of a PVRZ page into a frame. */
export interface BamV2DataBlock {
    page: number;
    sourceX: number;
    sourceY: number;
    width: number;
    height: number;
    targetX: number;
    targetY: number;
}

export interface BamV2FrameEntry {
    width: number;
    height: number;
    centerX: number;
    centerY: number;
    blockStart: number;
    blockCount: number;
}

/** A cycle is a contiguous range of frame entries, not an indirection through a lookup table. */
export interface BamV2Cycle {
    frameStart: number;
    frameCount: number;
}

export interface BamV2Structure {
    frames: BamV2FrameEntry[];
    cycles: BamV2Cycle[];
    blocks: BamV2DataBlock[];
    /** Every PVRZ page the blocks reference, unique and ascending. */
    requiredPages: number[];
}

/** Identify the format before opening its tables. */
export function isBamV2(bytes: Uint8Array): boolean {
    return (
        bytes.length >= 8 &&
        bytes[0] === 66 &&
        bytes[1] === 65 &&
        bytes[2] === 77 &&
        bytes[3] === 32 &&
        bytes[4] === 86 &&
        bytes[5] === 50 &&
        bytes[6] === 32 &&
        bytes[7] === 32
    );
}
export { readBamV2StructureCore as readBamV2Structure } from "../ie-v2-core.ts";
