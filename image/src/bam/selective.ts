/** Selective BAM compatibility entry points with explicit handle ownership. */
import type { Frame } from "../model/animation.ts";
import type { BamV1Tables } from "./parse.ts";
import { readBamCore } from "../ie-core.ts";

export interface BamV1Reader {
    tables: BamV1Tables;
    decode(indices: readonly number[]): Map<number, Frame>;
    dispose(): void;
}
export function readBamV1(bytes: Uint8Array): BamV1Reader {
    return readBamCore(bytes);
}
export function readBamV1Tables(bytes: Uint8Array): BamV1Tables {
    const reader = readBamCore(bytes);
    try {
        const t = reader.tables;
        return {
            palette: t.palette,
            sequences: t.sequences,
            frameCount: t.frameCount,
            transparentIndex: t.transparentIndex,
            frameEntryOffset: t.frameEntryOffset,
            frameAreas: t.frameAreas,
        };
    } finally {
        reader.dispose();
    }
}
export function decodeBamV1Frames(bytes: Uint8Array, indices: readonly number[]): Map<number, Frame> {
    const reader = readBamCore(bytes);
    try {
        const frames = reader.decode(indices);
        // Deferred encoded spans must become owned values before the source handle is released.
        for (const frame of frames.values()) void frame.rawEncoding;
        return frames;
    } finally {
        reader.dispose();
    }
}
