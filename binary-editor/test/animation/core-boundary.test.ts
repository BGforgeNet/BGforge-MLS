import { expect, test, vi } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { composeSetMember, convertSetCore, readNeutralSetCore } from "../../src/animation/core-set";
import { writeNeutralSet } from "../../src/animation/neutral/write";
import { IE_8_POINT_MIRRORED } from "../../src/animation/convert/target";
import type { AnimationSet } from "../../src/animation/animation-index";
import type { NeutralSet } from "../../src/animation/neutral/model";
import { emptyPalette, type IndexedAnimation } from "../../src/image/model/animation.ts";
import { packArtifacts } from "../../src/image/core-artifacts.ts";
import { modelInput } from "../../src/image/core.ts";

const animation: IndexedAnimation = {
    palette: emptyPalette(),
    frames: [],
    sequences: [],
    meta: { sourceFormat: "bam", transparentIndex: 0 },
};
const identity: NeutralSet["identity"] = {
    sourceId: 0xe000,
    code: "TEST",
    name: "TEST",
    sourceFlavour: "bg2ee",
    sourceSection: "monster_icewind",
};
const set: NeutralSet = {
    identity,
    variants: [{ armour: 1, actions: [], files: new Map([["TESTWK", animation]]) }],
};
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
const io = { exists: () => false, read: () => undefined };
const json = (value: unknown): Uint8Array => new TextEncoder().encode(JSON.stringify(value));

function withResponse(files: Map<string, Uint8Array>, run: () => void): void {
    const mocked = vi.spyOn(defaultCore(), "animationBytes").mockReturnValue(packArtifacts(files));
    try {
        run();
    } finally {
        mocked.mockRestore();
    }
}

test.each(["pixels", "result.json"])("composition rejects an omitted %s", (missing) => {
    const files = new Map([
        ["pixels", defaultCore().imageDefaultPalette()],
        ["result.json", json({ model: "indexed", sequences: [] })],
    ]);
    files.delete(missing);
    withResponse(files, () => {
        expect(() => composeSetMember([animation, animation])).toThrow("Member composition omitted its model");
    });
});

function readResponse() {
    const header = {
        identity,
        variants: [{ armour: 1, files: ["TESTWK"], actions: [] }],
        files: [
            {
                resref: "TESTWK",
                key: "pixels",
                sourceKey: "source",
                sequences: [],
                transparent: 0,
                compressed: false,
                directionLayout: "non-directional",
                rle: [],
                model: "indexed",
                pages: [] as [number, string][],
            },
        ],
        inventory: [],
        pictures: [] as { key: string }[],
    };
    return {
        header,
        files: new Map([
            ["pixels", defaultCore().imageDefaultPalette()],
            ["source", new Uint8Array()],
        ]),
    };
}

test("set reads reject omitted metadata", () => {
    withResponse(new Map(), () => {
        expect(() => readNeutralSetCore(declaration, io, { flavour: "bg2ee" })).toThrow(
            "Core set read omitted metadata",
        );
    });
});

test.each(["pixels", "source"])("set reads reject omitted member %s", (missing) => {
    const { header, files } = readResponse();
    files.delete(missing);
    files.set("result.json", json(header));
    withResponse(files, () => {
        expect(() => readNeutralSetCore(declaration, io, { flavour: "bg2ee" })).toThrow("Core set read omitted TESTWK");
    });
});

test("set reads reject an omitted page", () => {
    const { header, files } = readResponse();
    header.files[0]!.pages.push([7, "page"]);
    files.set("result.json", json(header));
    withResponse(files, () => {
        expect(() => readNeutralSetCore(declaration, io, { flavour: "bg2ee" })).toThrow("Core set read omitted page 7");
    });
});

test("set reads reject an omitted indexed palette", () => {
    const { header, files } = readResponse();
    const packet = new Uint8Array(defaultCore().imageDefaultPalette());
    new DataView(packet.buffer).setUint32(20, 0, true);
    files.set("pixels", packet);
    files.set("result.json", json(header));
    withResponse(files, () => {
        expect(() => readNeutralSetCore(declaration, io, { flavour: "bg2ee" })).toThrow(
            "Core set read omitted TESTWK's palette",
        );
    });
});

test("set reads reject an omitted variant member", () => {
    const { header, files } = readResponse();
    header.variants[0]!.files.push("MISSING");
    files.set("result.json", json(header));
    withResponse(files, () => {
        expect(() => readNeutralSetCore(declaration, io, { flavour: "bg2ee" })).toThrow(
            "Core set read omitted member MISSING",
        );
    });
});

test("set reads reject an omitted picture", () => {
    const { header, files } = readResponse();
    header.pictures.push({ key: "picture" });
    files.set("result.json", json(header));
    withResponse(files, () => {
        expect(() => readNeutralSetCore(declaration, io, { flavour: "bg2ee" })).toThrow(
            "Core set read omitted its picture",
        );
    });
});

test("set reads default an omitted RLE flag to false", () => {
    const { header, files } = readResponse();
    const input = modelInput(
        {
            ...animation,
            frames: [{ width: 1, height: 1, offsetX: 0, offsetY: 0, pixels: new Uint8Array([0]) }],
        },
        "bam",
    );
    const core = defaultCore();
    const document = core.imageCreate(input.bytes, input.options);
    try {
        files.set("pixels", core.imageFrames(document.handle, [0]));
    } finally {
        core.imageFree(document.handle);
    }
    files.set("result.json", json(header));
    withResponse(files, () => {
        const result = readNeutralSetCore(declaration, io, { flavour: "bg2ee" });
        expect(result.set.variants[0]!.files.get("TESTWK")!.frames[0]).toMatchObject({ rleEncoded: false });
    });
});

const options = { prefix: "NEW", scheme: "action-codes", targetId: 0xe001, notes: false } as const;

test("conversion rejects omitted metadata", () => {
    withResponse(new Map(), () => {
        expect(() => convertSetCore(set, IE_8_POINT_MIRRORED, options)).toThrow(
            "Core conversion omitted its result metadata",
        );
    });
});

test.each(["pixels", "original"])("conversion rejects an omitted member %s", (missing) => {
    const files = new Map([
        [
            "result.json",
            json({
                outcome: "lossless",
                losses: [],
                files: [
                    {
                        resref: "NEWWK",
                        sourceResref: missing === "original" ? "MISSING" : "TESTWK",
                        key: "pixels",
                        directional: false,
                        sequences: [],
                        model: "indexed",
                    },
                ],
            }),
        ],
        ["pixels", defaultCore().imageDefaultPalette()],
    ]);
    if (missing === "pixels") files.delete("pixels");
    withResponse(files, () => {
        expect(() => convertSetCore(set, IE_8_POINT_MIRRORED, options)).toThrow("Core conversion omitted member NEWWK");
    });
});

test("conversion returns a bundled refusal before reading files or losses", () => {
    const refusal = { outcome: "refused", reason: "Target cannot represent these directions" };
    withResponse(new Map([["result.json", json(refusal)]]), () => {
        expect(convertSetCore(set, IE_8_POINT_MIRRORED, options)).toEqual(refusal);
    });
});

test("set writes reject an omitted member artifact", () => {
    withResponse(new Map(), () => {
        expect(() => writeNeutralSet(set)).toThrow("Missing set artifact TESTWK.BAM");
    });
});

test("set writes reject an unexpected artifact extension", () => {
    withResponse(
        new Map([
            ["TESTWK.BAM", new Uint8Array()],
            ["unexpected.txt", new Uint8Array()],
        ]),
        () => {
            expect(() => writeNeutralSet(set)).toThrow("Unexpected set artifact unexpected.txt");
        },
    );
});
