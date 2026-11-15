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
    composeRetained,
} from "../../src/image/ie-lazy.ts";
import { parseBamCore, serializeBamCore } from "../../src/image/ie-core.ts";
import { combineBamSourcesCore } from "../../src/image/ie-pair.ts";
import { bandedPair } from "./bam-fixtures.ts";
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

test("replaced pixels, palette and raw encoding remain independent in undo copies", () => {
    const animation = openBamLazy(bytes);
    let copy: IndexedAnimation | undefined;
    try {
        animation.frames[1]!.pixels = new Uint8Array([3, 4, 5, 6]);
        animation.frames[0]!.rawEncoding = new Uint8Array([8]);
        animation.palette = animation.palette.map((color) => ({ ...color, r: 25 }));
        copy = cloneBamAnimation(animation) as IndexedAnimation;
        expect(copy.frames[0]!.rawEncoding).toEqual(new Uint8Array([8]));
        copy.frames[1]!.pixels[0] = 10;
        copy.palette[1]!.r = 90;
        expect(animation.frames[1]!.pixels).toEqual(new Uint8Array([3, 4, 5, 6]));
        expect(animation.palette[1]!.r).toBe(25);
        const packet = bamPacketView(copy)!;
        const span = packet.frames[1]!.span!;
        expect(new Uint8Array(packet.pixels, span.start, span.length)).toEqual(new Uint8Array([10, 4, 5, 6]));
        expect(parseBamCore(writeBamLazy(copy, false)!).palette[1]!.r).toBe(90);
    } finally {
        freeBamPixels(animation);
        if (copy) freeBamPixels(copy);
    }
    expect(cloneBamAnimation(animation)).toBeUndefined();
    expect(bamPacketView(animation)).toBeUndefined();
    expect(writeBamLazy(animation, false)).toBeUndefined();
    expect(() => animation.frames[0]!.pixels).toThrow(/released/);
});

test("a detached collection of retained frames keeps each source alive in its undo copy", () => {
    const left = openBamLazy(bytes);
    const right = openBamLazy(bytes);
    let copy: IndexedAnimation | undefined;
    try {
        const blocks = [{ page: 1, sourceX: 0, sourceY: 0, width: 2, height: 1, targetX: 0, targetY: 0 }];
        Object.assign(left.frames[0]!, { sourceBlocks: blocks });
        const detached: IndexedAnimation = {
            frames: [left.frames[0]!, right.frames[1]!],
            palette: left.palette,
            sequences: [{ frameRefs: [0, 1], facing: "none" }],
            meta: { sourceFormat: "bam" },
        };
        copy = cloneBamAnimation(detached) as IndexedAnimation;
        expect(copy.frames[0]).toHaveProperty("sourceBlocks", blocks);
        freeBamPixels(left);
        freeBamPixels(right);
        const view = bamPacketView(copy)!;
        const span = view.frames[1]!.span!;
        expect(new Uint8Array(view.pixels, span.start, span.length)).toEqual(new Uint8Array([7, 7, 1, 7]));
        expect(copy.frames[0]!.pixels).toEqual(new Uint8Array([1, 7, 1]));
    } finally {
        freeBamPixels(left);
        freeBamPixels(right);
        if (copy) freeBamPixels(copy);
    }
});

test("raw compressed bytes cannot be read after their retained source is released", () => {
    const animation = openBamLazy(bytes);
    const frame = animation.frames[1]!;
    freeBamPixels(animation);
    expect(() => frame.rawEncoding).toThrow(/released/);
    expect(() => withBamFrames(animation, [1], () => undefined)).toThrow(/released/);
});

test("retained composition defers to ordinary models and refuses mismatched animated lengths", () => {
    expect(composeRetained([])).toBeUndefined();
    const ordinary = parseBamCore(bytes);
    expect(composeRetained([ordinary, ordinary])).toBeUndefined();
    ordinary.sequences = [{ frameRefs: [0, 1], facing: "none" }];
    const first = openBamLazy(serializeBamCore(ordinary));
    ordinary.sequences = [{ frameRefs: [0, 1, 0], facing: "none" }];
    const second = openBamLazy(serializeBamCore(ordinary));
    try {
        expect(composeRetained([first, second])).toEqual({ animation: undefined });
    } finally {
        freeBamPixels(first);
        freeBamPixels(second);
    }
});

test("retained pair composition requires a detected base and art in the eastern member", () => {
    const base = openBamLazy(bandedPair(2, [0, 1, 2, 3, 4]));
    const westOnly = openBamLazy(bandedPair(2, [0, 1, 2, 3, 4]));
    const east = openBamLazy(bandedPair(2, [5, 6, 7]));
    const unclassified = openBamLazy(bytes);
    let combined: IndexedAnimation | undefined;
    try {
        expect(combineBamSourcesCore(parseBamCore(bytes), east)).toBeUndefined();
        expect(combineBamSourcesCore(unclassified, east)).toBeUndefined();
        expect(combineBamSourcesCore(base, westOnly)).toBeUndefined();
        combined = combineBamSourcesCore(base, east);
        expect(combined?.meta.directionLayout).toBe("ie8");
        expect(combined?.sequences[5]?.frameRefs.length).toBe(2);
    } finally {
        for (const animation of [base, westOnly, east, unclassified]) freeBamPixels(animation);
        if (combined) freeBamPixels(combined);
    }
});
