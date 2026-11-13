import fs from "node:fs";
import path from "node:path";
import { expect, test } from "vitest";
import { effParser } from "../src/eff";
import {
    buildCanonicalEffJsonSnapshot,
    createCanonicalEffJsonSnapshot,
    loadCanonicalEffJsonSnapshot,
} from "../src/eff/json-snapshot";
const fixture = fs.readFileSync(path.join(import.meta.dirname, "fixtures/eff/values.eff"));
test("a truncated EFF exposes findings and refuses serialization", () => {
    const result = effParser.parse(fixture.subarray(0, 128));
    expect(result.errors).toEqual(["EFF effect needs 264 bytes at offset 8, file has 128"]);
    expect(result.unreadableSections).toEqual(["effects"]);
    expect(() => effParser.serialize(result)).toThrow("could not be read");
});
test("a trailing byte is reported and retained through the parser API", () => {
    const bytes = new Uint8Array([...fixture, 0, 255, 42]);
    const parsed = effParser.parse(bytes);
    expect(parsed.warnings).toContain("3 trailing bytes after the EFF effect are preserved without interpretation");
    expect(effParser.serialize(parsed)).toEqual(bytes);
});
test("a snapshot preserves trailing bytes", () => {
    const bytes = new Uint8Array([...fixture, 0, 255, 42]);
    const json = createCanonicalEffJsonSnapshot(effParser.parse(bytes));
    expect(loadCanonicalEffJsonSnapshot(json).bytes).toEqual(bytes);
});
test("an older snapshot without value warnings loads with current findings", () => {
    const bytes = new Uint8Array(fixture);
    new DataView(bytes.buffer).setUint32(0x14, 0xffff_ffff, true);
    const snapshot = buildCanonicalEffJsonSnapshot(effParser.parse(bytes));
    delete snapshot.warnings;
    const loaded = loadCanonicalEffJsonSnapshot(JSON.stringify(snapshot));
    expect(loaded.bytes).toEqual(bytes);
    expect(loaded.parseResult.warnings?.join(" ")).toContain("target");
});
