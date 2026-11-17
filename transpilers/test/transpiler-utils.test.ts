import { describe, expect, test } from "vitest";
import { extractTraTag, makeGeneratedHeader } from "../common/transpiler-utils";
describe("extractTraTag", () => {
    test("extracts the filename from a single-line @tra JSDoc", () => {
        expect(extractTraTag("/** @tra smarter_familiars.tra */\nconst x = 1;")).toBe("smarter_familiars.tra");
    });

    test("extracts the filename from inside a multi-line JSDoc block", () => {
        expect(extractTraTag("/**\n * @tra strings.msg\n */\n")).toBe("strings.msg");
    });

    test("returns undefined when no @tra tag is present", () => {
        expect(extractTraTag("const x = 1;\n")).toBeUndefined();
    });
});

describe("makeGeneratedHeader", () => {
    test("verbose form includes the source name and a leading @tra line when given", () => {
        const header = makeGeneratedHeader("foo.tssl", "foo.tra");
        expect(header).toBe(
            "/** @tra foo.tra */\n/* Do not edit. This file is generated from foo.tssl. Make your changes there and regenerate this file. */\n\n",
        );
    });

    test("omits the @tra line when no tag is given", () => {
        expect(makeGeneratedHeader("foo.tssl", undefined)).not.toContain("@tra");
    });

    test("terse form (TD) uses the one-line 'Generated from' wording", () => {
        expect(makeGeneratedHeader("foo.td", undefined, true)).toBe("/* Generated from foo.td - do not edit */\n\n");
    });
});
