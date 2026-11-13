import fs from "node:fs";
import path from "node:path";
import { expect, test } from "vitest";
import { effParser } from "../src/eff";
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
