/** Independently lay out table bytes for the BAM v2 read tests. */
import type { BamV2Structure } from "../../src/image/bam/v2-structure.ts";
import type { PvrzPageCache, PvrzResolver } from "../../src/image/bam/v2-parse.ts";
import { decodeBamV2Core } from "../../src/image/ie-v2-core.ts";

export function bamV2Bytes(structure: BamV2Structure): Uint8Array {
    const frameOffset = 32;
    const cycleOffset = frameOffset + structure.frames.length * 12;
    const blockOffset = cycleOffset + structure.cycles.length * 4;
    const bytes = new Uint8Array(blockOffset + structure.blocks.length * 28);
    const view = new DataView(bytes.buffer);
    bytes.set(new TextEncoder().encode("BAM V2  "));
    const word = (at: number, value: number, size: 2 | 4): void => {
        if (!Number.isInteger(value) || value < 0 || value > (size === 2 ? 65535 : 4294967295))
            throw new Error("BAM v2 fixture field is not representable");
        if (size === 2) view.setUint16(at, value, true);
        else view.setUint32(at, value, true);
    };
    const header: [number, number][] = [
        [8, structure.frames.length],
        [12, structure.cycles.length],
        [16, structure.blocks.length],
        [20, frameOffset],
        [24, cycleOffset],
        [28, blockOffset],
    ];
    for (const [at, value] of header) word(at, value, 4);
    structure.frames.forEach((frame, i) => {
        const at = frameOffset + i * 12;
        word(at, frame.width, 2);
        word(at + 2, frame.height, 2);
        view.setInt16(at + 4, frame.centerX, true);
        view.setInt16(at + 6, frame.centerY, true);
        word(at + 8, frame.blockStart, 2);
        word(at + 10, frame.blockCount, 2);
    });
    structure.cycles.forEach((cycle, i) => {
        word(cycleOffset + i * 4, cycle.frameCount, 2);
        word(cycleOffset + i * 4 + 2, cycle.frameStart, 2);
    });
    structure.blocks.forEach((block, i) => {
        [block.page, block.sourceX, block.sourceY, block.width, block.height, block.targetX, block.targetY].forEach(
            (value, k) => word(blockOffset + i * 28 + k * 4, value, 4),
        );
    });
    return bytes;
}
export function decodeV2Fixture(
    structure: BamV2Structure,
    resolve: PvrzResolver,
    source?: Uint8Array,
    cache?: PvrzPageCache,
) {
    const animation = decodeBamV2Core(source ?? bamV2Bytes(structure), resolve, cache);
    if (source === undefined) delete animation.sourceBytes;
    return animation;
}
