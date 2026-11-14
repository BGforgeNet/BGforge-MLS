import fs from "node:fs";
import path from "node:path";
import { expect, test } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { parseBamCore, readBamCore, serializeBamCore, readBmpCore, ieBytes } from "../src/ie-core.ts";
const root = path.resolve(import.meta.dirname, "../../crates/image-ie/tests/fixtures");
const bytes = (file: string): Uint8Array =>
    new Uint8Array(Buffer.from(fs.readFileSync(path.join(root, file), "utf8").replaceAll(/\s/g, ""), "hex"));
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

test("owns compact BAM tables and defers frame object projection", () => {
    const reader = readBamCore(bytes("raw-rle.bam.hex"));
    try {
        const table = reader.metadata.frameTable;
        expect(table).toBeInstanceOf(DataView);
        expect(table?.byteLength).toBe(56);
        expect(reader.tables.frameEntryOffset).toBe(24);
        expect(typeof Object.getOwnPropertyDescriptor(reader.metadata, "frames")?.get).toBe("function");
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
    expect(() => serializeBamCore(a)).toThrow("Frame reference outside frame pool");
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
