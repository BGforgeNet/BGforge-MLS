import type { Facing } from "@bgforge/binary-editor/image";
import { describe, expect, it } from "vitest";
import { bandsOverlaying, type FileBands, schemeForStride } from "../../src/animation/animation-schemes/bands";

/** One band of `count` slots; the facings themselves do not matter to the naming. */
function band(count: number): { seqIndex: number; facing: Facing }[] {
    return Array.from({ length: count }, (_, i) => ({ seqIndex: i, facing: "S" as Facing }));
}

function bands(count: number, slots = 5, scheme: FileBands["scheme"] = "ie8"): FileBands {
    return {
        bands: Array.from({ length: count }, () => band(slots)),
        artCycles: Array.from({ length: count }, () => slots),
        scheme,
        confidence: "declared",
    };
}

describe("schemeForStride", () => {
    /** Keeping the scheme is what keeps the block table's stance names on a declared-stride band. */
    it("reads an eight-cycle band as the eight-slot scheme", () => {
        expect(schemeForStride(8)).toBe("ie8");
    });

    it("leaves a wider band without a scheme, since the block table names none", () => {
        expect(schemeForStride(16)).toBeUndefined();
    });
});

describe("bandsOverlaying", () => {
    /**
     * Consecutive blocks, each addressing its own run of cycles - which `bands` above does not do (its
     * blocks all index the same slots), and which is the whole thing truncation reads.
     */
    function consecutive(count: number, slots = 8): FileBands {
        return {
            ...bands(count, slots),
            bands: Array.from({ length: count }, (_block, block) =>
                Array.from({ length: slots }, (_slot, i) => ({ seqIndex: block * slots + i, facing: "S" as Facing })),
            ),
        };
    }

    it("keeps every block an overlay of the same length reaches", () => {
        expect(bandsOverlaying(consecutive(4), 32)).toHaveLength(4);
    });

    /**
     * A shorter overlay carries a PREFIX of its base's blocks - the same rule the block tables take for a
     * shorter file of a family. Volo's stores five of its base's six, so the sixth addresses cycles it
     * does not have and is dropped rather than pointing past the end of the file.
     */
    it("drops the blocks an overlay's own cycles do not reach", () => {
        expect(bandsOverlaying(consecutive(6), 40)).toHaveLength(5);
    });

    it("keeps the blocks' own slot indices, so each still addresses its cycles in the file", () => {
        expect(
            bandsOverlaying(consecutive(6), 40)
                .at(-1)
                ?.map((slot) => slot.seqIndex),
        ).toEqual([32, 33, 34, 35, 36, 37, 38, 39]);
    });

    it("keeps no block where the overlay reaches none of them", () => {
        expect(bandsOverlaying(consecutive(4), 0)).toEqual([]);
    });
});
