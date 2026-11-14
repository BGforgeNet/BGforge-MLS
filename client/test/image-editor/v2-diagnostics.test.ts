import { expect, test } from "vitest";
import { decodeBamV2Core } from "../../../binary-editor/src/image/ie-v2-core";
import { ImageDocumentModel } from "../../src/image-editor/document-model";

test("keeps an opened truncated BAM v2 and carries its source diagnostic to the view", () => {
    const bytes = new TextEncoder().encode("BAM V2  ");
    const animation = decodeBamV2Core(bytes, () => undefined);
    const model = ImageDocumentModel.fromRgbaAnimation(animation, "damaged.bam");
    try {
        const view = model.toView();
        expect(view.diagnostics).toEqual(["BAM v2 header is truncated"]);
        expect(view.frames).toEqual([]);
        expect(model.saveArtifacts().bytes).toEqual(bytes);
    } finally {
        model.dispose();
    }
});

test("keeps oversized frame geometry without allocating its declared pixels", () => {
    const bytes = new Uint8Array(44);
    bytes.set(new TextEncoder().encode("BAM V2  "));
    const view = new DataView(bytes.buffer);
    view.setUint32(8, 1, true);
    view.setUint32(20, 32, true);
    view.setUint16(32, 65535, true);
    view.setUint16(34, 65535, true);
    const model = ImageDocumentModel.fromRgbaAnimation(
        decodeBamV2Core(bytes, () => undefined),
        "oversized.bam",
    );
    try {
        const displayed = model.toView();
        expect(displayed.frames[0]?.width).toBe(65535);
        expect(displayed.pixels.byteLength).toBe(0);
        expect(displayed.diagnostics).toContain("BAM v2 frame exceeds the pixel limit");
        expect(model.saveArtifacts().bytes).toEqual(bytes);
    } finally {
        model.dispose();
    }
});
