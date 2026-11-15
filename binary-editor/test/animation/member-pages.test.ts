import { expect, test } from "vitest";
import { serializeBamV2, type RgbaAnimation } from "../../src/image/index.ts";
import { readNeutralSetCore } from "../../src/animation/core-set";
import { writeNeutralSet } from "../../src/animation/neutral/write";
import type { AnimationSet } from "../../src/animation/animation-index";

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

function fixture() {
    const animation: RgbaAnimation = {
        colorModel: "rgba",
        meta: { sourceFormat: "bamv2" },
        frames: [{ width: 4, height: 4, offsetX: 0, offsetY: 0, pixels: new Uint8Array(64).fill(255) }],
        sequences: Array.from({ length: 8 }, () => ({ frameRefs: [0], facing: "none" as const })),
    };
    const encoded = serializeBamV2(animation, { basePage: 100 });
    const pages = new Map(encoded.pages.map((page) => [page.page, page.bytes]));
    return { encoded, pages };
}

test("set reads share page lookups and emit each shared page once", () => {
    const { encoded, pages } = fixture();
    const requested: number[] = [];
    const result = readNeutralSetCore(
        declaration,
        {
            exists: (name) => name === "TESTWK" || name === "TESTSD",
            read: () => encoded.bam,
            readPage: (page) => {
                requested.push(page);
                return pages.get(page);
            },
        },
        { flavour: "bg2ee" },
    );
    expect(requested).toEqual([...pages.keys()]);
    expect(result.writes.filter((file) => file.extension === "PVRZ").map((file) => file.bytes)).toEqual([
        ...pages.values(),
    ]);
    expect([...result.set.variants[0]!.files.keys()]).toEqual(["TESTSD", "TESTWK"]);
});

test("missing set pages are recorded as unreadable members", () => {
    const { encoded } = fixture();
    const skipped: { resource: string; reason: string }[] = [];
    const io = { exists: (name: string) => name === "TESTWK", read: () => encoded.bam, skipped };
    const absent = readNeutralSetCore(declaration, io, { flavour: "bg2ee" });
    expect(absent.set.variants.flatMap((variant) => [...variant.files.keys()])).toEqual([]);
    expect(skipped).toEqual([{ resource: "TESTWK.BAM", reason: expect.stringMatching(/page/i) }]);
    const missing = readNeutralSetCore(declaration, { ...io, readPage: () => undefined }, { flavour: "bg2ee" });
    expect(missing.set.variants.flatMap((variant) => [...variant.files.keys()])).toEqual([]);
});

test("set writes reject different bytes for one source page name", () => {
    const { encoded, pages } = fixture();
    const result = readNeutralSetCore(
        declaration,
        {
            exists: (name) => name === "TESTWK" || name === "TESTSD",
            read: () => encoded.bam,
            readPage: (page) => pages.get(page),
        },
        { flavour: "bg2ee" },
    );
    const variant = result.set.variants[0]!;
    const second = variant.files.get("TESTWK")!;
    if (second.colorModel !== "rgba") throw new Error("Expected RGBA member");
    second.sourcePages = new Map([[100, new Uint8Array([1])]]);
    expect(() => writeNeutralSet(result.set)).toThrow("Conflicting source page MOS0100.PVRZ");
    second.sourcePages = new Map([[100, new Uint8Array(pages.get(100)!.length).fill(1)]]);
    expect(() => writeNeutralSet(result.set)).toThrow("Conflicting source page MOS0100.PVRZ");
});
