import { assert, expect, it } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import {
    serializeBamV2,
    decodeBamV2Core,
    parseBamV1,
    isRgbaAnimation,
    type RgbaAnimation,
} from "@bgforge/binary-editor/image";
import { readNeutralSetCore, convertSetCore } from "../../src/animation/core-set";
import { writeNeutralSet } from "../../src/animation/neutral/write";
import { IE_8_POINT_MIRRORED } from "../../src/animation/convert/target";
import type { AnimationSet } from "../../src/animation/animation-index";
import { readNeutralSet, setMembers, setStances, overlaidStride } from "../../src/animation/index";

function fixture() {
    const animation: RgbaAnimation = {
        colorModel: "rgba",
        meta: { sourceFormat: "bamv2" },
        frames: [0, 1].map((index) => ({
            width: 4,
            height: 4,
            offsetX: 2,
            offsetY: 3,
            pixels: new Uint8Array(
                Array.from({ length: 16 }, () => (index ? [0, 255, 0, 128] : [255, 0, 0, 255])).flat(),
            ),
        })),
        sequences: Array.from({ length: 8 }, () => ({ frameRefs: [0, 1], facing: "none" })),
    };
    const encoded = serializeBamV2(animation, { basePage: 100 });
    const pages = new Map(encoded.pages.map((page) => [page.page, page.bytes]));
    const declaration: AnimationSet = {
        id: 0xe000,
        code: "TEST",
        name: "TEST",
        prefixByArmour: new Map([[1, "TEST"]]),
        paperdollPrefix: undefined,
        scheme: { kind: "layout" },
        section: "monster_icewind",
        layout: "actionsOrCycles",
    };
    const io = {
        exists: (name: string) => name === "TESTWK",
        read: (name: string) => (name === "TESTWK" ? encoded.bam : undefined),
        readPage: (page: number) => pages.get(page),
    };
    return { encoded, pages, declaration, io };
}

it("projects compact v2 member tables without texture block records", () => {
    const { encoded } = fixture();
    expect(defaultCore().animationCall(encoded.bam, { op: "member-tables-v2" })).toEqual({
        frameCount: 2,
        frameAreas: [16, 16],
        sequences: Array.from({ length: 8 }, () => ({ frameRefs: [0, 1], facing: "none" })),
    });
});

it("opens RGBA members and direction rows through the public set facades", () => {
    const { declaration, io } = fixture();
    const set = readNeutralSet(declaration, io, { flavour: "bg2ee" });
    expect(set.variants[0]?.files.get("TESTWK")?.colorModel).toBe("rgba");
    expect(setStances(declaration, 1, io).map((row) => row.resref)).toEqual(["TESTWK"]);
});

it("reads an RGBA overlay at its base member's band width", () => {
    const { declaration, io } = fixture();
    const layered: AnimationSet = { ...declaration, section: "monster_layered_spell", layerPrefixes: ["OVER"] };
    const layeredIo = {
        ...io,
        exists: (name: string) => name === "TESTWK" || name === "OVERWK",
        read: () => io.read("TESTWK"),
    };
    const overlay = setMembers(layered, 1, layeredIo.exists).find((member) => member.resref === "OVERWK");
    expect(overlay?.overlays).toBe("TESTWK");
    expect(overlaidStride(layered, 1, layeredIo, overlay!)?.stride).toBe(8);
});

it("keeps readable members when another v2 member has a truncated table", () => {
    const { encoded, pages, declaration } = fixture();
    const skipped: { resource: string; reason: string }[] = [];
    const set = readNeutralSet(
        declaration,
        {
            exists: (name) => name === "TESTWK" || name === "TESTSD",
            read: (name) => (name === "TESTWK" ? encoded.bam.subarray(0, 8) : encoded.bam),
            readPage: (page) => pages.get(page),
            skipped,
        },
        { flavour: "bg2ee" },
    );
    expect([...set.variants[0]!.files.keys()]).toEqual(["TESTSD"]);
    expect(skipped.map((entry) => entry.resource)).toEqual(["TESTWK.BAM"]);
});

it("resolves an RGBA creature set and writes its unchanged BAM and every source page", () => {
    const { encoded, declaration, io } = fixture();
    const result = readNeutralSetCore(declaration, io, { flavour: "bg2ee" });
    expect(result.set.variants).toHaveLength(1);
    const animation = result.set.variants[0]!.files.get("TESTWK")!;
    expect(animation.colorModel).toBe("rgba");
    expect(animation.frames[0]!.pixels.slice(0, 4)).toEqual(new Uint8Array([255, 0, 0, 255]));
    const writes = writeNeutralSet(result.set);
    expect(writes.find((file) => file.resref === "TESTWK")?.bytes).toEqual(encoded.bam);
    for (const page of encoded.pages)
        expect(writes.find((file) => file.resref === `MOS${String(page.page).padStart(4, "0")}`)?.bytes).toEqual(
            page.bytes,
        );
});

it("converts RGBA set pixels into an indexed target and reports palette projection", () => {
    const { declaration, io } = fixture();
    const set = readNeutralSetCore(declaration, io, { flavour: "bg2ee" }).set;
    const result = convertSetCore(set, IE_8_POINT_MIRRORED, {
        prefix: "NEW",
        scheme: "action-codes",
        targetId: 1,
        container: "bam",
        notes: false,
    });
    expect(result.outcome).not.toBe("refused");
    if (result.outcome === "refused") return;
    expect(result.writes.map((file) => file.resref)).toEqual(["NEWWK"]);
    expect(result.report.has("alpha-flattened")).toBe(true);
});

it("refuses changed v2 pixels without page allocation and retains the original source bytes", () => {
    const { encoded, declaration, io } = fixture();
    const original = new Uint8Array(encoded.bam);
    const set = readNeutralSetCore(declaration, io, { flavour: "bg2ee" }).set;
    expect(set.variants).toHaveLength(1);
    set.variants[0]!.files.get("TESTWK")!.frames[0]!.pixels.fill(0);
    expect(() => writeNeutralSet(set)).toThrow(/page|allocat/i);
    expect(encoded.bam).toEqual(original);
});

it("keeps a partial multipart creature's available RGBA picture", () => {
    const { encoded, pages, declaration } = fixture();
    const partial = {
        ...declaration,
        id: 0x1100,
        section: "monster_quadrant",
        layout: "quadrant" as const,
        bandStride: 16,
    };
    const decoded = decodeBamV2Core(encoded.bam, (page) => pages.get(page));
    const wide = serializeBamV2(
        {
            ...decoded,
            sourceBytes: undefined,
            sourcePages: undefined,
            frames: decoded.frames.map((frame) => ({ ...frame, sourceBlocks: undefined })),
            sequences: Array.from({ length: 16 }, () => ({ frameRefs: [0, 1], facing: "none" })),
        },
        { basePage: 200 },
    );
    const widePages = new Map(wide.pages.map((page) => [page.page, page.bytes]));
    const io = {
        exists: (name: string) => name === "TESTG11",
        read: (name: string) => (name === "TESTG11" ? wide.bam : undefined),
        readPage: (page: number) => widePages.get(page),
    };
    const result = readNeutralSetCore(partial, io, { flavour: "bg2ee" });
    expect(result.set.variants).toHaveLength(1);
    expect(result.set.variants[0]!.actions[0]!.resrefs).toEqual(["TESTG11"]);
    expect(result.pictures[0]!.frames[0]![0]).toBe(4);
    expect(result.set.variants[0]!.files.get("TESTG11")!.frames[0]!.pixels.slice(0, 4)).toEqual(
        new Uint8Array([255, 0, 0, 255]),
    );
});

it("composes RGBA parts before converting their complete anchored picture", () => {
    const { declaration, io } = fixture();
    const source = readNeutralSetCore(declaration, io, { flavour: "bg2ee" }).set;
    const variant = source.variants[0]!;
    const first = variant.files.get("TESTWK")!;
    const second = { ...first, frames: first.frames.map((frame) => ({ ...frame, offsetX: frame.offsetX - 4 })) };
    const set = {
        ...source,
        variants: [
            {
                ...variant,
                files: new Map([
                    ["LEFT", first],
                    ["RIGHT", second],
                ]),
                actions: variant.actions.map((action) => ({ ...action, resrefs: ["LEFT", "RIGHT"] })),
            },
        ],
    };
    const result = convertSetCore(set, IE_8_POINT_MIRRORED, {
        prefix: "NEW",
        scheme: "action-codes",
        targetId: 1,
        container: "bam",
        notes: false,
    });
    expect(result.outcome).not.toBe("refused");
    if (result.outcome === "refused") return;
    expect(result.report.has("parts-composed")).toBe(true);
    expect(parseBamV1(result.writes[0]!.bytes).frames[0]!.width).toBe(8);
});

it("reuses source pages for an anchor edit and allocates pages for changed pixels", () => {
    const { declaration, io, encoded } = fixture();
    const set = readNeutralSetCore(declaration, io, { flavour: "bg2ee" }).set;
    const member = set.variants[0]!.files.get("TESTWK")!;
    assert(isRgbaAnimation(member), "Expected an RGBA member");
    const frame = member.frames[0]!;
    frame.offsetX = -12;
    const anchored = writeNeutralSet(set);
    const pages = new Map(
        anchored.filter((file) => file.extension === "PVRZ").map((file) => [Number(file.resref.slice(3)), file.bytes]),
    );
    expect(
        decodeBamV2Core(anchored.find((file) => file.resref === "TESTWK")!.bytes, (page) => pages.get(page)).frames[0]!
            .offsetX,
    ).toBe(-12);
    for (const page of encoded.pages) expect(pages.get(page.page)).toEqual(page.bytes);
    frame.pixels.fill(0);
    const repacked = writeNeutralSet(set, { pageBaseByMember: new Map([["TESTWK", 300]]) });
    const allocated = new Map(
        repacked.filter((file) => file.extension === "PVRZ").map((file) => [Number(file.resref.slice(3)), file.bytes]),
    );
    // Frame 1 is unchanged, so it keeps its source blocks and their pages byte for byte; only the cleared frame
    // takes pages from the requested base.
    const original = new Map(encoded.pages.map((page) => [page.page, page.bytes]));
    const keptPages = [...new Set(member.frames[1]!.sourceBlocks!.map((b) => b.page))];
    expect([...allocated.keys()].filter((page) => original.has(page))).toEqual(keptPages);
    expect(keptPages.map((page) => allocated.get(page))).toEqual(keptPages.map((page) => original.get(page)));
    const fresh = [...allocated.keys()].filter((page) => !original.has(page));
    expect(fresh.length).toBeGreaterThan(0);
    expect(fresh.every((page) => page >= 300)).toBe(true);
    const decoded = decodeBamV2Core(repacked.find((file) => file.resref === "TESTWK")!.bytes, (page) =>
        allocated.get(page),
    );
    expect(decoded.frames[0]!.pixels).toEqual(new Uint8Array(64));
    expect(decoded.frames[1]!.pixels).toEqual(
        decodeBamV2Core(encoded.bam, (page) => original.get(page)).frames[1]!.pixels,
    );
});
