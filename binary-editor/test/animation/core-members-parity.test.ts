import { openGame } from "@bgforge/binary";
import { defaultCore } from "@bgforge/binary/core";
import { describe, expect, it } from "vitest";
import { armourLevels, buildAnimationIndex } from "../../src/animation/animation-index";
import {
    ACTION_SCHEME_CODES,
    decodeActionCode,
    type ActionScheme,
} from "../../src/animation/animation-schemes/actions";
import { tableForFlavour } from "../../src/animation/animation-tables/index";
import { readSetManifest, writeSetManifest } from "../../src/animation/io/set-manifest";

import { hasReference, reference } from "./animation-reference";

describe("core action semantics", () => {
    it("compares every named code and unknown codes across every target", () => {
        const schemes = Object.keys(ACTION_SCHEME_CODES) as ActionScheme[];
        for (const scheme of schemes) {
            for (const code of [...ACTION_SCHEME_CODES[scheme], "MOD", "G100", ""]) {
                const expected = decodeActionCode(scheme, code);
                expect(
                    defaultCore().animationCall(new Uint8Array(), { op: "action-decode", scheme, code }),
                    `${scheme} ${code}`,
                ).toEqual(expected);
                expect(
                    defaultCore().animationCall(new Uint8Array(), {
                        op: "action-encode",
                        target: scheme,
                        action: expected,
                    }),
                    `${scheme} ${code}`,
                ).toContainEqual({ code, detail: "kept" });
            }
        }
    });
    it("keeps the set interchange fields frozen", () => {
        const manifest = writeSetManifest({
            source: { id: 4660, title: "Ogre", flavour: "bg2ee" },
            members: [{ resref: "MOGRG1", armour: 2, directory: "01-attack" }],
        });
        const input = { ...manifest, extra: "ignored", source: { ...manifest.source, extra: 42 } };
        expect(
            defaultCore().animationCall(new TextEncoder().encode(JSON.stringify(input)), { op: "set-manifest" }),
        ).toEqual(readSetManifest(input));
    });
});

for (const [install, dir] of [
    ["EE", process.env.BGFORGE_IE_GAME],
    ["classic", process.env.BGFORGE_IE_GAME_CLASSIC],
] as const) {
    describe.skipIf(dir === undefined || !hasReference)(`core members over ${install}`, () => {
        it("compares every set and every declared armour level, including unresolved sets", () => {
            const game = openGame(dir!);
            expect(game).toBeDefined();
            const sets = buildAnimationIndex(game!, tableForFlavour(game!.identity.flavour));
            const available = game!
                .list()
                .filter((ref) => ref.ext?.toLowerCase() === "bam" && game!.canRead(ref.resref, "bam"))
                .map((ref) => ref.resref.toUpperCase());
            const exists = (resref: string): boolean => game!.canRead(resref, "bam");
            const expected = sets.map((set) => ({
                id: set.id,
                armours: armourLevels(set).map((armour) => ({
                    armour,
                    members: reference().setMembers(set, armour, exists),
                })),
            }));
            const bytes = new TextEncoder().encode(
                JSON.stringify(sets.map((set) => ({ ...set, prefixByArmour: [...set.prefixByArmour] }))),
            );
            expect(defaultCore().animationCall(bytes, { op: "members", available })).toEqual(expected);
            const levels = expected.flatMap((set) => set.armours);
            const members = levels.flatMap((level) => level.members);
            process.stdout.write(
                `${install}: sets=${sets.length}, levels=${levels.length}, members=${members.length}, parts=${members.reduce((sum, member) => sum + member.parts.length, 0)}, emptyLevels=${levels.filter((level) => level.members.length === 0).length}\n`,
            );
        });
    });
}
