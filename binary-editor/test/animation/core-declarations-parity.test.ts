import { openGame } from "@bgforge/binary";
import { defaultCore, type AnimationResourceSpan } from "@bgforge/binary/core";
import { describe, expect, it } from "vitest";
import { type AnimationSet } from "../../src/animation/animation-index";
import { tableForFlavour } from "../../src/animation/animation-tables/index";
import type { GameHandle } from "../../src/animation/game-handle";
import { hasReference, reference } from "./animation-reference";
import { BG2_TABLE } from "../../src/animation/animation-tables/bg2";
import { EFFECT_ROWS } from "../../src/animation/animation-tables/effects";

function packed(game: GameHandle): { bytes: Uint8Array; resources: AnimationResourceSpan[] } {
    const resources: AnimationResourceSpan[] = [];
    const chunks: Uint8Array[] = [];
    let total = 0;
    const add = (resref: string, extension: "ini" | "ids"): void => {
        const bytes = game.canRead(resref, extension) ? game.read(resref, extension) : undefined;
        resources.push({ resref, extension, start: total, length: bytes?.length ?? 0, readable: bytes !== undefined });
        if (bytes !== undefined) {
            chunks.push(bytes);
            total += bytes.length;
        }
    };
    add("ANISND", "ids");
    add("ANIMATE", "ids");
    for (const ref of game.list()) {
        if (ref.ext?.toLowerCase() === "ini" && /^[0-9a-f]{1,4}$/i.test(ref.resref)) add(ref.resref, "ini");
    }
    const bytes = new Uint8Array(total);
    let at = 0;
    for (const chunk of chunks) {
        bytes.set(chunk, at);
        at += chunk.length;
    }
    return { bytes, resources };
}

// JSON transport represents Maps as ordered pairs.
function wire(sets: readonly AnimationSet[]): unknown {
    return sets.map((set) => ({ ...set, prefixByArmour: [...set.prefixByArmour] }));
}

it("keeps the native fallback snapshots equal to their checked table sources", () => {
    for (const flavour of ["bg2", "tob", "bgt"]) {
        expect(defaultCore().animationCall(new Uint8Array(), { op: "table", flavour }), flavour).toEqual([
            ...BG2_TABLE,
        ]);
    }
    for (const flavour of ["bg1", "totsc", "bgee", "sod", "bg2ee", "eet"]) {
        expect(defaultCore().animationCall(new Uint8Array(), { op: "table", flavour }), flavour).toEqual([
            ...new Map(EFFECT_ROWS),
        ]);
    }
});

describe.skipIf(!hasReference)("core animation declarations", () => {
    it("matches sparse INI output and parsed fields", () => {
        const declaration = { section: "monster", resref: "MXYZ", animationType: 0xa000, splitBams: false };
        const text = reference().writeAnimationIni(declaration);
        expect(defaultCore().animationCall(new Uint8Array(), { op: "ini-write", declaration })).toBe(text);
        expect(defaultCore().animationCall(new TextEncoder().encode(text), { op: "ini-read" })).toEqual(
            reference().parseAnimationIni(new TextEncoder().encode(text)),
        );
    });
    it("matches each checked fallback table including insertion order", () => {
        for (const flavour of ["tob", "bg2", "bgt", "bg1", "totsc", "bgee", "sod", "bg2ee", "eet", "unknown"]) {
            const table = reference().tableForFlavour(flavour);
            expect(defaultCore().animationCall(new Uint8Array(), { op: "table", flavour }), flavour).toEqual(
                table === undefined ? null : [...table],
            );
        }
    });
});

for (const [install, dir] of [
    ["EE", process.env.BGFORGE_IE_GAME],
    ["classic", process.env.BGFORGE_IE_GAME_CLASSIC],
] as const) {
    describe.skipIf(dir === undefined || !hasReference)(`core declarations over ${install}`, () => {
        it("compares every indexed set, including unresolved ids, and every animation INI", () => {
            const game = openGame(dir!);
            expect(game).toBeDefined();
            const input = packed(game!);
            const table = tableForFlavour(game!.identity.flavour);
            const actual = defaultCore().animationCall<unknown[]>(input.bytes, {
                op: "index",
                resources: input.resources,
                ...(table === undefined ? {} : { table: [...table] }),
            });
            const expected = reference().buildAnimationIndex(game!, table);
            expect(actual).toEqual(wire(expected));
            let inis = 0;
            for (const resource of input.resources) {
                if (resource.extension !== "ini" || resource.readable === false) continue;
                const bytes = input.bytes.subarray(resource.start, resource.start + resource.length);
                expect(defaultCore().animationCall(bytes, { op: "ini-read" }), resource.resref).toEqual(
                    reference().parseAnimationIni(bytes),
                );
                inis += 1;
            }
            process.stdout.write(
                `${install}: sets=${expected.length}, unresolved=${expected.filter((s) => s.scheme.kind === "unimplemented").length}, inis=${inis}\n`,
            );
        });
    });
}
