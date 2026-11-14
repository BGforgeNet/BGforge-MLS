import fs from "node:fs";
import path from "node:path";
import { expect, test, vi } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { decodePvrz, encodePvrz } from "../src/pvrz/container.ts";
import { readBamV2Structure } from "../src/bam/v2-structure.ts";
import { decodeBamV2, pvrzResourceName } from "../src/bam/v2-parse.ts";
import {
    decodeBamV2Core,
    decodeBamV2FramesCore,
    decodePvrzCore,
    encodePvrzCore,
    readBamV2StructureCore,
    readPvrzCore,
    serializeBamV2Core,
} from "../src/ie-v2-core.ts";
import { corpusFiles, IE_CORPUS } from "./fixtures.ts";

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

test("compares independent PVRZ codec pixels and edited block policy", () => {
    const rgba = Uint8Array.from({ length: 7 * 5 * 4 }, (_, i) => (i * 43) % 256);
    const reference = encodePvrz({ width: 7, height: 5, rgba });
    const actual = encodePvrzCore({ width: 7, height: 5, rgba });
    expect(decodePvrzCore(reference)).toEqual(decodePvrz(reference));
    expect(decodePvrzCore(actual)).toEqual(decodePvrz(reference));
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
        const old = decodePvrz(bytes);
        const current = decodePvrzCore(bytes);
        expect([current.width, current.height, current.format]).toEqual([old.width, old.height, old.format]);
        expect(Buffer.from(current.rgba).equals(Buffer.from(old.rgba))).toBe(true);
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
        const structure = readBamV2Structure(bytes);
        const current = readBamV2StructureCore(bytes);
        expect(current.diagnostics).toEqual([]);
        expect({ ...current, diagnostics: undefined }).toEqual({ ...structure, diagnostics: undefined });
        const old = decodeBamV2(structure, resolve, bytes);
        const wanted = decodeBamV2FramesCore(bytes, [0], resolve);
        expect(wanted.frames.size).toBe(1);
        expect(Buffer.from(wanted.frames.get(0)!.pixels).equals(Buffer.from(old.frames[0]!.pixels))).toBe(true);
        const a = decodeBamV2Core(bytes, resolve);
        expect(a.diagnostics).toEqual([]);
        expect(serializeBamV2Core(a).bam).toEqual(bytes);
        expect(serializeBamV2Core(a).pages).toEqual([]);
        const saved = serializeBamV2Core(a, { emitUnchangedPages: true });
        expect(saved.pages.map((p) => p.page).sort((left, right) => left - right)).toEqual(current.requiredPages);
    });
}
