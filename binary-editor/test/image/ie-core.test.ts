import fs from "node:fs";
import path from "node:path";
import { expect, test, vi } from "vitest";
import { defaultCore, type ImageMetadata } from "@bgforge/binary/core";
import {
    parseBamCore,
    readBamCore,
    serializeBamCore,
    readBmpCore,
    readBmpPaletteCore,
    ieBytes,
    retainBamSource,
} from "../../src/image/ie-core.ts";
const root = path.resolve(import.meta.dirname, "../../../crates/image-ie/tests/fixtures");
const bytes = (file: string): Uint8Array =>
    new Uint8Array(Buffer.from(fs.readFileSync(path.join(root, file), "utf8").replaceAll(/\s/g, ""), "hex"));
test("reads selected BAM pixels under a synchronous lease and retains only the result", () => {
    const reader = readBamCore(bytes("raw-rle.bam.hex"));
    try {
        const pixels = reader.withDecoded([1], (frames) => {
            expect(() => defaultCore().info()).toThrow(/lease|read/i);
            expect(reader.tables.palette).toHaveLength(256);
            return new Uint8Array(frames.get(1)!.pixels);
        });
        defaultCore().imageDefaultPalette();
        expect(pixels).toEqual(new Uint8Array([7, 7, 1, 7]));
    } finally {
        reader.dispose();
    }
});

test("replacement RLE bytes override deferred spans and retained containers preserve unedited bytes", () => {
    const source = bytes("raw-rle.bam.hex");
    const animation = parseBamCore(source);
    animation.frames[1]!.rawEncoding = new Uint8Array([7, 1, 1, 7, 255]);
    expect(animation.frames[1]!.rawEncoding).toEqual(new Uint8Array([7, 1, 1, 7, 255]));
    retainBamSource(animation, source);
    expect(serializeBamCore(animation)).toEqual(source);
    const reader = readBamCore(source);
    try {
        expect(reader.tables.frameAreas).toEqual([3, 4]);
        expect(reader.tables.frameAreas).toEqual([3, 4]);
    } finally {
        reader.dispose();
    }
});
test("defers encoded BAM spans until access and owns them after source changes", () => {
    const source = bytes("raw-rle.bam.hex");
    const spy = vi.spyOn(defaultCore(), "imageData");
    try {
        const animation = parseBamCore(source);
        expect(spy).toHaveBeenCalledTimes(0);
        source.fill(0);
        expect(animation.frames[1]!.rawEncoding).toEqual(new Uint8Array([7, 1, 1, 7, 255]));
        defaultCore().imageDefaultPalette();
        expect(animation.frames[0]!.rawEncoding).toEqual(new Uint8Array([1, 7, 1]));
        expect(spy).toHaveBeenCalledTimes(1);
    } finally {
        spy.mockRestore();
    }
});
test("owns selected BAM packets and encoded spans through later calls", () => {
    const source = bytes("raw-rle.bam.hex");
    const reader = readBamCore(source);
    try {
        const selected = reader.decode([1, 1, 99]);
        expect([...selected.keys()]).toEqual([1]);
        const frame = selected.get(1)!;
        expect(frame.pixels).toEqual(new Uint8Array([7, 7, 1, 7]));
        expect(frame.rawEncoding).toEqual(new Uint8Array([7, 1, 1, 7, 255]));
        defaultCore().imageDefaultPalette();
        expect(frame.pixels).toEqual(new Uint8Array([7, 7, 1, 7]));
    } finally {
        reader.dispose();
    }
});
test("preserves source bytes and writes edited BAMC", () => {
    const source = bytes("raw-rle.bam.hex");
    const a = parseBamCore(source);
    expect(serializeBamCore(a)).toEqual(source);
    a.frames[0]!.pixels[0] = 9;
    const reopened = parseBamCore(serializeBamCore(a, true));
    expect(reopened.meta.sourceFormat).toBe("bamc");
    expect(reopened.frames[0]!.pixels[0]).toBe(9);
    expect(reopened.frames[1]!.rleEncoded).toBe(true);
});
test("keeps editable raw frames independent when their source spans overlap", () => {
    const source = bytes("raw-rle.bam.hex");
    const view = new DataView(source.buffer);
    view.setUint32(44, view.getUint32(32, true), true);
    const animation = parseBamCore(source);
    animation.frames[0]!.pixels[0] = 9;
    expect(animation.frames[1]!.pixels[0]).toBe(1);
    expect(parseBamCore(serializeBamCore(animation)).frames[1]!.pixels[0]).toBe(1);
});
test("decodes BMP and owns one BAMC inflate across requests", () => {
    expect(readBmpCore(bytes("rgb24.bmp.hex"))).toEqual({
        width: 2,
        height: 1,
        rgba: new Uint8Array([1, 2, 3, 255, 4, 5, 6, 255]),
    });
    const wrapped = ieBytes(bytes("raw-rle.bam.hex"), "bamc-wrapper");
    const reader = readBamCore(wrapped);
    try {
        expect(reader.decode([0]).get(0)?.pixels).toEqual(new Uint8Array([1, 7, 1]));
        expect(reader.decode([1]).get(1)?.pixels).toEqual(new Uint8Array([7, 7, 1, 7]));
    } finally {
        reader.dispose();
    }
});
test("reads BMP palettes independently of pixel support", () => {
    const source = bytes("indexed4.bmp.hex");
    source.fill(0, 18, 26);
    const palette = readBmpPaletteCore(source)!;
    expect(palette.length).toBe(16);
    expect(palette[1]).toEqual({ r: 4, g: 5, b: 6, a: 255 });
    expect(readBmpPaletteCore(bytes("rgb24.bmp.hex"))).toBeUndefined();
    expect(readBmpPaletteCore(new Uint8Array())).toBeUndefined();
});
test("compacts failed RLE spans before a readable raw frame in the same packet", () => {
    const source = bytes("raw-rle.bam.hex");
    new DataView(source.buffer).setUint32(44, source.length - 1, true);
    const opened = defaultCore().imageOpen(source, "bam");
    if (!opened.ok) throw new Error("Recognizable BAM refused");
    try {
        const packet = defaultCore().imageFrames(opened.value.handle, [1, 0]);
        const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
        expect(view.getUint32(60, true)).toBe(0);
        expect(view.getUint32(68, true)).toBe(0);
        expect(view.getUint32(100, true)).toBe(1);
        const at = view.getUint32(104, true);
        expect(packet.subarray(at)).toEqual(new Uint8Array([1, 7, 1]));
        expect(
            defaultCore()
                .imageCall<ImageMetadata>(opened.value.handle, { op: "metadata" })
                .diagnostics.map((d) => d.code),
        ).toEqual(["frame-decode"]);
    } finally {
        defaultCore().imageFree(opened.value.handle);
    }
});

test("owns compact BAM tables and defers frame object projection", () => {
    const reader = readBamCore(bytes("raw-rle.bam.hex"));
    try {
        const table = reader.metadata.frameTable;
        expect(table).toBeInstanceOf(DataView);
        expect(table?.byteLength).toBe(56);
        expect(reader.tables.frameEntryOffset).toBe(24);
        expect(typeof Object.getOwnPropertyDescriptor(Object.getPrototypeOf(reader.metadata), "frames")?.get).toBe(
            "function",
        );
        defaultCore().imageDefaultPalette();
        expect(table?.getInt32(8, true)).toBe(-2);
        expect(table?.getUint32(28 + 24, true)).toBe(1);
    } finally {
        reader.dispose();
    }
});

test("preserves unchanged recognizable sources with invalid cycle references", () => {
    const source = new Uint8Array(bytes("raw-rle.bam.hex"));
    source.set([255, 255], 60);
    const a = parseBamCore(source);
    expect(serializeBamCore(a)).toEqual(source);
    a.frames[0]!.offsetX++;
    const edited = parseBamCore(serializeBamCore(a));
    expect(edited.sequences).toEqual(a.sequences);
    expect(edited.frames[0]!.offsetX).toBe(a.frames[0]!.offsetX);
});

test("returns unreadable records for declared dimensions beyond the pixel cap", () => {
    const source = new Uint8Array(bytes("raw-rle.bam.hex"));
    source.fill(255, 24, 28);
    const opened = defaultCore().imageOpen(source, "bam");
    if (!opened.ok) throw new Error("Recognizable BAM refused");
    try {
        const packet = defaultCore().imageFrames(opened.value.handle, [0]);
        const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
        expect(view.getUint32(32 + 28, true)).toBe(0);
        expect(view.getUint32(32 + 36, true)).toBe(0);
    } finally {
        defaultCore().imageFree(opened.value.handle);
    }
});
