import { expect, test } from "vitest";
import { decodeBcCore, encodeBc3Core } from "../../src/image/ie-v2-core.ts";

test("carries independent BC1 block pixels across the byte interface", () => {
    const pixels = decodeBcCore(new Uint8Array([0, 248, 31, 0, 228, 228, 228, 228]), 4, 4, "bc1");
    expect([...pixels.subarray(0, 16)]).toEqual([255, 0, 0, 255, 0, 0, 255, 255, 170, 0, 85, 255, 85, 0, 170, 255]);
});
test("encodes the independent clamped one-pixel BC3 vector", () => {
    expect([...encodeBc3Core(new Uint8Array([255, 0, 0, 127]), 1, 1)]).toEqual([
        127, 127, 0, 0, 0, 0, 0, 0, 0, 248, 0, 248, 0, 0, 0, 0,
    ]);
});
test("refuses short raw blocks and mismatched write payloads", () => {
    expect(() => decodeBcCore(new Uint8Array(7), 4, 4, "bc1")).toThrow(/truncated/);
    expect(() => encodeBc3Core(new Uint8Array(3), 1, 1)).toThrow(/payload/);
});
