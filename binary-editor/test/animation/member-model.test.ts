import { expect, test } from "vitest";
import { composeSetMember, convertSetCore } from "../../src/animation/core-set";
import { readNeutralSet } from "../../src/animation/neutral/read";
import { serializeMember } from "../../src/animation/neutral/write";
import { bandedPair } from "../image/bam-fixtures.ts";
import { layerLabel } from "../../src/animation/animation-schemes/layers";
import { ieGroups } from "../../src/animation/group-labels";
import { characterActionCode } from "../../src/animation/animation-schemes/character";
import { IE_8_POINT_PAIRED, unfillableSlots } from "../../src/animation/convert/target";
import { emptyPalette, type IndexedAnimation, type RgbaAnimation } from "../../src/image/index.ts";

function indexed(pixel: number, offsetX: number): IndexedAnimation {
    const palette = emptyPalette();
    palette[1] = { r: 255, g: 0, b: 0, a: 255 };
    palette[2] = { r: 0, g: 255, b: 0, a: 255 };
    return {
        palette,
        frames: [{ width: 1, height: 1, offsetX, offsetY: 0, pixels: new Uint8Array([pixel]) }],
        sequences: [{ frameRefs: [0], facing: "none" }],
        meta: { sourceFormat: "bam", transparentIndex: 0 },
    };
}

test("member composition preserves adjacent indexed pixels and their shared anchor", () => {
    const left = indexed(1, 1);
    const right = indexed(2, 0);
    expect(composeSetMember([])).toBeUndefined();
    expect(composeSetMember([left])).toBe(left);
    const result = composeSetMember([left, right])!;
    expect(result.frames[0]).toMatchObject({ width: 2, height: 1, offsetX: 1, offsetY: 0 });
    expect(result.frames[0]!.pixels).toEqual(new Uint8Array([1, 2]));
    expect(result.sequences).toEqual([{ frameRefs: [0], facing: "none" }]);
    expect(result.meta.sourceFormat).toBe("bam");
    const empty = composeSetMember([
        { ...left, sequences: [] },
        { ...right, sequences: [] },
    ]);
    expect(empty?.frames).toEqual([]);
    expect(empty?.sequences).toEqual([]);
});

test("mixed member composition expands palette colours and preserves RGBA metadata", () => {
    const rgba: RgbaAnimation = {
        colorModel: "rgba",
        meta: { sourceFormat: "bamv2", fps: 20 },
        frames: [{ width: 1, height: 1, offsetX: 0, offsetY: 0, pixels: new Uint8Array([0, 0, 255, 255]) }],
        sequences: [{ frameRefs: [0], facing: "none" }],
    };
    const mixed = composeSetMember([indexed(1, 1), rgba])!;
    expect(mixed.colorModel).toBe("rgba");
    expect(mixed.frames[0]!.pixels).toEqual(new Uint8Array([255, 0, 0, 255, 0, 0, 255, 255]));
    const reverse = composeSetMember([rgba, indexed(1, 1)])!;
    expect(reverse.frames[0]!.pixels).toEqual(mixed.frames[0]!.pixels);
    expect(reverse.meta.fps).toBe(20);
    expect(() => serializeMember(rgba, "COLOUR")).toThrow(/true-colour BAM has PVRZ pages/);
});

test("paired conversion refuses a target whose base holds no direction slots", () => {
    const bytes = bandedPair(2, [0, 1, 2, 3, 4]);
    const set = readNeutralSet(
        {
            id: 0xe000,
            code: "TEST",
            name: "TEST",
            prefixByArmour: new Map([[1, "TEST"]]),
            paperdollPrefix: undefined,
            scheme: { kind: "layout" },
            section: "monster_icewind",
            layout: "actionsOrCycles",
        },
        { exists: (name) => name === "TESTWK", read: () => bytes },
        { flavour: "bgee" },
    );
    expect(
        convertSetCore(
            set,
            { ...IE_8_POINT_PAIRED, baseSlots: 0 },
            {
                prefix: "NEW",
                scheme: "action-codes",
                notes: false,
                targetId: 1,
            },
        ),
    ).toEqual({ outcome: "refused", reason: expect.stringMatching(/does not fit/) });
});

test("character action names distinguish cast, misc, ranged and inventory resources", () => {
    expect(characterActionCode({ kind: "attack", detail: 5 })).toBe("A5");
    expect(characterActionCode({ kind: "cast" })).toBe("CA");
    expect(characterActionCode({ kind: "misc", detail: 12 })).toBe("G12");
    expect(characterActionCode({ kind: "shoot", weapon: "bow" })).toBe("SA");
    expect(characterActionCode({ kind: "shoot", weapon: "sling" })).toBe("SS");
    expect(characterActionCode({ kind: "shoot", weapon: "crossbow" })).toBe("SX");
    expect(characterActionCode({ kind: "paperdoll" })).toBe("INV");
});

test("layer and group labels leave unnamed families unspecified", () => {
    expect(layerLabel(undefined)).toBeUndefined();
    expect(layerLabel("unknown")).toBeUndefined();
    expect(layerLabel("monster_ankheg")).toBe("second piece");
    const groups = ieGroups(["unknown", "MOGRG1"], 6, "ie8");
    expect(groups).toHaveLength(6);
    expect(groups).toEqual(ieGroups("MOGRG1", 6, "ie8"));
    expect(ieGroups([], 6, "ie8")).toBeUndefined();
    expect(ieGroups("unknown", 6, "ie8")).toBeUndefined();
});

test("target slots accept mirrored art and identify directions with neither source nor mirror", () => {
    expect(unfillableSlots(IE_8_POINT_PAIRED, ["S", "SW", "W", "NW", "N"])).toEqual([]);
    expect(unfillableSlots(IE_8_POINT_PAIRED, ["S", "N"])).toEqual(["SW", "W", "NW", "NE", "E", "SE"]);
    expect(unfillableSlots(IE_8_POINT_PAIRED, [])).toEqual(IE_8_POINT_PAIRED.stored);
});
