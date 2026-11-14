import fs from "node:fs";
import path from "node:path";
import { expect, test } from "vitest";
import { defaultCore, type ImageMetadata } from "@bgforge/binary/core";
import { parseBamV1 } from "../../src/image/bam/parse.ts";
import { serializeBamV1 } from "../../src/image/bam/serialize.ts";
import { packetFrames } from "../../src/image/core.ts";
const file = path.resolve(import.meta.dirname, "../../../crates/image-ie/tests/fixtures/raw-rle.bam.hex");
const vector = new Uint8Array(Buffer.from(fs.readFileSync(file, "utf8").replaceAll(/\s/g, ""), "hex"));
test("combines BAM pair handles and splits compact pools through the byte boundary", () => {
    const core = defaultCore();
    const handles: number[] = [];
    const base = parseBamV1(vector),
        east = parseBamV1(vector);
    base.sequences = Array.from({ length: 8 }, (_, i) => ({ facing: "none", frameRefs: i < 5 ? [0] : [] }));
    east.sequences = Array.from({ length: 8 }, (_, i) => ({ facing: "none", frameRefs: i >= 5 ? [1] : [] }));
    function open(bytes: Uint8Array): ImageMetadata {
        const result = core.imageOpen(bytes, "bam");
        if (!result.ok) throw new Error("Fixture open refused");
        handles.push(result.value.handle);
        return result.value;
    }
    try {
        const b = open(serializeBamV1(base));
        const eastBytes = serializeBamV1(east);
        // Invalid references are readable source data, but the strict writer cannot create one.
        const view = new DataView(eastBytes.buffer);
        const lut = view.getUint32(20, true);
        view.setUint16(lut + 2, 65535, true);
        const e = open(eastBytes);
        const combined = core.imageCall<ImageMetadata>(b.handle, { op: "bam-combine", east: e.handle });
        handles.push(combined.handle);
        expect(combined.sequences[5]).toEqual([3]);
        const parts = core.imageCall<ImageMetadata[]>(combined.handle, { op: "bam-split", stride: 8, baseSlots: 5 });
        handles.push(...parts.map((p) => p.handle));
        expect(parts.map((p) => p.frames.length)).toEqual([1, 1]);
        expect(parts[0]!.sequences[5]).toEqual([]);
        expect(parts[1]!.sequences[5]).toEqual([0]);
        expect(packetFrames(core.imageFrames(parts[1]!.handle, [0]))[0]?.pixels).toEqual(new Uint8Array([7, 7, 1, 7]));
    } finally {
        for (const handle of handles) core.imageFree(handle);
    }
});
