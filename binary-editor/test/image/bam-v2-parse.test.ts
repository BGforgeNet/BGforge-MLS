import { decodeV2Fixture as decodeBamV2 } from "./bam-v2-fixtures.ts";
import { describe, expect, it } from "vitest";
import fs from "fs";
import path from "path";
import { createPvrzPageCache, pvrzResourceName } from "../../src/image/bam/v2-parse.ts";
import { type BamV2Structure, readBamV2Structure } from "../../src/image/bam/v2-structure.ts";
import { MAX_ANIMATION_PIXELS } from "../../src/image/limits.ts";
import { encodePvrz } from "../../src/image/pvrz/container.ts";
import { corpusFiles, IE_CORPUS } from "./fixtures.ts";

const v2Files = corpusFiles(IE_CORPUS, ".bam").filter(
    (f) => fs.readFileSync(f).subarray(0, 8).toString("latin1") === "BAM V2  ",
);

/** A 4x4 page of one flat colour, as the PVRZ bytes a resolver would hand back. */
function solidPage(r: number, g: number, b: number, a = 255, size = 4): Uint8Array {
    const rgba = new Uint8Array(size * size * 4);
    for (let i = 0; i < size * size; i++) rgba.set([r, g, b, a], i * 4);
    return encodePvrz({ width: size, height: size, rgba });
}

/** One frame, one block copying the whole of page 7 into it. */
function oneBlockStructure(overrides: Partial<BamV2Structure["blocks"][number]> = {}): BamV2Structure {
    return {
        frames: [{ width: 4, height: 4, centerX: 2, centerY: 3, blockStart: 0, blockCount: 1 }],
        cycles: [{ frameStart: 0, frameCount: 1 }],
        blocks: [{ page: 7, sourceX: 0, sourceY: 0, width: 4, height: 4, targetX: 0, targetY: 0, ...overrides }],
        requiredPages: [7],
    };
}

function pixelAt(frame: { width: number; pixels: Uint8Array }, x: number, y: number): number[] {
    const o = (y * frame.width + x) * 4;
    return [...frame.pixels.subarray(o, o + 4)];
}

describe("pvrzResourceName", () => {
    it("zero-pads a page number to the four-digit MOS resource the block refers to", () => {
        expect(pvrzResourceName(7)).toBe("MOS0007.PVRZ");
        expect(pvrzResourceName(1010)).toBe("MOS1010.PVRZ");
    });
});

describe("createPvrzPageCache", () => {
    it("hands back the decoded page for the same bytes instead of decoding them again", () => {
        const cache = createPvrzPageCache();
        const page = solidPage(16, 20, 24);
        expect(cache.decode(page)).toBe(cache.decode(page));
    });

    // Keyed on the byte array, not its content or a page number: different bytes are a different page.
    it("decodes different bytes afresh", () => {
        const cache = createPvrzPageCache();
        const first = cache.decode(solidPage(16, 20, 24));
        // Exact in RGB565, like the composition test's channels, so the assertion is not about codec rounding.
        const second = cache.decode(solidPage(8, 12, 16));
        expect(second).not.toBe(first);
        expect([...second.rgba.subarray(0, 4)]).toEqual([8, 12, 16, 255]);
    });

    it("draws the same frames through a cache as without one, across calls sharing a page", () => {
        const page = solidPage(16, 20, 24);
        const cache = createPvrzPageCache();
        const plain = decodeBamV2(oneBlockStructure(), () => page);
        for (let call = 0; call < 2; call++) {
            const cached = decodeBamV2(oneBlockStructure(), () => page, undefined, cache);
            expect([...cached.frames[0]!.pixels]).toEqual([...plain.frames[0]!.pixels]);
        }
    });
});

describe("decodeBamV2", () => {
    it("composes a frame from its data block", () => {
        // Channels chosen to be exact in RGB565 (multiples of 8, and of 4 for green), so the
        // assertion pins the composition rather than the block codec's rounding.
        const animation = decodeBamV2(oneBlockStructure(), () => solidPage(16, 20, 24));

        expect(animation.colorModel).toBe("rgba");
        expect(animation.meta.sourceFormat).toBe("bamv2");
        const frame = animation.frames[0];
        if (frame === undefined) throw new Error("expected one frame");
        expect(frame.pixels).toHaveLength(4 * 4 * 4);
        expect(pixelAt(frame, 0, 0)).toEqual([16, 20, 24, 255]);
        expect(frame.offsetX).toBe(2);
        expect(frame.offsetY).toBe(3);
    });

    it("leaves frame regions no block covers fully transparent", () => {
        // One 2x2 block landing at the origin of a 4x4 frame: the rest must stay transparent
        // rather than inheriting whatever the buffer happened to hold.
        const structure = oneBlockStructure({ width: 2, height: 2 });

        const animation = decodeBamV2(structure, () => solidPage(255, 0, 0));

        const frame = animation.frames[0];
        if (frame === undefined) throw new Error("expected one frame");
        expect(pixelAt(frame, 0, 0)).toEqual([255, 0, 0, 255]);
        expect(pixelAt(frame, 3, 3)).toEqual([0, 0, 0, 0]);
    });

    it("places a block at its target coordinate, not at the frame origin", () => {
        const structure = oneBlockStructure({ width: 2, height: 2, targetX: 2, targetY: 2 });

        const animation = decodeBamV2(structure, () => solidPage(0, 255, 0));

        const frame = animation.frames[0];
        if (frame === undefined) throw new Error("expected one frame");
        expect(pixelAt(frame, 0, 0)).toEqual([0, 0, 0, 0]);
        expect(pixelAt(frame, 2, 2)).toEqual([0, 255, 0, 255]);
    });

    it("turns each cycle into a sequence over its contiguous frame range", () => {
        const structure: BamV2Structure = {
            frames: Array.from({ length: 3 }, () => ({
                width: 4,
                height: 4,
                centerX: 0,
                centerY: 0,
                blockStart: 0,
                blockCount: 1,
            })),
            cycles: [
                { frameStart: 0, frameCount: 2 },
                { frameStart: 2, frameCount: 1 },
            ],
            blocks: [{ page: 7, sourceX: 0, sourceY: 0, width: 4, height: 4, targetX: 0, targetY: 0 }],
            requiredPages: [7],
        };

        const animation = decodeBamV2(structure, () => solidPage(1, 2, 3));

        expect(animation.sequences.map((s) => s.frameRefs)).toEqual([[0, 1], [2]]);
    });

    it("names the page and its resource when the resolver cannot supply one", () => {
        // A silently blank frame would be indistinguishable from a legitimately transparent one.
        const animation = decodeBamV2(oneBlockStructure(), () => undefined);
        expect(animation.diagnostics.some((d) => d.code === "missing-page" && d.message.includes("MOS0007.PVRZ"))).toBe(
            true,
        );
        expect(animation.frames[0]!.pixels.length).toBe(0);
    });

    it("reports a frame whose declared size exceeds the pixel limit", () => {
        // A crafted header claiming a huge frame would otherwise allocate before anything checks it.
        const structure = oneBlockStructure();
        structure.frames = [{ width: 40000, height: 40000, centerX: 0, centerY: 0, blockStart: 0, blockCount: 0 }];

        expect(decodeBamV2(structure, () => solidPage(0, 0, 0)).diagnostics.map((d) => d.code)).toContain(
            "frame-limit",
        );
    });

    it("reports an animation whose frames exceed the aggregate limit", () => {
        // The per-frame bound alone leaves the aggregate open, and a v2 frame is zero-filled rather
        // than backed by file bytes: a 320-byte header declaring 24 maximal frames allocated 1.5 GiB
        // before this bound existed, and frame count is limited only by file size / 12.
        const structure = oneBlockStructure();
        structure.frames = Array.from({ length: 24 }, () => ({
            width: 4096,
            height: 4096,
            centerX: 0,
            centerY: 0,
            blockStart: 0,
            blockCount: 0,
        }));

        expect(decodeBamV2(structure, () => solidPage(0, 0, 0)).diagnostics.map((d) => d.code)).toContain(
            "animation-limit",
        );
    });

    // A crafted structure, not a file seen in the wild: its pages are decoded - up to 64 MiB each - only to
    // be discarded once a frame is refused, so the frames are judged first.
    it("refuses an implausible frame before decoding a single page", () => {
        const structure = oneBlockStructure();
        structure.frames = [{ width: 40000, height: 40000, centerX: 0, centerY: 0, blockStart: 0, blockCount: 0 }];
        let resolved = 0;

        const animation = decodeBamV2(structure, () => {
            resolved++;
            return solidPage(0, 0, 0);
        });
        expect(animation.diagnostics.map((d) => d.code)).toContain("frame-limit");
        expect(resolved).toBe(0);
    });

    // Crafted again: the largest real v2 (BG2:EE's MAPICONS) decodes 58 pages, 15.2M pixels in all.
    it("refuses a crafted structure whose pages decode to more than an animation may hold", () => {
        // Small pages, many of them: the bound counts pixels across pages, so what trips it is the page count
        // and not the page size, and a 256x256 page keeps building and decoding it cheap.
        const size = 256;
        const page = solidPage(0, 0, 0, 255, size);
        const structure = oneBlockStructure();
        const pageCount = Math.floor(MAX_ANIMATION_PIXELS / (size * size)) + 1;
        structure.blocks = Array.from({ length: pageCount }, (_, pageIndex) => ({
            ...structure.blocks[0]!,
            page: pageIndex,
        }));

        // The cache decodes the one byte array once; every required page still adds its pixels to the total.
        expect(
            decodeBamV2(structure, () => page, undefined, createPvrzPageCache()).diagnostics.map((d) => d.code),
        ).toContain("page-limit");
    });

    it("discovers required pages from the on-disk blocks", () => {
        // A caller's cached requiredPages cannot override the on-disk block references.
        const structure = oneBlockStructure({ page: 99 });

        const resolved: number[] = [];
        decodeBamV2(structure, (page) => {
            resolved.push(page);
            return solidPage(0, 0, 0);
        });
        expect(resolved).toEqual([99]);
    });

    it("reports an unreadable block whose source rectangle runs outside its page", () => {
        const structure = oneBlockStructure({ sourceX: 3, width: 4 });

        const animation = decodeBamV2(structure, () => solidPage(0, 0, 255));
        expect(animation.diagnostics.map((d) => d.code)).toContain("source-rectangle");
        expect(animation.frames[0]!.pixels.length).toBe(0);
    });
});

describe.skipIf(v2Files.length === 0)("decodeBamV2 (real corpus)", () => {
    it("decodes every corpus v2 BAM against its sibling PVRZ files", () => {
        for (const file of v2Files) {
            const structure = readBamV2Structure(new Uint8Array(fs.readFileSync(file)));
            const dir = path.dirname(file);
            const animation = decodeBamV2(structure, (page) => {
                const candidate = path.join(dir, pvrzResourceName(page));
                return fs.existsSync(candidate) ? new Uint8Array(fs.readFileSync(candidate)) : undefined;
            });

            expect(animation.frames, file).toHaveLength(structure.frames.length);
            for (const frame of animation.frames) {
                expect(frame.pixels.length, file).toBe(frame.width * frame.height * 4);
            }
            expect(animation.sequences, file).toHaveLength(structure.cycles.length);
        }
    });
});
