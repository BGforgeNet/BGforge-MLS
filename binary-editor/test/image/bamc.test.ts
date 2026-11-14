import { describe, expect, it } from "vitest";
import fs from "fs";
import { isBamc, decodeBamc, encodeBamc, parseBamV1, serializeBamV1, emptyPalette } from "@bgforge/binary-editor/image";
import { corpusFiles, IE_CORPUS } from "./fixtures.ts";

const all = corpusFiles(IE_CORPUS, ".bam");
const bamcs = all.filter((f) => fs.readFileSync(f).subarray(0, 4).toString("latin1") === "BAMC");
function validBam(): Uint8Array {
    return serializeBamV1({ palette: emptyPalette(), frames: [], sequences: [], meta: { sourceFormat: "bam" } });
}

describe("BAMC", () => {
    it("round-trips inner BAM data through encode/decode", () => {
        const inner = validBam();
        expect(Buffer.from(decodeBamc(encodeBamc(inner))).equals(Buffer.from(inner))).toBe(true);
    });
});

describe("decodeBamc hostile input", () => {
    it("isBamc is false for short or non-BAMC input", () => {
        expect(isBamc(new Uint8Array(0))).toBe(false);
        expect(isBamc(new TextEncoder().encode("BA"))).toBe(false);
        expect(isBamc(new TextEncoder().encode("BAMX"))).toBe(false);
    });

    it("rejects a truncated header", () => {
        expect(() => decodeBamc(new TextEncoder().encode("BAMCV1  "))).toThrow(/header is truncated/);
    });

    it("rejects an unsupported BAMC version", () => {
        const bytes = encodeBamc(validBam());
        bytes.set(new TextEncoder().encode("V2  "), 0x04);
        expect(() => decodeBamc(bytes)).toThrow(/identify/);
    });

    it("rejects an implausibly large declared uncompressed size before inflating", () => {
        const bytes = encodeBamc(validBam());
        new DataView(bytes.buffer).setUint32(0x08, 0xffffffff, true);
        expect(() => decodeBamc(bytes)).toThrow(/exceeds/);
    });

    it("surfaces a corrupt zlib stream as a clear decompression error", () => {
        const bytes = encodeBamc(validBam());
        bytes.fill(0xff, 12);
        expect(() => decodeBamc(bytes)).toThrow(/inflate failed/);
    });

    it("uses the allocation cap rather than a damaged declared size", () => {
        const bytes = encodeBamc(validBam());
        new DataView(bytes.buffer).setUint32(0x08, 10, true); // claims 10 bytes, stream holds 1000
        expect(decodeBamc(bytes)).toEqual(validBam());
    });
});

describe.skipIf(bamcs.length === 0)("BAMC corpus", () => {
    it("detects and decodes real BAMC files to parseable BAM v1", () => {
        const first = bamcs[0];
        if (!first) throw new Error("expected at least one corpus fixture");
        const bytes = new Uint8Array(fs.readFileSync(first));
        expect(isBamc(bytes)).toBe(true);
        const inner = decodeBamc(bytes);
        expect(String.fromCodePoint(inner[0] ?? 0, inner[1] ?? 0, inner[2] ?? 0, inner[3] ?? 0)).toBe("BAM ");
        const anim = parseBamV1(inner);
        expect(anim.frames.length).toBeGreaterThan(0);
    });
});
