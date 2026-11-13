import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { defaultCore } from "@bgforge/binary/core";

const root = path.resolve(import.meta.dirname, "../../..");
const encoder = new TextEncoder();

describe("text core", () => {
    it("pins the compiled text specifications to the checked-in declarations", () => {
        expect(defaultCore().info().textSpecs).toEqual(
            ["ids", "two-da"].map((name) =>
                fs.readFileSync(path.join(root, `crates/formats-ie/spec/${name}.json`), "utf8"),
            ),
        );
    });
    it("implements the 2DA specification's tolerant archive cases", () => {
        const spec = JSON.parse(fs.readFileSync(path.join(root, "crates/formats-ie/spec/two-da.json"), "utf8")) as {
            version: number;
            cases: { text: string; columns: string[]; rows: { name: string; cells: string[] }[] }[];
        };
        expect(spec.cases.length).toBeGreaterThan(0);
        for (const example of spec.cases) {
            const result = defaultCore().textRead(encoder.encode(example.text), { format: "2da", profile: "archive" });
            expect(result.columns).toEqual(example.columns);
            expect(result.rows).toEqual(example.rows);
            expect(result.specVersion).toBe(spec.version);
        }
    });

    it("uses one UTF-8 editor transport and refuses a lossy surrogate write", () => {
        const text = "2DA V1.0\n*\n A B\n0 \uD83D\uDE00 X\n1 \uD800 Y";
        const read = defaultCore().textRead(text, { format: "2da", profile: "editor" });
        expect(read.tokens[0]).toEqual([3, 0, 2, 2, 5, 1]);
        expect(read.diagnostics.some((d) => d.code === "invalid-surrogate")).toBe(true);
        const write = defaultCore().textFormat(text, { format: "2da", profile: "editor" });
        expect(write.text).toBe(text);
        expect(write.warning).toMatch(/invalid text encoding/);
        expect(write.diagnostics.some((d) => d.code === "invalid-surrogate")).toBe(true);
    });

    it("shares the WeiDU zero-minimum policy across text callers", () => {
        const result = defaultCore().textRead("\r\nA B\r\n \t\nC\n", {
            format: "2da",
            profile: "installer",
            minColumns: 0,
        });
        expect(result.entries).toEqual([["A", "B"], [], ["C"]]);
    });

    it("implements the IDS specification's consumer cases", () => {
        const spec = JSON.parse(fs.readFileSync(path.join(root, "crates/formats-ie/spec/ids.json"), "utf8")) as {
            format: "ids";
            version: number;
            cases: { profile: "archive" | "animation"; text: string; entries: [number, string][] }[];
        };
        expect(spec.cases.length).toBeGreaterThan(0);
        for (const example of spec.cases) {
            const result = defaultCore().textRead(encoder.encode(example.text), {
                format: "ids",
                profile: example.profile,
            });
            expect(result.values.length).toBe(result.names.length);
            expect(result.values.map((value, i) => [value, result.names[i]])).toEqual(example.entries);
            expect(result.specVersion).toBe(spec.version);
        }
    });

    it("returns malformed row spans beside readable rows", () => {
        const result = defaultCore().textRead(encoder.encode("1 GOOD\r\nbad\r\n2 ALSO_GOOD"), {
            format: "ids",
            profile: "archive",
        });
        expect(result.values.map((value, i) => [value, result.names[i]])).toEqual([
            [1, "GOOD"],
            [2, "ALSO_GOOD"],
        ]);
        expect(result.diagnostics).toEqual([
            {
                severity: "warning",
                code: "invalid-row",
                message: "Expected a numeric IDS value and a name",
                span: { start: { line: 1, character: 0 }, end: { line: 1, character: 3 }, byteStart: 8, byteEnd: 11 },
            },
        ]);
    });
});
