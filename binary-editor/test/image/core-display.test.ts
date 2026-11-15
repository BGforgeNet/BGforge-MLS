import fs from "node:fs";
import path from "node:path";
import { expect, test } from "vitest";
import {
    firstFrmFrame,
    frmPacketView,
    openFrmLazy,
    freeFrmPixels,
    prepareFrmPixels,
    indexedPngCore,
    warmImageCore,
    withFirstImageFrame,
    openImage,
    animationFromHandle,
    modelInput,
} from "../../src/image/core.ts";
import { defaultCore } from "@bgforge/binary/core";
import { decodeIndexedPng } from "../../src/image/png/decode.ts";
import { emptyPalette, mirrorFrame } from "../../src/image/model/animation.ts";
import { encodeIndexedPng } from "../../src/image/png/encode.ts";
import { packArtifacts, unpackArtifacts } from "../../src/image/core-artifacts.ts";

const bytes = new Uint8Array(
    Buffer.from(
        fs
            .readFileSync(
                path.resolve(import.meta.dirname, "../../../crates/image-fallout/tests/fixtures/aliased-tail.frm.hex"),
                "utf8",
            )
            .replaceAll(/\s/g, ""),
        "hex",
    ),
);

test("warm image reads return an owned first frame and reject unidentified input", () => {
    warmImageCore();
    const frame = firstFrmFrame(bytes);
    const sampled = withFirstImageFrame(bytes, "frm", (first) => ({
        width: first.width,
        height: first.height,
        pixels: new Uint8Array(first.pixels),
    }));
    expect(sampled).toEqual({ width: frame.width, height: frame.height, pixels: frame.pixels });
    expect(frame.pixels).toEqual(new Uint8Array([7, 9]));
    expect(() => withFirstImageFrame(new Uint8Array(4), "frm", () => 0)).toThrow(/identify/);
});

test("FRM display packets preserve geometry and selected pixels before and after editable access", () => {
    const animation = openFrmLazy(bytes);
    try {
        const first = frmPacketView(animation, new Set([0, -1, 0.5, 999]))!;
        const span = first.frames[0]!.span!;
        expect([first.frames[0]!.width, first.frames[0]!.height]).toEqual([2, 1]);
        expect(new Uint8Array(first.pixels, span.start, span.length)).toEqual(new Uint8Array([7, 9]));
        const all = frmPacketView(animation)!;
        expect(all.frames.every((frame) => frame.span?.length === frame.width * frame.height)).toBe(true);
        animation.frames[0]!.offsetX = 12;
        prepareFrmPixels(animation, new Set([0]));
        animation.frames[0]!.pixels[0] = 5;
        const edited = frmPacketView(animation)!;
        const editedSpan = edited.frames[0]!.span!;
        expect(edited.frames[0]!.offsetX).toBe(12);
        expect(new Uint8Array(edited.pixels, editedSpan.start, editedSpan.length)).toEqual(new Uint8Array([5, 9]));
        expect(new Uint8Array(first.pixels, span.start, span.length)).toEqual(new Uint8Array([7, 9]));
    } finally {
        freeFrmPixels(animation);
    }
    expect(frmPacketView(animation)).toBeUndefined();
});

test("indexed thumbnails make only the selected palette entry transparent", () => {
    const palette = emptyPalette();
    palette[1] = { r: 12, g: 34, b: 56, a: 3 };
    const png = decodeIndexedPng(indexedPngCore(2, 1, new Uint8Array([0, 1]), palette, 1));
    expect(png.width).toBe(2);
    expect(png.height).toBe(1);
    expect(png.pixels).toEqual(new Uint8Array([0, 1]));
    expect(png.transparentIndex).toBe(1);
    expect(png.palette?.[1]).toEqual({ r: 12, g: 34, b: 56, a: 255 });
    expect(palette[1]!.a).toBe(3);
});

test("artifact transport preserves names and bytes and refuses damaged envelopes", () => {
    const files = new Map([["frame.png", new Uint8Array([1, 2, 3])]]);
    const packed = packArtifacts(files);
    expect(unpackArtifacts(packed)).toEqual(files);
    const invalid = new Uint8Array(packed);
    invalid[0] = 0;
    expect(() => unpackArtifacts(invalid)).toThrow("Invalid artifact packet");
    expect(() => unpackArtifacts(packed.subarray(0, -1))).toThrow("Truncated artifact packet");
    const trailing = new Uint8Array(packed.length + 1);
    trailing.set(packed);
    expect(() => unpackArtifacts(trailing)).toThrow("Trailing artifact packet bytes");
});

test("incomplete frame buffers fill missing pixels with index zero when mirrored or exported", () => {
    const frame = { width: 2, height: 1, offsetX: 0, offsetY: 0, pixels: new Uint8Array([7]) };
    expect(mirrorFrame(frame).pixels).toEqual(new Uint8Array([0, 7]));
    const png = encodeIndexedPng(2, 1, frame.pixels, emptyPalette(), 0);
    expect(decodeIndexedPng(png).pixels).toEqual(new Uint8Array([7, 0]));
});

test("FRM model projection supplies defaults when optional metadata is absent", () => {
    const metadata = openImage(bytes, "frm");
    try {
        const model = animationFromHandle({
            ...metadata,
            fps: undefined,
            actionFrame: undefined,
            directionX: undefined,
            directionY: undefined,
            sequences: Array.from({ length: 7 }, () => [0]),
        });
        expect(model.meta).toMatchObject({
            fps: 0,
            actionFrame: 0,
            dirOffsetsX: [0, 0, 0, 0, 0, 0],
            dirOffsetsY: [0, 0, 0, 0, 0, 0],
        });
        expect(model.sequences[6]).toEqual({ frameRefs: [0], facing: "none" });
        expect(model.frames[0]!.pixels).toEqual(new Uint8Array([7, 9]));
    } finally {
        defaultCore().imageFree(metadata.handle);
    }
});

test("saving retained frames rejects geometry that no longer matches their pixel count", () => {
    const animation = openFrmLazy(bytes);
    try {
        animation.frames[0]!.width = 1;
        expect(() => modelInput(animation, "frm")).toThrow("Image frame pixels do not match dimensions");
    } finally {
        freeFrmPixels(animation);
    }
});
