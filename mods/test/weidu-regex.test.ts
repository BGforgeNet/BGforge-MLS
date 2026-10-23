/**
 * WeiDU's regexp operations as UA relies on them: OCaml `Str` syntax, the prefix match of `STRING_MATCHES_REGEXP`,
 * `REPLACE_EVALUATE`'s resume rule, and `Str`'s replacement templates.
 */

import { describe, expect, it } from "vitest";
import { globalReplace, replaceEvaluate, stringMatchesRegexp } from "../lib/weidu-regex.ts";

describe("Str syntax", () => {
    it("reads \\( \\) \\| as group and alternation, and ( | as literals", () => {
        expect(stringMatchesRegexp("ring07", "\\(amul14\\|ring07\\)")).toBe(true);
        expect(stringMatchesRegexp("(a|b)", "(a|b)")).toBe(true);
        expect(stringMatchesRegexp("a", "(a|b)")).toBe(false);
    });

    it("matches . on a carriage return but not on a newline", () => {
        expect(stringMatchesRegexp("x\ry", "x.y")).toBe(true);
        expect(stringMatchesRegexp("x\ny", "x.y")).toBe(false);
    });

    it("anchors ^ and $ at line ends as well as string ends", () => {
        expect(globalReplace("ab\nab", "^a", "X", false)).toBe("Xb\nXb");
        expect(globalReplace("ab\nab", "b$", "X", false)).toBe("aX\naX");
        // Mid-line, an anchored group never matches: UA's custom regex inside its script pattern.
        expect(globalReplace('GiveItem("ring07",P)', 'GiveItem("\\(^\\(ring07\\)$\\)"', "X", true)).toBe(
            'GiveItem("ring07",P)',
        );
    });

    it("reads sets, ranges and complements, and folds ASCII case only when asked", () => {
        expect(stringMatchesRegexp("b7", "[a-c][0-9]")).toBe(true);
        expect(stringMatchesRegexp("B7", "[a-c][^a-z]")).toBe(true);
        expect(globalReplace("Ab", "[a]", "x", false)).toBe("Ab");
        expect(globalReplace("Ab", "[a]", "x", true)).toBe("xb");
    });

    it("refuses an escape it does not model rather than guessing", () => {
        expect(() => stringMatchesRegexp("a", "\\{a")).toThrow('regexp "\\\\{a": \\{ is not supported');
    });
});

describe("STRING_MATCHES_REGEXP", () => {
    it("anchors at the start only, so a resref also selects every longer one it begins", () => {
        expect(stringMatchesRegexp("RING05A", "ring05")).toBe(true);
        expect(stringMatchesRegexp("ARING05", "ring05")).toBe(false);
        expect(stringMatchesRegexp("ring05a", "^\\(ring05\\)$")).toBe(false);
        expect(stringMatchesRegexp("ring05", "^\\(ring05\\)$")).toBe(true);
    });
});

describe("REPLACE_EVALUATE", () => {
    const give = (old: string) => (text: string) =>
        replaceEvaluate(text, `GiveItemCreate("\\(${old}\\)"\\(.*\\))`, true, (m) => `GiveItemCreate("amul10"${m[2]})`);

    it("replaces the resref and keeps the arguments up to the line's last parenthesis", () => {
        const action = 'GiveItemCreate("staf19",P,0,0,0)\r\nGiveItemCreate("RING07",P,0,0,0)\r\nGiveGoldForce(1)\r\n';
        expect(give("%common_regex%\\|ring07")(action)).toEqual({
            text: 'GiveItemCreate("staf19",P,0,0,0)\r\nGiveItemCreate("amul10",P,0,0,0)\r\nGiveGoldForce(1)\r\n',
            replaced: 1,
        });
    });

    it("resumes past the template, so a second call on one line is hidden by the greedy first match", () => {
        const line = 'GiveItemCreate("ring07",P) GiveItemCreate("ring07",Q)';
        expect(give("ring07")(line)).toEqual({
            text: 'GiveItemCreate("amul10",P) GiveItemCreate("ring07",Q)',
            replaced: 1,
        });
    });

    it("reads a replacement as a Str template", () => {
        expect(globalReplace("ab", "\\(a\\)\\(b\\)", "\\2\\1\\\\", false)).toBe("ba\\");
        expect(() => globalReplace("ab", "a", "\\q", false)).toThrow("is not a Str template escape");
    });
});
