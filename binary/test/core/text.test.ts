import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { defaultCore } from "@bgforge/binary/core";

const root = path.resolve(import.meta.dirname, "../../..");
const encoder = new TextEncoder();

describe("text core", () => {
    it("pins the compiled text specification to the checked-in declaration", () => {
        expect(defaultCore().info().textSpecs).toEqual([
            fs.readFileSync(path.join(root, "crates/formats-ie/spec/ids.json"), "utf8"),
        ]);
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
