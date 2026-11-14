/**
 * Lazy frame delivery: the open sends every frame's GEOMETRY (which the layout needs to size tiles)
 * but only the PIXELS the first paint actually shows. MAPICONS.BAM decodes to 5888 frames / 107 MB
 * of RGBA, of which the rose displays one per cycle - so shipping all of it on open spends the whole
 * budget on frames nobody is looking at.
 */
import { describe, expect, it } from "vitest";
import { serializeFrm } from "@bgforge/binary-editor/image";
import { ImageDocumentModel } from "../../src/image-editor/document-model";
import { framePixels } from "../../src/image-editor/webview/messages";
import { makeMiniFrm } from "./fixtures";

function model(): ImageDocumentModel {
    return ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
}

describe("a view built for a subset of frames", () => {
    it("paints from the owned packet before editable frames are requested", () => {
        const document = model();
        try {
            Object.defineProperty(document.animation, "frames", {
                get() {
                    throw new Error("editable frames requested");
                },
            });
            const view = document.toView({ include: new Set([0]) });
            expect(framePixels(view.pixels, view.frames[0]!)).toEqual(makeMiniFrm().frames[0]?.pixels);
        } finally {
            document.dispose();
        }
    });
    it("owns editable pixels separately from display and preserves unchanged source bytes", () => {
        const bytes = serializeFrm(makeMiniFrm());
        const document = ImageDocumentModel.fromBytes(bytes, "hero.frm");
        try {
            const view = document.toView({ include: new Set([0]) });
            const frame = document.animation.frames[0];
            const painted = view.frames[0];
            if (!frame || !painted) throw new Error("fixture frame missing");
            expect(frame.pixels).toEqual(framePixels(view.pixels, painted));
            expect(frame.pixels.buffer).not.toBe(view.pixels);
            expect(document.getBytes()).toEqual(bytes);
            frame.pixels[0] = 42;
            const saved = ImageDocumentModel.fromBytes(document.getBytes(), "hero.frm");
            try {
                expect(saved.animation.frames[0]?.pixels[0]).toBe(42);
            } finally {
                saved.dispose();
            }
        } finally {
            document.dispose();
        }
    });
    it("carries geometry for every frame, so the layout can size tiles it has no pixels for", () => {
        const full = model().toView();

        const partial = model().toView({ include: new Set([0]) });

        expect(partial.frames.length).toBe(full.frames.length);
        expect(partial.frames.map((f) => [f.width, f.height])).toEqual(full.frames.map((f) => [f.width, f.height]));
    });

    it("packs pixels for the included frames and leaves the rest marked absent", () => {
        const view = model().toView({ include: new Set([1]) });

        const included = view.frames[1];
        const excluded = view.frames[0];
        if (!included || !excluded) throw new Error("fixture needs at least two frames");
        expect(framePixels(view.pixels, included)).toHaveLength(included.width * included.height);
        // Absent, not empty: a zero-length frame is a legal frame, so the distinction has to be explicit.
        expect(framePixels(view.pixels, excluded)).toBeUndefined();
    });

    it("carries only included pixels beside the frame packet header", () => {
        const one = model().toView({ include: new Set([0]) });
        const first = one.frames[0];
        if (!first) throw new Error("fixture has no frames");

        expect(one.pixels.byteLength).toBe(32 + 40 + first.width * first.height);
    });

    it("includes every frame when no subset is named, so existing callers are unchanged", () => {
        const view = model().toView();

        for (const frame of view.frames) {
            expect(framePixels(view.pixels, frame)).toHaveLength(frame.width * frame.height);
        }
    });
});
