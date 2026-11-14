import { describe, expect, it } from "vitest";
import { loadImage } from "@bgforge/image";
import { bandedPair } from "../../image/test/bam-fixtures.ts";
import { readNeutralSet } from "../src/neutral/read";
import { convertSet } from "../src/convert/convert";
import { convertSetCore } from "../src/core-set";
import { IE_8_POINT_MIRRORED, IE_8_POINT_PAIRED, FALLOUT_FRM } from "../src/convert/target";
import type { AnimationSet } from "../src/animation-index";

describe("whole-set conversion through the core", () => {
    const set: AnimationSet = {
        id: 0xe000,
        code: "TEST",
        name: "TEST",
        prefixByArmour: new Map([[1, "TEST"]]),
        paperdollPrefix: undefined,
        scheme: { kind: "layout" },
        section: "monster_icewind",
        layout: "actionsOrCycles",
    };
    const source = bandedPair(4, [0, 1, 2, 3, 4]);
    const neutral = (): ReturnType<typeof readNeutralSet> =>
        readNeutralSet(
            set,
            { exists: (name) => name === "TESTWK", read: (name) => (name === "TESTWK" ? source : undefined) },
            { flavour: "bgee" },
        );
    for (const target of [IE_8_POINT_MIRRORED, IE_8_POINT_PAIRED, FALLOUT_FRM]) {
        it(`keeps output pictures and refusal status for ${target.label}`, () => {
            const options = { prefix: "NEW", targetId: 0x7100, scheme: "action-codes", notes: false } as const;
            const expected = convertSet(neutral(), target, options);
            expect(expected.outcome).not.toBe("refused");
            const actual = convertSetCore(neutral(), target, options);
            expect(actual.outcome).toBe(expected.outcome);
            if (actual.outcome === "refused" || expected.outcome === "refused") return;
            expect(actual.writes.map((write) => [write.resref, write.extension])).toEqual(
                expected.writes.map((write) => [write.resref, write.extension]),
            );
            for (let i = 0; i < actual.writes.length; i++) {
                const one = actual.writes[i]!;
                const other = expected.writes[i]!;
                const picture = loadImage(one.bytes, `${one.resref}.${one.extension}`);
                const reference = loadImage(other.bytes, `${other.resref}.${other.extension}`);
                expect(
                    picture.frames.map((frame) => [
                        frame.width,
                        frame.height,
                        frame.offsetX,
                        frame.offsetY,
                        frame.pixels,
                    ]),
                ).toEqual(
                    reference.frames.map((frame) => [
                        frame.width,
                        frame.height,
                        frame.offsetX,
                        frame.offsetY,
                        frame.pixels,
                    ]),
                );
                expect(picture.sequences).toEqual(reference.sequences);
            }
        });
    }
});
