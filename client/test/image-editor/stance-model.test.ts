/**
 * What a stance does with a member that will not parse.
 *
 * Both surfaces that draw a set - the gallery's rose and the editor's set document - go through here, so an
 * unusable member has to degrade the same way for both: a missing row, not a dead page. The archive-side
 * half of that (a member the game cannot serve at all) is stanceIo's, and tested with it in @bgforge/binary-editor/animation.
 */
import { describe, expect, it } from "vitest";
import type { Game } from "@bgforge/binary";
import { type SetStance, stanceIo } from "@bgforge/binary-editor/animation";
import {
    type Frame,
    type IndexedAnimation,
    type Rgba,
    serializeBamV1,
    serializeBamV2,
} from "@bgforge/binary-editor/image";
import { stanceModel } from "../../src/image-editor/stance-model";

function bam(): Uint8Array {
    const palette: Rgba[] = Array.from({ length: 256 }, (_, i) => ({ r: i, g: i, b: i, a: 255 }));
    const frame: Frame = { width: 2, height: 2, pixels: new Uint8Array(4), offsetX: 0, offsetY: 0 };
    const animation: IndexedAnimation = {
        palette,
        frames: [frame],
        sequences: [{ frameRefs: [0], facing: "none" }],
        meta: { sourceFormat: "bam" },
    };
    return serializeBamV1(animation);
}

/** A partial `Game`: the io reads only these two members, and a real one is fifteen of archive machinery. */
function fakeGame(over: Partial<Pick<Game, "canRead" | "read">>): Game {
    return { canRead: () => true, read: () => bam(), ...over } as unknown as Game;
}

function stanceOf(parts: string[]): SetStance {
    return {
        label: "G1",
        action: { scheme: "cycle-numbers", id: "unpinned", code: "G1" },
        resref: parts[0]!,
        parts,
        band: 0,
        slots: [],
        confidence: "inferred",
    };
}

describe("stanceModel", () => {
    it("opens a true-colour set member through its page reader", () => {
        const encoded = serializeBamV2(
            {
                colorModel: "rgba",
                meta: { sourceFormat: "bamv2" },
                frames: [{ width: 2, height: 2, offsetX: 0, offsetY: 0, pixels: new Uint8Array(16).fill(255) }],
                sequences: [{ frameRefs: [0], facing: "none" }],
            },
            { basePage: 100 },
        );
        const pages = new Map(encoded.pages.map((page) => [page.page, page.bytes]));
        const model = stanceModel(
            { exists: () => true, read: () => encoded.bam, readPage: (page) => pages.get(page) },
            stanceOf(["TEST"]),
        );
        expect(model?.animation.colorModel).toBe("rgba");
        expect(model?.animation.frames[0]?.pixels).toEqual(new Uint8Array(16).fill(255));
    });
    it("draws a single-file stance", () => {
        expect(stanceModel(stanceIo(fakeGame({})), stanceOf(["TSTBG1"]))?.animation.frames).toHaveLength(1);
    });

    it("composes both readable pieces through the set core", () => {
        const model = stanceModel(stanceIo(fakeGame({})), stanceOf(["TEST1", "TEST2"]));
        expect(model?.animation.frames).toHaveLength(1);
        expect(model?.animation.frames[0]?.width).toBe(2);
    });

    it("has no model when the only member will not parse", () => {
        const game = fakeGame({ read: () => new Uint8Array([1, 2, 3, 4]) });
        expect(stanceModel(stanceIo(game), stanceOf(["TSTBG1"]))).toBeUndefined();
    });

    it("draws the parts that do parse when a quadrant is unreadable", () => {
        // The composer refuses a mismatched set, so this falls back to the first quarter - a corner rather
        // than the whole creature, which is the deliberate choice recorded at the fallback.
        const game = fakeGame({
            read: (resref: string) => (resref === "TSTBG11" ? bam() : new Uint8Array([1, 2, 3, 4])),
        });
        expect(stanceModel(stanceIo(game), stanceOf(["TSTBG11", "TSTBG12"]))?.animation.frames).toHaveLength(1);
    });
});
