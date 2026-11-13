import fs from "node:fs";
import path from "node:path";
import { expect, it } from "vitest";

it("pins the TLK wire layout and compatibility policies", () => {
    const spec = JSON.parse(
        fs.readFileSync(path.resolve(import.meta.dirname, "../../crates/formats-ie/spec/tlk.json"), "utf8"),
    );
    expect(spec.headerBytes).toBe(18);
    expect(spec.entryBytes).toBe(26);
    expect(spec.header.map((f: { offset: number; size: number }) => [f.offset, f.size])).toEqual([
        [0, 4],
        [4, 4],
        [8, 2],
        [10, 4],
        [14, 4],
    ]);
    expect(spec.entry.map((f: { offset: number; size: number }) => [f.offset, f.size])).toEqual([
        [0, 2],
        [2, 8],
        [10, 4],
        [14, 4],
        [18, 4],
        [22, 4],
    ]);
    expect(spec.identity).toEqual({ signature: "TLK ", versionPrefix: "V1", minimumBytes: 18 });
    expect(spec.display).toEqual({
        textFlag: 1,
        nul: "first",
        defaultEncoding: "strict-utf8-then-windows-1252",
        searchLimit: 100,
        buildChunk: 2048,
    });
    expect(spec.append).toEqual({ flags: 7, reuse: "first-exact-raw-text-with-zero-sound", encoding: "caller-bytes" });
    expect(spec.recovery).toBe("open-with-diagnostics");
    expect(spec.unchangedEncode).toBe("byte-identical");
});
