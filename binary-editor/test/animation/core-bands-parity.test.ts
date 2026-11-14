import { openGame } from "@bgforge/binary";
import { defaultCore } from "@bgforge/binary/core";
import { readBamV1Tables } from "@bgforge/binary-editor/image";
import { describe, expect, it } from "vitest";
import { armourLevels, buildAnimationIndex } from "../../src/animation/animation-index";
import type { PartTables } from "../../src/animation/animation-schemes/part-tables";
import { tableForFlavour } from "../../src/animation/animation-tables/index";
import { blockLabel, blockSequences, ieBlocks } from "../../src/animation/group-labels";
import { setMembers, stanceIo } from "../../src/animation/set-stances";
import { isMalformedResource } from "../../src/animation/skipped";
import { hasReference, reference } from "./animation-reference";

const encode = (value: unknown): Uint8Array => new TextEncoder().encode(JSON.stringify(value));

describe("core block declarations", () => {
    it("compares all declared block layouts and their sequence labels", () => {
        const tokens = ["g1", "g2", "g3", "g4", "g5", "ca", "a1", "a2", "a3", "a4", "a5", "a6", "-"] as const;
        const schemes = ["ie8", "ie9", "ie16", "ie1"] as const;
        const sections = [
            undefined,
            "character",
            "character_old",
            "monster",
            "monster_old",
            "monster_layered",
            "monster_layered_spell",
            "monster_ankheg",
            "monster_large",
            "monster_large16",
            "ambient_static",
            "monster_quadrant",
            "multi_new",
            "town_static",
            "flying",
        ];
        let compared = 0;
        for (const token of tokens)
            for (const scheme of schemes)
                for (const section of sections)
                    for (let count = 0; count <= 12; count++) {
                        const expected = ieBlocks(token, scheme, count, section);
                        if (expected === undefined) continue;
                        const names = [token === "-" ? "ART" : `ART${token}`];
                        expect(
                            defaultCore().animationCall(new Uint8Array(), {
                                op: "groups",
                                names,
                                count,
                                scheme,
                                ...(section === undefined ? {} : { section }),
                            }),
                        ).toEqual(expected);
                        for (const group of expected) {
                            expect(defaultCore().animationCall(encode(group), { op: "block-sequences" })).toEqual(
                                blockSequences(group),
                            );
                            expect(defaultCore().animationCall(encode(group), { op: "block-label" })).toBe(
                                blockLabel(group),
                            );
                        }
                        compared += 1;
                    }
        expect(compared).toBeGreaterThan(0);
        expect(
            defaultCore().animationCall(new Uint8Array(), {
                op: "groups",
                names: ["UNKNOWN"],
                count: 999,
                scheme: "ie9",
            }),
        ).toBeNull();
        process.stdout.write(`block combinations=${compared}\n`);
    });
});

for (const [install, dir] of [
    ["EE", process.env.BGFORGE_IE_GAME],
    ["classic", process.env.BGFORGE_IE_GAME_CLASSIC],
] as const) {
    describe.skipIf(dir === undefined || !hasReference)(`core bands over ${install}`, () => {
        it("compares every stance and its direction confidence to the reference", () => {
            const game = openGame(dir!);
            expect(game).toBeDefined();
            const io = stanceIo(game!);
            const sets = buildAnimationIndex(game!, tableForFlavour(game!.identity.flavour));
            const available = game!
                .list()
                .filter((ref) => ref.ext?.toLowerCase() === "bam" && game!.canRead(ref.resref, "bam"))
                .map((ref) => ref.resref.toUpperCase());
            const unreadable = new Set<string>();
            let levels = 0;
            let rows = 0;
            for (const set of sets)
                for (const armour of armourLevels(set)) {
                    const tables: Record<string, PartTables> = {};
                    const parts = new Set(setMembers(set, armour, io.exists).flatMap((member) => member.parts));
                    for (const part of parts) {
                        const bytes = io.read(part);
                        if (bytes === undefined) {
                            unreadable.add(part);
                            continue;
                        }
                        try {
                            const table = readBamV1Tables(bytes);
                            tables[part] = {
                                sequences: table.sequences,
                                frameCount: table.frameCount,
                                frameAreas: table.frameAreas,
                            };
                        } catch (error) {
                            if (!isMalformedResource(error)) throw error;
                            unreadable.add(part);
                        }
                    }
                    const expected = reference().setStances(set, armour, io);
                    const input = { set: { ...set, prefixByArmour: [...set.prefixByArmour] }, armour, tables };
                    expect(
                        defaultCore().animationCall(encode(input), { op: "stances", available }),
                        `${set.id.toString(16)} armour ${armour}`,
                    ).toEqual(expected);
                    levels += 1;
                    rows += expected.length;
                }
            process.stdout.write(
                `${install}: sets=${sets.length}, levels=${levels}, stances=${rows}, unreadable=${JSON.stringify([...unreadable].sort())}\n`,
            );
        }, 180000);
    });
}
