import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { inflateSync } from "node:zlib";
import { expect, test, vi } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { pvrzResourceName } from "../../src/image/bam/v2-parse.ts";
import {
    decodeBamV2Core,
    decodeBamV2FramesCore,
    decodePvrzCore,
    encodePvrzCore,
    readBamV2StructureCore,
    readPvrzCore,
    serializeBamV2Core,
    retainBamV2Frames,
} from "../../src/image/ie-v2-core.ts";
import { exportPngDirectory, importPngDirectory } from "../../src/image/io/png-directory.ts";
import type { RgbaAnimation } from "../../src/image/model/animation.ts";
import { corpusFiles, IE_CORPUS } from "./fixtures.ts";
import { packArtifacts } from "../../src/image/core-artifacts.ts";

test("rejects generated pages that overlap retained original pages", () => {
    const page = encodePvrzCore({ width: 4, height: 4, rgba: new Uint8Array(64).fill(255) });
    const original = decodeBamV2Core(pageFixture(), () => page);
    // The added frame requires encoding while the imported frame keeps page 7.
    original.frames.push({ width: 1, height: 1, offsetX: 0, offsetY: 0, pixels: new Uint8Array(4) });
    expect(() => serializeBamV2Core(original, { basePage: 7 })).toThrow(
        "BAM v2 page allocation overlaps retained pages",
    );
    // The host also rejects overlap if a core response bypasses the native refusal.
    const mocked = vi.spyOn(defaultCore(), "imageEncode").mockReturnValue(
        packArtifacts(
            new Map([
                ["image.bam", new Uint8Array()],
                ["MOS0007.PVRZ", new Uint8Array([2])],
            ]),
        ),
    );
    try {
        expect(() => serializeBamV2Core(original, { basePage: 7 })).toThrow(
            "BAM v2 page allocation overlaps original pages",
        );
    } finally {
        mocked.mockRestore();
    }
});

function pageFixture(extraBlock = false): Uint8Array {
    const b = new Uint8Array(extraBlock ? 100 : 72);
    b.set(new TextEncoder().encode("BAM V2  "));
    const view = new DataView(b.buffer);
    for (const [at, value] of [
        [8, 1],
        [16, extraBlock ? 2 : 1],
        [20, 32],
        [28, 44],
        [44, 7],
        [56, 4],
        [60, 4],
    ])
        view.setUint32(at!, value!, true);
    view.setUint16(32, 4, true);
    view.setUint16(34, 4, true);
    view.setUint16(42, 1, true);
    if (extraBlock) view.setUint32(72, 8, true);
    return b;
}

test("page lookup failures report the cause while retaining unreadable frame geometry", () => {
    const source = pageFixture();
    for (const failure of [new Error("archive damaged"), "page unavailable"]) {
        const decoded = decodeBamV2FramesCore(source, [0], () => {
            throw failure;
        });
        expect(decoded.diagnostics).toContainEqual({
            code: "page-data",
            frame: null,
            message: expect.stringContaining(String(failure instanceof Error ? failure.message : failure)),
        });
        expect(decoded.frames.get(0)).toMatchObject({ width: 4, height: 4 });
    }
});

test("imported frames with different geometry or pixels lose atlas provenance", () => {
    const input: RgbaAnimation = {
        colorModel: "rgba",
        meta: { sourceFormat: "bamv2" },
        frames: [{ width: 4, height: 4, offsetX: 0, offsetY: 0, pixels: new Uint8Array(64).fill(255) }],
        sequences: [{ frameRefs: [0], facing: "none" }],
    };
    expect(retainBamV2Frames(input, input)).toBe(input);
    const output = serializeBamV2Core(input, { basePage: 7 });
    const pages = new Map(output.pages.map((page) => [page.page, page.bytes]));
    const original = decodeBamV2Core(output.bam, (page) => pages.get(page));
    for (const frame of [
        { width: 2, height: 4, offsetX: 0, offsetY: 0, pixels: new Uint8Array(32).fill(255) },
        { width: 4, height: 2, offsetX: 0, offsetY: 0, pixels: new Uint8Array(32).fill(255) },
        { width: 4, height: 4, offsetX: 0, offsetY: 0, pixels: new Uint8Array(64) },
    ]) {
        const imported: RgbaAnimation = { ...input, frames: [frame] };
        const retained = retainBamV2Frames(original, imported);
        expect(retained.frames[0]!.sourceBlocks).toBeUndefined();
        expect(retained.sourceBytes).toBeUndefined();
        expect(retained.frames[0]!.pixels).toEqual(frame.pixels);
    }
    const withoutBlocks: RgbaAnimation = {
        ...original,
        frames: original.frames.map((frame) => ({ ...frame, sourceBlocks: undefined })),
    };
    expect(retainBamV2Frames(withoutBlocks, input).frames[0]!.sourceBlocks).toBeUndefined();
});
test("retains original cycle block positions when equal-pixel frames change pool order", () => {
    const frame = { width: 4, height: 4, offsetX: 0, offsetY: 0, pixels: new Uint8Array(64).fill(75) };
    const input: RgbaAnimation = {
        colorModel: "rgba",
        frames: [frame, { ...frame, pixels: new Uint8Array(frame.pixels) }],
        sequences: [
            { frameRefs: [1], facing: "none" },
            { frameRefs: [0], facing: "none" },
        ],
        meta: { sourceFormat: "bamv2", fps: 15 },
    };
    const output = serializeBamV2Core(input, { basePage: 7 });
    const pages = new Map(output.pages.map((page) => [page.page, page.bytes]));
    const original = decodeBamV2Core(output.bam, (page) => pages.get(page));
    // The reordered lookup exports a frame table, so every frame keeps its own blocks.
    const imported = importPngDirectory(exportPngDirectory(original));
    if (imported.colorModel !== "rgba") throw new Error("Expected RGBA import");
    const retained = retainBamV2Frames(original, imported);
    expect(retained.frames[0]!.sourceBlocks).toEqual(original.frames[0]!.sourceBlocks);
    expect(retained.frames[1]!.sourceBlocks).toEqual(original.frames[1]!.sourceBlocks);
    // A v1 directory, as older exports wrote it, holds one frame per cycle position in traversal
    // order; the original cycle positions still select each frame's blocks.
    const legacyFiles = exportPngDirectory({
        ...original,
        frames: [original.frames[1]!, original.frames[0]!],
        sequences: [
            { frameRefs: [0], facing: "none" },
            { frameRefs: [1], facing: "none" },
        ],
    });
    expect(new TextDecoder().decode(legacyFiles.get("manifest.json"))).toContain('"manifestVersion": 1');
    const legacy = importPngDirectory(legacyFiles);
    if (legacy.colorModel !== "rgba") throw new Error("Expected RGBA import");
    const retainedLegacy = retainBamV2Frames(original, legacy);
    expect(retainedLegacy.frames[0]!.sourceBlocks).toEqual(original.frames[1]!.sourceBlocks);
    expect(retainedLegacy.frames[1]!.sourceBlocks).toEqual(original.frames[0]!.sourceBlocks);
});
test("retains unreadable projection diagnostics and owned source bytes", () => {
    const core = defaultCore();
    const encode = core.imageEncode.bind(core);
    const mocked = vi.spyOn(core, "imageEncode").mockImplementation((bytes, options) => {
        if (options.format === "bamv2-frames") throw new Error("Image exceeds the allocation or wire limit");
        return encode(bytes, options);
    });
    try {
        const bytes = pageFixture();
        const original = new Uint8Array(bytes);
        const animation = decodeBamV2Core(bytes, () => undefined);
        bytes[0] = 0;
        expect(animation.diagnostics.some((d) => d.code === "frame-data")).toBe(true);
        expect(animation.frames[0]?.pixels.length).toBe(0);
        expect(serializeBamV2Core(animation).bam).toEqual(original);
    } finally {
        mocked.mockRestore();
    }
});
test("carries page diagnostics, retains unused page bytes and selects only needed pages", () => {
    const page = encodePvrzCore({
        width: 4,
        height: 4,
        rgba: Uint8Array.from({ length: 64 }, (_, i) => (i % 4 === 3 ? 255 : 32)),
    });
    new DataView(page.buffer).setUint32(0, 0, true);
    const original = new Uint8Array(page);
    const bytes = pageFixture(true);
    const selected = decodeBamV2FramesCore(bytes, [0], () => page);
    expect([...selected.sourcePages.keys()]).toEqual([7]);
    const animation = decodeBamV2Core(bytes, () => page);
    expect([...animation.sourcePages!.keys()]).toEqual([7, 8]);
    expect(animation.diagnostics.some((d) => d.code === "pvrz-length")).toBe(true);
    page[4] = 0;
    expect(serializeBamV2Core(animation, { emitUnchangedPages: true }).pages.map((p) => p.bytes)).toEqual([
        original,
        original,
    ]);
});
test("refuses to serialize unreadable source pixels after an edit", () => {
    const bytes = pageFixture();
    const animation = decodeBamV2Core(bytes, () => undefined);
    expect(animation.diagnostics.some((d) => d.code === "missing-page")).toBe(true);
    expect(serializeBamV2Core(animation).bam).toEqual(bytes);
    const edited = {
        ...animation,
        sourceBytes: undefined,
        frames: animation.frames.map((f) => ({ ...f, sourceBlocks: undefined })),
    };
    expect(() => serializeBamV2Core(edited, { basePage: 700 })).toThrow(/payload|unreadable/);
});

test("matches fixed PVRZ pixels and edited block vectors", () => {
    const rgba = Uint8Array.from({ length: 7 * 5 * 4 }, (_, i) => (i * 43) % 256);
    const reference = Buffer.from(
        "74000000789c0b080b6266606060e0664005ac0c0c0cec0c0c0c8c681804beeaf64a993e38d8dc7cde8bb150e678e14fc3c0d56a360513969cefe68c61ff18f3379051d88051d8e0e9f57e2d19191999b58c8c9213182527b0de886ae5e5e5e50500eaca1887",
        "hex",
    );
    const actual = encodePvrzCore({ width: 7, height: 5, rgba });
    const hash = (bytes: Uint8Array): string => createHash("sha256").update(bytes).digest("hex");
    expect(hash(decodePvrzCore(reference).rgba)).toBe(
        "c701169df35dd82300c819e87c158a91d197769632632bc9c42bba2c1808670e",
    );
    expect(hash(inflateSync(actual.subarray(4)).subarray(52))).toBe(
        "e815f86ebb2f0f315a9e2b807b2f86df39d72f1877c8e31851d102192bf8272f",
    );
    expect(decodePvrzCore(actual)).toEqual(decodePvrzCore(reference));
});
test("opens damaged recognizable documents with diagnostics", () => {
    const p = readPvrzCore(new Uint8Array([0, 0, 0, 0]));
    expect(p.readable).toBe(false);
    expect(p.diagnostics.length).toBeGreaterThan(0);
    const bytes = new TextEncoder().encode("BAM V2  ");
    const a = decodeBamV2Core(bytes, () => undefined);
    expect(a.diagnostics.map((d) => d.code)).toContain("truncated-header");
    expect(serializeBamV2Core(a).bam).toEqual(bytes);
});
for (const file of corpusFiles(IE_CORPUS, ".pvrz")) {
    test(`PVRZ core pixels: ${path.relative(IE_CORPUS, file)}`, () => {
        const bytes = new Uint8Array(fs.readFileSync(file));
        const header = inflateSync(bytes.subarray(4));
        const current = decodePvrzCore(bytes);
        expect([current.width, current.height, current.format]).toEqual([
            header.readUInt32LE(28),
            header.readUInt32LE(24),
            header.readUInt32LE(8) === 7 ? "bc1" : "bc3",
        ]);
        expect(current.rgba.length).toBe(current.width * current.height * 4);
    });
}
for (const file of corpusFiles(IE_CORPUS, ".bam").filter(
    (f) => fs.readFileSync(f).subarray(0, 8).toString("ascii") === "BAM V2  ",
)) {
    test(`BAM v2 selected-frame and unchanged save: ${path.relative(IE_CORPUS, file)}`, () => {
        const bytes = new Uint8Array(fs.readFileSync(file));
        const dir = path.dirname(file);
        const entries = new Map(fs.readdirSync(dir).map((n) => [n.toLowerCase(), path.join(dir, n)]));
        const resolve = (page: number): Uint8Array | undefined => {
            const name = entries.get(pvrzResourceName(page).toLowerCase());
            return name ? new Uint8Array(fs.readFileSync(name)) : undefined;
        };
        const current = readBamV2StructureCore(bytes);
        expect(current.diagnostics).toEqual([]);
        const wanted = decodeBamV2FramesCore(bytes, [0], resolve);
        expect(wanted.frames.size).toBe(1);
        const a = decodeBamV2Core(bytes, resolve);
        expect(wanted.frames.get(0)!.pixels).toEqual(a.frames[0]!.pixels);
        expect(a.diagnostics).toEqual([]);
        expect(serializeBamV2Core(a).bam).toEqual(bytes);
        expect(serializeBamV2Core(a).pages).toEqual([]);
        const saved = serializeBamV2Core(a, { emitUnchangedPages: true });
        expect(saved.pages.map((p) => p.page).sort((left, right) => left - right)).toEqual(current.requiredPages);
    });
}
