import { describe, expect, it } from "vitest";
import { decodeActionCode } from "../../src/animation/animation-schemes/actions";

describe("reading a scheme's action code", () => {
    it("reads a character attack as an attack with the strike its name pins", () => {
        expect(decodeActionCode("character", "A5")).toEqual({
            scheme: "character",
            id: "attack",
            code: "A5",
            detail: "jab",
        });
    });

    /**
     * The nine attacks are three strikes across three weapon holds, and the last row is the one the
     * published naming leaves out: both reference implementations read `A7` and `A9` as a dual-wielder's,
     * and they split on `A8` - one calls it that row's backslash, the other a generic overhead used for
     * throwing weapons. Taken as the backslash, which keeps the three-by-three shape the codes fall into.
     */
    it("reads the undocumented attacks as the dual-wield row of the same three strikes", () => {
        const strike = (code: string) => decodeActionCode("character", code).detail;

        expect([strike("A7"), strike("A8"), strike("A9")]).toEqual([
            "slash, two-weapon",
            "backslash, two-weapon",
            "jab, two-weapon",
        ]);
        expect(decodeActionCode("character", "A7").id).toBe("attack");
    });

    it("reads an action-code scheme's ranged attack as a shot", () => {
        // The two schemes number attacks differently: A4 is the ranged one here and a two-handed backslash
        // in the character scheme, which is why a code never travels between schemes uninterpreted.
        expect(decodeActionCode("action-codes", "A4")).toMatchObject({ id: "shoot" });
        expect(decodeActionCode("character", "A4")).toMatchObject({ id: "attack" });
    });

    it("leaves a code the documentation does not pin unpinned, keeping it verbatim", () => {
        // The misc digits run G1 then G11-G19, so nothing in either install is named G5 and nothing states
        // what one would depict. That open space is the family's, not a gap in the table.
        expect(decodeActionCode("character", "G5")).toEqual({ scheme: "character", id: "unpinned", code: "G5" });
    });

    /**
     * The stances a character set keeps in its misc files.
     *
     * The published naming calls the whole `G` family "misc", which reads as unpinnable - but each file's
     * art sits in one band of the eleven-band skeleton they all carry, and that band's meaning IS pinned by
     * the block table the viewer already names them with. Measured per file on a classic and an Enhanced
     * install: `G11` draws the walk band, `G1` the first combat stance, `G19` the sleep.
     */
    it("reads a misc file as the stance its own band depicts", () => {
        expect(decodeActionCode("character", "G11")).toMatchObject({ id: "walk" });
        expect(decodeActionCode("character", "G1")).toMatchObject({ id: "ready", detail: "1-handed" });
        expect(decodeActionCode("character", "G19")).toMatchObject({ id: "sleep" });
    });

    it("reads both spell codes as spellcasting, without saying which half each is", () => {
        // The published naming and the engine's own playback order invert build-up against release, so the
        // vocabulary keeps what both agree on - this is a spell - and pins no further.
        expect(decodeActionCode("action-codes", "CA").id).toBe("spell");
        expect(decodeActionCode("action-codes", "SP").id).toBe("spell");
    });

    it("leaves a cycle-numbered member unpinned, whatever it is called", () => {
        expect(decodeActionCode("cycle-numbers", "G2")).toEqual({
            scheme: "cycle-numbers",
            id: "unpinned",
            code: "G2",
        });
    });
});
