import fs from "node:fs";
import path from "node:path";
import { expect, test, vi } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import {
    openBamLazy,
    prepareBamPixels,
    bamPacketView,
    cloneBamAnimation,
    freeBamPixels,
    writeBamLazy,
    withBamFrames,
} from "../../src/image/ie-lazy.ts";
import { parseBamCore } from "../../src/image/ie-core.ts";
import type { IndexedAnimation } from "../../src/image/model/animation.ts";
import { deflateSync } from "node:zlib";
const file = path.resolve(import.meta.dirname, "../../../crates/image-ie/tests/fixtures/raw-rle.bam.hex");
const bytes = new Uint8Array(Buffer.from(fs.readFileSync(file, "utf8").replaceAll(/\s/g, ""), "hex"));
test("direct BAMC reads use host inflate and preserve the compressed source", () => {
    const compressed = new Uint8Array(12 + deflateSync(bytes).length);
    compressed.set(Buffer.from("BAMCV1  "));
    new DataView(compressed.buffer).setUint32(8, bytes.length, true);
    compressed.set(deflateSync(bytes), 12);
    const spy = vi.spyOn(defaultCore(), "imageOpen");
    const a = openBamLazy({ byteLength: compressed.length, readInto: (target) => target.set(compressed) });
    try {
        expect(spy.mock.calls[0]?.[2]).toBeTypeOf("function");
        expect(a.frames[1]!.pixels).toEqual(new Uint8Array([7, 7, 1, 7]));
        expect(writeBamLazy(a, true)).toEqual(compressed);
    } finally {
        freeBamPixels(a);
        spy.mockRestore();
    }
});
test("opens BAM tables without pixel calls and owns selected packet views", () => {
    const spy = vi.spyOn(defaultCore(), "withImageFrames");
    const a = openBamLazy(bytes);
    try {
        expect(spy).toHaveBeenCalledTimes(0);
        const view = bamPacketView(a, new Set([1]))!;
        expect(spy).toHaveBeenCalledTimes(1);
        const span = view.frames[1]!.span!;
        expect(new Uint8Array(view.pixels, span.start, span.length)).toEqual(new Uint8Array([7, 7, 1, 7]));
        expect(a.palette[1]).toEqual({ r: 4, g: 5, b: 6, a: 128 });
        expect(spy).toHaveBeenCalledTimes(1);
        defaultCore().imageDefaultPalette();
        expect(new Uint8Array(view.pixels, span.start, span.length)).toEqual(new Uint8Array([7, 7, 1, 7]));
    } finally {
        freeBamPixels(a);
        spy.mockRestore();
    }
});
test("preserves raw bytes across clones and serializes changed indexed pixels", () => {
    const a = openBamLazy(bytes);
    let clone: IndexedAnimation | undefined;
    try {
        prepareBamPixels(a, new Set([1]));
        expect(a.frames[1]!.rleEncoded).toBe(true);
        expect(a.frames[1]!.rawEncoding).toEqual(new Uint8Array([7, 1, 1, 7, 255]));
        expect(writeBamLazy(a, false)).toEqual(bytes);
        clone = cloneBamAnimation(a) as IndexedAnimation;
        expect(writeBamLazy(clone, false)).toEqual(bytes);
        clone.frames[1]!.pixels[0] = 5;
        const encoded = writeBamLazy(clone, true)!;
        const reopened = parseBamCore(encoded);
        expect(reopened.frames[1]!.pixels).toEqual(new Uint8Array([5, 7, 1, 7]));
        expect(reopened.frames[1]!.rleEncoded).toBe(true);
    } finally {
        freeBamPixels(a);
        if (clone) freeBamPixels(clone);
    }
});
test("geometry and undo copies keep unedited frames in the core", () => {
    const a = openBamLazy(bytes);
    let copy: IndexedAnimation | undefined;
    const spy = vi.spyOn(defaultCore(), "imageFrames");
    try {
        expect(a.frames[1]!.width).toBe(4);
        copy = cloneBamAnimation(a) as IndexedAnimation;
        expect(spy).toHaveBeenCalledTimes(0);
        const view = bamPacketView(copy, new Set([1]))!;
        const span = view.frames[1]!.span!;
        expect(new Uint8Array(view.pixels, span.start, span.length)).toEqual(new Uint8Array([7, 7, 1, 7]));
        expect(Object.hasOwn(copy.frames[0]!, "pixels")).toBe(false);
        freeBamPixels(a);
        expect(copy.frames[1]!.pixels).toEqual(new Uint8Array([7, 7, 1, 7]));
        copy.frames[1]!.pixels[0] = 5;
        expect(parseBamCore(writeBamLazy(copy, false)!).frames[1]!.pixels[0]).toBe(5);
    } finally {
        freeBamPixels(a);
        if (copy) freeBamPixels(copy);
        spy.mockRestore();
    }
});
test("leased batches reject core reentry and preserve lazy frames across saves", () => {
    const a = openBamLazy(bytes);
    try {
        withBamFrames(a, [1], (frames) => {
            if (!frames.size) return;
            expect(() => defaultCore().info()).toThrow(/input|lease|read/i);
            expect(frames.get(1)!.pixels).toEqual(new Uint8Array([7, 7, 1, 7]));
        });
        expect(writeBamLazy(a, false)).toEqual(bytes);
        expect(a.frames.every((frame) => !Object.hasOwn(frame, "pixels"))).toBe(true);
        a.frames[1]!.pixels[0] = 42;
        expect(Object.hasOwn(a.frames[0]!, "pixels")).toBe(false);
        expect(parseBamCore(writeBamLazy(a, false)!).frames[1]!.pixels[0]).toBe(42);
        expect(Object.hasOwn(a.frames[0]!, "pixels")).toBe(false);
    } finally {
        freeBamPixels(a);
    }
});
