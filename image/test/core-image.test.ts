import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { openImage, packetFrames, readFrmCore, readPalCore, encodeCore } from "../src/core.ts";
import { parseFrm } from "./oracles/parse.ts";
import { serializeFrm } from "./oracles/serialize.ts";
import { parsePal } from "./oracles/pal.ts";

const fixtures = path.resolve(import.meta.dirname, "../../crates/image-fallout/tests/fixtures");
function hex(file: string): Uint8Array {
    return new Uint8Array(Buffer.from(fs.readFileSync(path.join(fixtures, file), "utf8").replace(/\s/g, ""), "hex"));
}
const vector = hex("aliased-tail.frm.hex");
describe("owned image boundary", () => {
    it("matches independent FRM metadata and pixels, preserves tails and reopens edits", () => {
        const a = readFrmCore(vector);
        const old = parseFrm(vector);
        expect(a).toEqual(old);
        const doc = openImage(vector, "frm");
        try {
            expect(defaultCore().imageBytes(doc.handle)).toEqual(vector);
            const packet = defaultCore().imageFrames(doc.handle, [0]);
            expect(packetFrames(packet)[0]?.pixels).toEqual(new Uint8Array([7, 9]));
            const saved = packet.slice();
            defaultCore().imageCall(doc.handle, { op: "offset", index: 0, x: 12, y: -5 });
            const edited = readFrmCore(defaultCore().imageBytes(doc.handle));
            expect(edited.frames[0]?.offsetX).toBe(12);
            expect(packet).toEqual(saved);
        } finally {
            defaultCore().imageFree(doc.handle);
        }
        a.frames[0]!.offsetX = 12;
        const output = encodeCore(a, "frm");
        expect(output).toEqual(serializeFrm(a));
        expect(readFrmCore(output).frames[0]?.offsetX).toBe(12);
    });
    it("opens recognizable damage with diagnostics and frees stale handles", () => {
        const doc = openImage(new Uint8Array([0, 0, 0, 4]), "frm");
        expect(doc.diagnostics[0]?.code).toBe("truncated-header");
        defaultCore().imageFree(doc.handle);
        expect(() => defaultCore().imageBytes(doc.handle)).toThrow();
        expect(defaultCore().imageOpen(new Uint8Array([0, 0, 0, 3]), "frm").ok).toBe(false);
    });
    it("matches PAL channels and transports the palette once per revision", () => {
        const raw = new Uint8Array(33536);
        raw.set(hex("palette.pal.hex"));
        raw[800] = 91;
        expect(readPalCore(raw)).toEqual(parsePal(raw));
        const doc = openImage(raw, "pal");
        try {
            expect(defaultCore().imageBytes(doc.handle)).toEqual(raw);
            expect(defaultCore().imageFrames(doc.handle, []).length).toBe(1056);
            expect(defaultCore().imageFrames(doc.handle, [], 1).length).toBe(32);
        } finally {
            defaultCore().imageFree(doc.handle);
        }
    });
});
