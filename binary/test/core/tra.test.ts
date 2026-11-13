import { describe, expect, it } from "vitest";
import { readTraFile, updateTraEntries, updateTraFile, formatTraText } from "../../src/core/tra";
import { defaultCore } from "../../src/core/runtime";

describe("TRA core views", () => {
    it("retains exact host code units and concatenation ranges", () => {
        const text = '@01 = ~\uD800\uD83D\uDE00~ ^ "end" [M] ~female~ [F]\r\n@2 = @01\n';
        const { entries } = readTraFile(text);
        expect(entries.map((e) => [e.key, e.source])).toEqual([
            ["01", "\uD800\uD83D\uDE00end"],
            ["2", "\uD800\uD83D\uDE00end"],
        ]);
        expect(text.slice(entries[0]!.valueStart, entries[0]!.valueEnd)).toBe('~\uD800\uD83D\uDE00~ ^ "end"');
    });
    it("edits male values and appends in one operation", () => {
        const text = "@1 = ~old~ [M] ~female~ [F]\r\n";
        expect(updateTraEntries(text, { 1: "\uD800new~", 2: "next" })).toBe(
            '@1 = "\uD800new~" [M] ~female~ [F]\r\n@2 = ~next~\n',
        );
    });
    it("formats from source copies even when UTF-8 cannot represent a host code unit", () => {
        expect(formatTraText("@ 1=~\uD800~  \r\n")).toEqual({ text: "@1 = ~\uD800~\n" });
    });
    it("keeps findings beside readable entries with UTF-16 source spans", () => {
        const read = defaultCore().textRead("// \uD83D\uDE00\n@1 =\n@2 = ~yes~\n", {
            format: "tra",
            profile: "document",
        });
        expect(read.entries).toHaveLength(1);
        expect(read.diagnostics[0]).toMatchObject({
            code: "incomplete-entry",
            message: "Expected an entry number, assignment and readable male value",
            span: { start: { line: 1, character: 0 }, end: { line: 1, character: 1 } },
        });
    });
    it("returns a refreshed post-edit index without another read", () => {
        const updated = updateTraFile("@1 = ~old~\n", { 1: "\uD800new", 2: "next" });
        expect(updated.entries.map((e) => [e.key, e.source])).toEqual([
            ["1", "\uD800new"],
            ["2", "next"],
        ]);
        expect(updated.entries[1]!.start).toBe(updated.text.indexOf("@2"));
    });
    it("classifies comparison slices without interpreting text in the host", () => {
        const text = "/* h */ @1 = ~a b~ [S] // c\n";
        const read = defaultCore().textRead(text, { format: "tra", profile: "compare" });
        const parts = read.comparison!.map(([kind, start, end]) => ({ kind, text: text.slice(start, end) }));
        expect(parts.filter((p) => p.kind === 1).map((p) => p.text)).toEqual(["a b"]);
        expect(parts.filter((p) => p.kind === 2).map((p) => p.text)).toEqual(["/* h */", "// c"]);
        expect(
            parts
                .filter((p) => p.kind === 0)
                .map((p) => p.text)
                .join(""),
        ).toBe(" @1 =   \n");
    });
});
