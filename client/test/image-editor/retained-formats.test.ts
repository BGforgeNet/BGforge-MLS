import { describe, expect, it } from "vitest";
import { serializeFrm } from "@bgforge/binary-editor/image";
import { ImageDocumentModel } from "../../src/image-editor/document-model";
import { makeMiniFrm } from "./fixtures";
import { framePixels } from "../../src/image-editor/webview/messages";

describe("retained image formats", () => {
    it("FRM display and geometry edits retain no owned frame pixels", () => {
        const document = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
        try {
            const view = document.toView();
            expect(framePixels(view.pixels, view.frames[0]!)).toEqual(makeMiniFrm().frames[0]!.pixels);
            for (const frame of document.animation.frames) {
                expect(Object.hasOwn(frame, "pixels")).toBe(false);
            }
            document.applyMetaPatch({ fps: 12 });
            for (const frame of document.animation.frames) {
                expect(Object.hasOwn(frame, "pixels")).toBe(false);
            }
        } finally {
            document.dispose();
        }
    });
});

it("BAM v2 display and undo snapshots keep pixels in the core", async () => {
    const { openBamV2Lazy, serializeBamV2, convertToRgba } = await import("@bgforge/binary-editor/image");
    const input = convertToRgba(makeMiniFrm());
    const saved = serializeBamV2(input, { basePage: 10 });
    const pages = new Map(saved.pages.map((p) => [p.page, p.bytes]));
    const document = ImageDocumentModel.fromRgbaAnimation(
        openBamV2Lazy(saved.bam, (page) => pages.get(page)),
        "hero.bam",
    );
    try {
        const view = document.toView();
        expect(framePixels(view.pixels, view.frames[0]!)).toHaveLength(4);
        for (const frame of document.animation.frames) expect(Object.hasOwn(frame, "pixels")).toBe(false);
        expect(document.getBytes()).toEqual(saved.bam);
    } finally {
        document.dispose();
    }
});

it("generic composition uses edited geometry from retained models", async () => {
    const { composeSetMember } = await import("@bgforge/binary-editor/animation");
    const input = makeMiniFrm();
    for (const frame of input.frames) {
        frame.width = 2;
        frame.pixels = new Uint8Array([1, 2]);
    }
    const bytes = serializeFrm(input);
    const first = ImageDocumentModel.fromBytes(bytes, "first.frm");
    const second = ImageDocumentModel.fromBytes(bytes, "second.frm");
    try {
        first.animation.frames[0]!.offsetX = 4;
        const result = composeSetMember([first.animation, second.animation]);
        expect(result?.frames[0]?.width).toBe(6);
    } finally {
        first.dispose();
        second.dispose();
    }
});
