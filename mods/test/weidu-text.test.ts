/**
 * The tables and TRA files UA reads, read as WeiDU reads them.
 */

import { describe, expect, it } from "vitest";
import { gameIncludes, gameIs, engineIs } from "../lib/weidu-game.ts";
import { read2daEntriesNow, readTra } from "../lib/weidu-text.ts";

describe("READ_2DA_ENTRIES_NOW", () => {
    it("keeps every line with enough tokens, header and separators included, and drops blank lines", () => {
        const md = [
            "| item     | source       | name |",
            "| -------- | ------------ | ---- |",
            "",
            "| amul01   | trcar04.sto  | Necklace of Missiles |",
            "|          |",
        ].join("\r\n");
        const rows = read2daEntriesNow(md, 4);
        expect(rows.map((r) => [r[1], r[3]])).toEqual([
            ["item", "source"],
            ["--------", "------------"],
            ["amul01", "trcar04.sto"],
        ]);
    });

    it("drops a one-token comment line from a two-column table, so row 0 is the first pair", () => {
        const rows = read2daEntriesNow("//order_is_important\n\tarow02  none\narow11 arow02\n", 2);
        expect(rows).toEqual([
            ["arow02", "none"],
            ["arow11", "arow02"],
        ]);
    });
});

describe("TRA", () => {
    it("reads each delimiter, skips comments, sounds and a female variant", () => {
        const tra = readTra(
            [
                "// header",
                "@1 = ~one~ [SND1]",
                '@2 = "two"',
                "/* block */ @3 = %three% ~female~",
                "@104 = ~~~~~a ~tilde~ inside~~~~~",
                "@5 = ~multi",
                "line~",
            ].join("\n"),
        );
        expect([...tra]).toEqual([
            [1, "one"],
            [2, "two"],
            [3, "three"],
            [104, "a ~tilde~ inside"],
            [5, "multi\nline"],
        ]);
    });

    it("names the offset of an entry with no string", () => {
        expect(() => readTra("@1 = [SND]")).toThrow("TRA: @1 has no string at 5");
    });
});

describe("game predicates", () => {
    const install = (files: readonly string[]) => (file: string) => files.includes(file);
    const bg2ee = install(["ar0083.are", "ar6111.are", "oh6000.are"]);
    const eet = install(["ar0083.are", "ar6111.are", "oh6000.are", "oh1000.are", "eet.flag"]);

    it("tells BG2:EE by WeiDU's markers", () => {
        expect([gameIs(bg2ee, "bg2ee"), gameIs(bg2ee, "tob bgee"), engineIs(bg2ee, "bg2ee")]).toEqual([
            true,
            false,
            true,
        ]);
        expect([gameIncludes(bg2ee, "bg2"), gameIncludes(bg2ee, "bg1")]).toEqual([true, false]);
    });

    it("answers ENGINE_IS for the engine a conversion runs on, GAME_IS for the conversion", () => {
        expect([gameIs(eet, "bg2ee"), gameIs(eet, "eet"), engineIs(eet, "bg2ee")]).toEqual([false, true, true]);
        expect(gameIncludes(eet, "bg1")).toBe(true);
    });

    it("refuses a name it has no rule for", () => {
        expect(() => gameIs(bg2ee, "bg3")).toThrow("GAME_IS has no rule for bg3");
        expect(() => gameIncludes(bg2ee, "sod")).toThrow("GAME_INCLUDES has no rule for sod");
    });
});
