import { describe, expect, it } from "vitest";
import {
    readTraFile,
    readTraEntries,
    readInstallerTra,
    rewriteTraEntries,
    appendTraEntries,
    updateTraEntries,
    updateTraFile,
    formatTraText,
} from "../../src/core/tra";
import { defaultCore } from "../../src/core/runtime";

describe("TRA core views", () => {
    it("visits the same concatenated values and UTF-16 positions as the iterable index", () => {
        const text = "// header\n@1 = ~first~ ^ ~ second~\n@2 = ~last~\n";
        const batch = readTraEntries(text);
        const visited: [string, string, number, number, number, number][] = [];
        batch.visit((...entry) => visited.push(entry));
        expect(visited).toEqual([
            ["1", "first second", 1, 0, 1, 24],
            ["2", "last", 2, 0, 2, 11],
        ]);
        expect(
            [...batch].map(({ key, source, line, character, endLine, endCharacter }) => [
                key,
                source,
                line,
                character,
                endLine,
                endCharacter,
            ]),
        ).toEqual(visited);
    });
    it("rewrites existing male values and appends only missing keys", () => {
        const text = "@1 = ~old~ [M] ~female~ [F]\n";
        expect(rewriteTraEntries(text, { 1: "new", 2: "next" })).toBe("@1 = ~new~ [M] ~female~ [F]\n");
        expect(appendTraEntries(text, { 1: "new", 2: "next" })).toBe(`${text}@2 = ~next~\n`);
    });
    it("projects numeric installer keys and refuses a non-string value", () => {
        expect([...readInstallerTra("@01 = ~first~\n@2 = ~second~\n")]).toEqual([
            [1, "first"],
            [2, "second"],
        ]);
        expect(() => readInstallerTra("@2 = @01\n")).toThrow("@2 has no string");
    });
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
