import { expect, test, vi } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { serializeBamV2, openBamV2Lazy, type RgbaAnimation } from "@bgforge/binary-editor/image";
import { bamPacketView, cloneBamAnimation, freeBamPixels } from "../../src/image/ie-lazy.ts";

function source(): RgbaAnimation {
    const animation: RgbaAnimation = {
        colorModel: "rgba",
        meta: { sourceFormat: "bamv2", fps: 15 },
        frames: [0, 1].map((n) => ({
            width: 2,
            height: 1,
            offsetX: n,
            offsetY: 0,
            pixels: new Uint8Array([255, 0, 0, 255, 0, 255, 0, 255]),
        })),
        sequences: [{ frameRefs: [0, 1], facing: "none" }],
    };
    const encoded = serializeBamV2(animation, { basePage: 10 });
    const pages = new Map(encoded.pages.map((p) => [p.page, p.bytes]));
    return openBamV2Lazy(encoded.bam, (p) => pages.get(p));
}

test("retained RGBA snapshots survive source disposal without owning display pixels", () => {
    const animation = source();
    expect(animation.sequences.every((sequence) => sequence.facing === "none")).toBe(true);
    const snapshot = cloneBamAnimation(animation);
    if (!snapshot || snapshot.colorModel !== "rgba") throw new Error("Expected a retained RGBA snapshot");
    freeBamPixels(animation);
    const read = vi.spyOn(defaultCore(), "withImageSourceFrames");
    try {
        const first = bamPacketView(snapshot, new Set([0]))!;
        const span = first.frames[0]!.span!;
        const saved = new Uint8Array(first.pixels, span.start, span.length).slice();
        bamPacketView(snapshot, new Set([1]));
        defaultCore().imageDefaultPalette();
        expect(new Uint8Array(first.pixels, span.start, span.length)).toEqual(saved);
        expect(read).toHaveBeenCalledTimes(2);
        expect(snapshot.frames.every((f) => !Object.hasOwn(f, "pixels"))).toBe(true);
        expect(snapshot.frames[0]!.pixels).toEqual(saved);
        expect(Object.hasOwn(snapshot.frames[1]!, "pixels")).toBe(false);
        const edited = cloneBamAnimation(snapshot);
        if (!edited || edited.colorModel !== "rgba") throw new Error("Expected a retained RGBA clone");
        try {
            edited.frames[0]!.pixels[0] = 1;
            expect(snapshot.frames[0]!.pixels[0]).toBe(saved[0]);
        } finally {
            freeBamPixels(edited);
        }
    } finally {
        freeBamPixels(snapshot);
        read.mockRestore();
    }
    expect(() => snapshot.frames[1]!.pixels).toThrow(/released/);
});

test("retained BAM v2 reports unreadable pages without losing frame geometry", () => {
    const animation = source();
    if (!animation.sourceBytes) throw new Error("Expected source bytes");
    const missing = openBamV2Lazy(animation.sourceBytes, () => undefined);
    const damaged = openBamV2Lazy(animation.sourceBytes, () => new Uint8Array([1, 2, 3]));
    try {
        expect(missing.frames.map((f) => [f.width, f.height])).toEqual([
            [2, 1],
            [2, 1],
        ]);
        expect(missing).toHaveProperty(
            "diagnostics",
            expect.arrayContaining([expect.objectContaining({ code: "missing-page" })]),
        );
        expect(damaged).toHaveProperty(
            "diagnostics",
            expect.arrayContaining([expect.objectContaining({ code: "page-data" })]),
        );
    } finally {
        freeBamPixels(missing);
        freeBamPixels(damaged);
        freeBamPixels(animation);
    }
});

test("BAM v2 saves build one temporary payload without owning editable frame pixels", () => {
    const animation = source();
    delete animation.sourceBytes;
    try {
        const saved = serializeBamV2(animation, { emitUnchangedPages: true });
        expect(saved.bam.subarray(0, 8)).toEqual(new TextEncoder().encode("BAM V2  "));
        expect(saved.pages.length).toBeGreaterThan(0);
        expect(animation.frames.every((f) => !Object.hasOwn(f, "pixels"))).toBe(true);
    } finally {
        freeBamPixels(animation);
    }
});

test("FRM saves and edited snapshots retain deferred pixels and opaque source bytes", async () => {
    const { readFileSync } = await import("node:fs");
    const { resolve } = await import("node:path");
    const { openFrmLazy, writeFrmCore, cloneImageAnimation, freeFrmPixels, readFrmCore } =
        await import("../../src/image/core.ts");
    const hex = readFileSync(
        resolve(import.meta.dirname, "../../../crates/image-fallout/tests/fixtures/aliased-tail.frm.hex"),
        "utf8",
    );
    const bytes = new Uint8Array(Buffer.from(hex.replaceAll(/\s/g, ""), "hex"));
    const original = openFrmLazy(bytes);
    const snapshot = cloneImageAnimation(original);
    if (snapshot.colorModel === "rgba") throw new Error("Expected an indexed snapshot");
    try {
        expect(writeFrmCore(original)).toEqual(bytes);
        expect(original.frames.every((f) => !Object.hasOwn(f, "pixels"))).toBe(true);
        const fps = (snapshot.meta.fps ?? 0) + 1;
        snapshot.meta.fps = fps;
        const saved = writeFrmCore(snapshot);
        expect(readFrmCore(saved).meta.fps).toBe(fps);
        expect(snapshot.frames.every((f) => !Object.hasOwn(f, "pixels"))).toBe(true);
        freeFrmPixels(original);
        expect(writeFrmCore(snapshot)).toEqual(saved);
    } finally {
        freeFrmPixels(original);
        freeFrmPixels(snapshot);
    }
});

test("mixed retained members use the native output colour model", async () => {
    const { serializeBamV1, emptyPalette } = await import("@bgforge/binary-editor/image");
    const { openBamLazy, composeRetained } = await import("../../src/image/ie-lazy.ts");
    const indexed = openBamLazy(
        serializeBamV1({
            palette: emptyPalette(),
            meta: { sourceFormat: "bam", transparentIndex: 0 },
            frames: [0, 1].map((n) => ({
                width: 2,
                height: 1,
                offsetX: n,
                offsetY: 0,
                pixels: new Uint8Array([1, 1]),
            })),
            sequences: [{ frameRefs: [0, 1], facing: "none" }],
        }),
    );
    const rgba = source();
    const indexedOnly = composeRetained([indexed, indexed])?.animation;
    const combined = composeRetained([indexed, rgba])?.animation;
    try {
        expect(indexedOnly?.meta.sourceFormat).toBe("bam");
        expect(indexedOnly?.sequences.every((sequence) => sequence.facing === "none")).toBe(true);
        expect(combined?.colorModel).toBe("rgba");
        expect(combined?.meta.sourceFormat).toBe("bamv2");
        expect(combined?.sequences.every((sequence) => sequence.facing === "none")).toBe(true);
    } finally {
        freeBamPixels(indexed);
        freeBamPixels(rgba);
        if (indexedOnly) freeBamPixels(indexedOnly);
        if (combined) freeBamPixels(combined);
    }
});
