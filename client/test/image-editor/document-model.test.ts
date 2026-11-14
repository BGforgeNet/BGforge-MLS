import { describe, expect, test } from "vitest";
import {
    DEFAULT_FALLOUT_PALETTE,
    encodeBamc,
    loadImage,
    parsePal,
    serializeBamV1,
    serializeFrm,
    serializePal,
} from "@bgforge/binary-editor/image";
import { ImageDocumentModel } from "../../src/image-editor/document-model";
import { makeMiniBam, makeMiniFrm, asIndexedView } from "./fixtures";

test("BAM views, saves and undo retain source frames until a pixel edit", () => {
    const model = ImageDocumentModel.fromBytes(serializeBamV1(makeMiniBam()), "image.bam");
    try {
        const original = model.getBytes();
        model.toView();
        expect(Object.hasOwn(model.animation.frames[0]!, "pixels")).toBe(false);
        model.applyMetaPatch({ transparentIndex: 12 });
        expect(Object.hasOwn(model.animation.frames[0]!, "pixels")).toBe(false);
        model.getBytes();
        model.undo();
        expect(model.getBytes()).toEqual(original);
        model.redo();
        expect(model.animation.meta.transparentIndex).toBe(12);
        model.undo();
        model.applyMetaPatch({ transparentIndex: 13 });
        model.redo();
        expect(model.animation.meta.transparentIndex).toBe(13);
        const restored = ImageDocumentModel.fromBackup(model.backup(), "image.bam");
        try {
            expect(restored.animation.meta.transparentIndex).toBe(13);
            expect(restored.animation.frames[0]!.pixels).toEqual(makeMiniBam().frames[0]!.pixels);
        } finally {
            restored.dispose();
        }
    } finally {
        model.dispose();
    }
});

test("imported lazy BAM frames survive their source document and undo branches", () => {
    const original = serializeBamV1(makeMiniBam());
    const model = ImageDocumentModel.fromBytes(original, "image.bam");
    const imported = ImageDocumentModel.fromBytes(original, "other.bam");
    try {
        model.replaceSequences(imported.animation, "append");
        imported.dispose();
        expect(model.toView().frames).toHaveLength(2);
        expect(Object.hasOwn(model.animation.frames[1]!, "pixels")).toBe(false);
        model.undo();
        model.redo();
        const restored = ImageDocumentModel.fromBytes(model.getBytes(), "saved.bam");
        try {
            expect(restored.animation.frames).toHaveLength(2);
            expect(restored.animation.frames[1]!.pixels).toEqual(makeMiniBam().frames[0]!.pixels);
        } finally {
            restored.dispose();
        }
    } finally {
        imported.dispose();
        model.dispose();
    }
});

test("toView trims frames and carries the active palette", () => {
    const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
    const view = asIndexedView(model.toView());
    expect(view.palette).toHaveLength(256);
    expect(view.frames[0]).not.toHaveProperty("rawEncoding");
    expect(view.frames[0]).not.toHaveProperty("rleEncoded");
});

test("resolvedAnimation swaps the FRM all-black placeholder palette for the active one (export fix)", () => {
    // FRM parses to an all-black placeholder palette; exporting THAT gives black-silhouette PNGs. The
    // export path must use resolvedAnimation, whose palette is the real active one (default Fallout here).
    const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
    const indexed = model.indexedAnimation();
    if (indexed === undefined) throw new Error("expected an indexed animation");
    const rawIsAllBlack = indexed.palette.every((c) => c.r === 0 && c.g === 0 && c.b === 0);
    expect(rawIsAllBlack).toBe(true);
    expect(model.resolvedAnimation()?.palette).toEqual(DEFAULT_FALLOUT_PALETTE);
    expect(model.resolvedAnimation()?.palette.some((c) => c.r !== 0 || c.g !== 0 || c.b !== 0)).toBe(true);
});

test("editing the transparent index keeps RLE-parsed frames decodable (cached encodings dropped)", () => {
    // A frame as parseBamV1 produces it: rawEncoding RLE-encoded against transparent index 0
    // ([1, 0, 2] = literal 1, then a 0-run of 3). Prove the fixture matches the real on-disk
    // encoding first: serialize (which writes rawEncoding verbatim) and re-parse.
    const rle = {
        palette: DEFAULT_FALLOUT_PALETTE.map((c) => ({ ...c })),
        frames: [
            {
                width: 2,
                height: 2,
                pixels: Uint8Array.from([1, 0, 0, 0]),
                offsetX: 0,
                offsetY: 0,
                rawEncoding: Uint8Array.from([1, 0, 2]),
                rleEncoded: true,
            },
        ],
        sequences: [{ frameRefs: [0], facing: "none" as const }],
        meta: { sourceFormat: "bam" as const, transparentIndex: 0 },
    };
    expect([...loadImage(serializeBamV1(rle), "x.bam").frames[0]!.pixels]).toEqual([1, 0, 0, 0]);

    const model = ImageDocumentModel.fromBytes(serializeBamV1(rle), "x.bam");
    model.applyMetaPatch({ transparentIndex: 1 });
    // The header now says transparent=1; the cached RLE stream (encoded under 0) must not be
    // written verbatim beneath it or the file is unreadable.
    const saved = loadImage(model.getBytes(), "x.bam");
    expect(saved.meta.transparentIndex).toBe(1);
    expect([...saved.frames[0]!.pixels]).toEqual([1, 0, 0, 0]);
});

test("a BAM's frame rate retunes playback but is not a document change", () => {
    // The FPS control is offered for every format, but only an FRM header stores a rate: a BAM's is
    // the engine's fixed 15, resolved at parse. The edit must reach the view so playback follows it
    // while reporting false, so the host does not mark the file dirty for something the save drops.
    const model = ImageDocumentModel.fromBytes(serializeBamV1(makeMiniBam()), "x.bam");

    const persisted = model.applyMetaPatch({ fps: 24 });

    expect(persisted).toBe(false);
    expect(model.animation.meta.fps).toBe(24);
    // The proof it is not persisted: a save-and-reload lands back on the parser's resolved rate.
    expect(loadImage(model.getBytes(), "x.bam").meta.fps).toBe(15);
});

test("a BAM's transparent index IS a document change - its header stores one", () => {
    const model = ImageDocumentModel.fromBytes(serializeBamV1(makeMiniBam()), "x.bam");

    expect(model.applyMetaPatch({ transparentIndex: 3 })).toBe(true);
});

test("applyMetaPatch fires onChange, round-trips through getBytes, and undo restores", () => {
    const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
    let changes = 0;
    model.onChange = () => {
        changes++;
    };
    model.applyMetaPatch({ fps: 20 });
    expect(changes).toBe(1);
    expect(loadImage(model.getBytes(), "hero.frm").meta.fps).toBe(20);
    model.undo();
    expect(loadImage(model.getBytes(), "hero.frm").meta.fps).toBe(makeMiniFrm().meta.fps);
});

describe("undo/redo", () => {
    test("undo restores the previous state and redo reapplies the mutation", () => {
        const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
        model.applyMetaPatch({ fps: 15 });
        model.undo();
        expect(model.animation.meta.fps).toBe(makeMiniFrm().meta.fps);
        model.redo();
        expect(model.animation.meta.fps).toBe(15);
    });

    test("a new mutation after undo clears the redo stack", () => {
        const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
        model.applyMetaPatch({ fps: 15 });
        model.undo();
        model.applyMetaPatch({ fps: 25 });
        // The 15-fps snapshot is unreachable now: redo must not resurrect it past the newer edit.
        model.redo();
        expect(model.animation.meta.fps).toBe(25);
    });

    test("undo/redo on an empty stack is a no-op", () => {
        const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
        let changes = 0;
        model.onChange = () => {
            changes++;
        };
        model.undo();
        model.redo();
        expect(changes).toBe(0);
        expect(model.animation.meta.fps).toBe(10);
    });
});

describe("setExternalPalette", () => {
    test("with no sidecar keeps the default palette", () => {
        const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
        model.setExternalPalette(true);
        const view = asIndexedView(model.toView());
        expect(view.palette).toEqual(DEFAULT_FALLOUT_PALETTE);
        expect(view.externalPaletteActive).toBe(false);
    });

    test("with a sidecar swaps in the sidecar palette when enabled", () => {
        const sidecar = Array.from({ length: 256 }, () => ({ r: 1, g: 2, b: 3, a: 255 }));
        const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm", serializePal(sidecar));
        const view = asIndexedView(model.toView());
        expect(view.hasSidecarPal).toBe(true);
        expect(view.externalPaletteActive).toBe(true);
        expect(view.palette[0]).toEqual(parsePal(serializePal(sidecar))[0]);
        model.setExternalPalette(false);
        expect(asIndexedView(model.toView()).palette).toEqual(DEFAULT_FALLOUT_PALETTE);
        expect(asIndexedView(model.toView()).externalPaletteActive).toBe(false);
    });
});

test("getBytes for a BAM fixture round-trips as BAM", () => {
    const model = ImageDocumentModel.fromBytes(serializeBamV1(makeMiniBam()), "hero.bam");
    const reloaded = loadImage(model.getBytes(), "hero.bam");
    expect(reloaded.meta.sourceFormat).toBe("bam");
    expect(reloaded.meta.transparentIndex).toBe(0);
});

test("getBytes for a BAMC fixture round-trips through decode", () => {
    const model = ImageDocumentModel.fromBytes(encodeBamc(serializeBamV1(makeMiniBam())), "hero.bam");
    const reloaded = loadImage(model.getBytes(), "hero.bam");
    expect(reloaded.meta.sourceFormat).toBe("bamc");
});

test("sidecarBytes() is undefined for a default-palette FRM", () => {
    const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
    expect(model.sidecarBytes()).toBeUndefined();
});

test("sidecarBytes() serializes the active palette when it differs from the default", () => {
    const sidecar = Array.from({ length: 256 }, () => ({ r: 1, g: 2, b: 3, a: 255 }));
    const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm", serializePal(sidecar));
    const bytes = model.sidecarBytes();
    expect(bytes).toBeDefined();
    expect(parsePal(bytes ?? new Uint8Array(768))[0]).toEqual(parsePal(serializePal(sidecar))[0]);
});

test("sidecarBytes() is always undefined for BAM", () => {
    const model = ImageDocumentModel.fromBytes(serializeBamV1(makeMiniBam()), "hero.bam");
    expect(model.sidecarBytes()).toBeUndefined();
});

test("replaceSequences replace mode swaps frames and sequences wholesale", () => {
    const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
    const replacement = makeMiniBam();
    model.replaceSequences(replacement, "replace");
    expect(model.animation.frames).toHaveLength(1);
    expect(model.animation.sequences).toEqual(replacement.sequences);
});

test("replaceSequences append mode offsets the incoming frameRefs past the existing pool", () => {
    const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
    const existingFrameCount = model.animation.frames.length;
    const addition = makeMiniBam();
    model.replaceSequences(addition, "append");
    expect(model.animation.frames).toHaveLength(existingFrameCount + 1);
    expect(model.animation.sequences.at(-1)?.frameRefs).toEqual([existingFrameCount]);
});

test("reload replaces the animation, sidecar, and history", () => {
    const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm");
    model.applyMetaPatch({ fps: 15 });
    const sidecar = Array.from({ length: 256 }, () => ({ r: 4, g: 5, b: 6, a: 255 }));
    model.reload(serializeFrm(makeMiniFrm()), serializePal(sidecar));
    // History is gone with the old document state: undo must not resurrect the pre-reload edit.
    model.undo();
    expect(model.animation.meta.fps).toBe(makeMiniFrm().meta.fps);
    expect(asIndexedView(model.toView()).hasSidecarPal).toBe(true);
});

test("FRM undo retains opaque trailing bytes", () => {
    const encoded = serializeFrm(makeMiniFrm());
    const raw = new Uint8Array(encoded.length + 2);
    raw.set(encoded);
    raw.set([99, 0], encoded.length);
    const model = ImageDocumentModel.fromBytes(raw, "hero.frm");
    model.applyMetaPatch({ fps: 17 });
    model.undo();
    expect(model.getBytes()).toEqual(raw);
    model.dispose();
});

test("whole PAL sidecars retain lookup tables", () => {
    const palette = Array.from({ length: 256 }, () => ({ r: 80, g: 40, b: 20, a: 255 }));
    const raw = new Uint8Array(33536);
    raw.set(serializePal(palette));
    raw[800] = 91;
    const model = ImageDocumentModel.fromBytes(serializeFrm(makeMiniFrm()), "hero.frm", raw);
    expect(model.sidecarBytes()).toEqual(raw);
    model.dispose();
});
