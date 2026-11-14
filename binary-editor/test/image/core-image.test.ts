import fs from "node:fs";
import path from "node:path";
import { describe, expect, it, vi } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import {
    openImage,
    packetFrames,
    readFrmCore,
    readPalCore,
    encodeCore,
    openFrmLazy,
    prepareFrmPixels,
    freeFrmPixels,
    writeFrmCore,
    cloneImageAnimation,
    combineFrmLazy,
    withFirstImageFrame,
} from "../../src/image/core.ts";
import { parseFrm } from "./oracles/parse.ts";
import { serializeFrm } from "./oracles/serialize.ts";
import { parsePal } from "./oracles/pal.ts";

const fixtures = path.resolve(import.meta.dirname, "../../../crates/image-fallout/tests/fixtures");
function hex(file: string): Uint8Array {
    return new Uint8Array(Buffer.from(fs.readFileSync(path.join(fixtures, file), "utf8").replaceAll(/\s/g, ""), "hex"));
}
const vector = hex("aliased-tail.frm.hex");
it("samples an FRM frame without exposing it across a later core call", () => {
    const pixels = withFirstImageFrame(vector, "frm", (frame) => {
        expect(() => defaultCore().info()).toThrow(/lease|read/i);
        return new Uint8Array(frame.pixels);
    });
    defaultCore().imageDefaultPalette();
    expect(pixels).toEqual(new Uint8Array([7, 9]));
});
describe("owned image boundary", () => {
    it("retains table geometry after subsequent core output replaces its scratch buffer", () => {
        const metadata = openImage(vector, "frm");
        try {
            const large = openImage(new Uint8Array(32 * 1024 * 1024), "pal");
            defaultCore().imageFree(large.handle);
            const packet = defaultCore().imageFrames(metadata.handle, [0]);
            expect(metadata.frames[0]).toMatchObject({ width: 2, height: 1, offsetX: -2, offsetY: 0 });
            expect(packetFrames(packet)[0]?.pixels).toEqual(new Uint8Array([7, 9]));
        } finally {
            defaultCore().imageFree(metadata.handle);
        }
    });
    it("combines split tables without fetching pixels and batches the first view after freeing inputs", () => {
        const spy = vi.spyOn(defaultCore(), "withImageFrames");
        const animation = combineFrmLazy([vector, vector, vector, vector, vector, vector]);
        try {
            expect(spy).not.toHaveBeenCalled();
            prepareFrmPixels(animation, new Set([0, 1, 2, 3, 4, 5]));
            expect(spy).toHaveBeenCalledTimes(1);
            expect(animation.frames.map((f) => [...f.pixels])).toEqual(Array.from({ length: 6 }, () => [7, 9]));
        } finally {
            freeFrmPixels(animation);
            spy.mockRestore();
        }
    });
    it("keeps selected lazy frames editable and independent of later input changes", () => {
        const bytes = new Uint8Array(vector);
        const animation = openFrmLazy(bytes);
        try {
            bytes.fill(0);
            prepareFrmPixels(animation, new Set([0]));
            const frame = animation.frames[0];
            if (!frame) throw new Error("fixture frame missing");
            expect(frame.pixels).toEqual(new Uint8Array([7, 9]));
            frame.pixels = new Uint8Array([11, 12]);
            delete frame.rawEncoding;
            expect(frame.rawEncoding).toBeUndefined();
            expect(readFrmCore(writeFrmCore(animation)).frames[0]?.pixels).toEqual(new Uint8Array([11, 12]));
        } finally {
            freeFrmPixels(animation);
        }
    });
    it("opens tables without decoding, batches selected pixels and retains raw bytes in copies", () => {
        const original = readFrmCore(vector);
        const frame = original.frames[0];
        if (!frame) throw new Error("fixture frame missing");
        original.frames.push({ ...frame, pixels: new Uint8Array([3, 4]) });
        original.sequences.forEach((s) => s.frameRefs.push(1));
        const raw = encodeCore(original, "frm");
        const spy = vi.spyOn(defaultCore(), "withImageFrames");
        const animation = openFrmLazy(raw);
        try {
            expect(spy).not.toHaveBeenCalled();
            prepareFrmPixels(animation, new Set([1]));
            expect(spy).toHaveBeenCalledTimes(1);
            expect(animation.frames[1]?.pixels).toEqual(new Uint8Array([3, 4]));
            expect(spy).toHaveBeenCalledTimes(1);
            const copy = cloneImageAnimation(animation);
            if (copy.colorModel === "rgba") throw new Error("expected indexed copy");
            expect(writeFrmCore(copy)).toEqual(raw);
        } finally {
            freeFrmPixels(animation);
            spy.mockRestore();
        }
    });
    it("matches independent FRM metadata and pixels, preserves tails and reopens edits", () => {
        const a = readFrmCore(vector);
        const old = parseFrm(vector);
        expect(a).toEqual(old);
        const doc = openImage(vector, "frm");
        try {
            expect(defaultCore().imageBytes(doc.handle)).toEqual(vector);
            const packet = defaultCore().imageFrames(doc.handle, [0]);
            expect(packetFrames(packet)[0]?.pixels).toEqual(new Uint8Array([7, 9]));
            const saved = new Uint8Array(packet);
            defaultCore().imageCall(doc.handle, { op: "offset", index: 0, x: 12, y: -5 });
            const edited = readFrmCore(defaultCore().imageBytes(doc.handle));
            expect(edited.frames[0]?.offsetX).toBe(12);
            expect(packet).toEqual(saved);
        } finally {
            defaultCore().imageFree(doc.handle);
        }
        const frame = a.frames[0];
        if (!frame) throw new Error("fixture frame missing");
        frame.offsetX = 12;
        const output = encodeCore(a, "frm");
        expect(output).toEqual(serializeFrm(a));
        expect(readFrmCore(output).frames[0]?.offsetX).toBe(12);
    });
    it("opens recognizable damage with diagnostics and frees stale handles", () => {
        const doc = openImage(new Uint8Array([0, 0, 0, 4]), "frm");
        expect(doc.diagnostics[0]?.code).toBe("truncated-header");
        defaultCore().imageFree(doc.handle);
        expect(() => defaultCore().imageBytes(doc.handle)).toThrow(/handle/);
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
