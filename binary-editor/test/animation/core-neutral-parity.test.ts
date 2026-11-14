import { openGame } from "@bgforge/binary";
import { composeParts, isRgbaAnimation } from "@bgforge/binary-editor/image";
import { createHash } from "node:crypto";
import { setImmediate as yieldToTimers } from "node:timers/promises";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { bandedPair } from "../image/bam-fixtures.ts";
import { buildAnimationIndex } from "../../src/animation/animation-index";
import { tableForFlavour } from "../../src/animation/animation-tables/index";
import { readNeutralSetCore } from "../../src/animation/core-set";
import type { NeutralSet } from "../../src/animation/neutral/model";
import { writeNeutralSet, type MemberWrite } from "../../src/animation/neutral/write";
import { setMembers, stanceIo } from "../../src/animation/set-stances";
import { hasReference, reference } from "./animation-reference";
import { CLERIC_MALE_GNOME_SET } from "./ie-game-fixtures";
const digest = (bytes: Uint8Array): string => createHash("sha256").update(bytes).digest("hex");
const written = (files: readonly MemberWrite[]) =>
    files.map((file) => [file.resref, file.extension, digest(file.bytes)]);

function shape(set: NeutralSet) {
    return {
        identity: set.identity,
        variants: set.variants.map((variant) => ({
            armour: variant.armour,
            actions: variant.actions,
            files: [...variant.files].map(([name, animation]) => ({
                name,
                sequences: animation.sequences,
                frames: animation.frames.map((frame) => [
                    frame.width,
                    frame.height,
                    frame.offsetX,
                    frame.offsetY,
                    digest(frame.pixels),
                ]),
                palette: isRgbaAnimation(animation) ? undefined : animation.palette,
            })),
        })),
    };
}

it.skipIf(!hasReference)("keeps paired source files, action confidence and source-owned writes", () => {
    const files = new Map([
        ["CDMB1G1", bandedPair(4, [0, 1, 2, 3, 4])],
        ["CDMB1G1E", bandedPair(4, [5, 6, 7])],
    ]);
    const io = { exists: (name: string) => files.has(name), read: (name: string) => files.get(name) };
    const expected = reference().readNeutralSet(CLERIC_MALE_GNOME_SET, io, { flavour: "tob" });
    const actual = readNeutralSetCore(CLERIC_MALE_GNOME_SET, io, { flavour: "tob" });
    expect(shape(actual.set)).toEqual(shape(expected));
    expect(actual.writes).toEqual(reference().writeNeutralSet(expected));
});

for (const [install, directory] of [
    ["EE", process.env.BGFORGE_IE_GAME],
    ["classic", process.env.BGFORGE_IE_GAME_CLASSIC],
] as const) {
    describe.skipIf(directory === undefined || !hasReference)(`neutral set parity over ${install}`, () => {
        let game: NonNullable<ReturnType<typeof openGame>>;
        let io: ReturnType<typeof stanceIo>;
        let sets: ReturnType<typeof buildAnimationIndex>;
        const totals = { sets: 0, members: 0, unresolved: 0, pictures: 0 };
        beforeAll(() => {
            const opened = openGame(directory!);
            if (!opened) throw new Error("The parity install cannot be opened");
            game = opened;
            io = stanceIo(game);
            sets = buildAnimationIndex(game, tableForFlavour(game.identity.flavour));
        });
        afterAll(() => {
            game.close();
            process.stdout.write(
                `${install}: sets=${totals.sets}, unresolved=${totals.unresolved}, member round trips=${totals.members}, pictures=${totals.pictures}\n`,
            );
        });
        // Each set belongs to one bounded partition.
        it.each(Array.from({ length: 8 }, (_, partition) => ({ partition, label: partition + 1 })))(
            "compares member pictures and source-owned round trips, part $label",
            async ({ partition }) => {
                let members = 0;
                let unresolved = 0;
                let pictures = 0;
                const selected = sets.filter((_, index) => index % 8 === partition);
                const exists = io.exists;
                expect(selected.length).toBeGreaterThan(0);
                for (const declaration of selected) {
                    const expected = reference().readNeutralSet(declaration, io, { flavour: game!.identity.flavour });
                    const actual = readNeutralSetCore(declaration, io, { flavour: game!.identity.flavour });
                    expect(shape(actual.set), `0x${declaration.id.toString(16)}`).toEqual(shape(expected));
                    const originalWrites = written(reference().writeNeutralSet(expected));
                    expect(written(actual.writes), `source artifacts 0x${declaration.id.toString(16)}`).toEqual(
                        originalWrites,
                    );
                    expect(written(writeNeutralSet(actual.set)), `round trip 0x${declaration.id.toString(16)}`).toEqual(
                        originalWrites,
                    );
                    members += actual.writes.length;
                    if (actual.set.variants.length === 0) unresolved += 1;
                    for (const variant of expected.variants) {
                        const first = variant.actions[0];
                        if (!first) continue;
                        const parts = first.resrefs
                            .map((name) => variant.files.get(name)!)
                            .filter((part) => !isRgbaAnimation(part));
                        const composed = parts.length === 1 ? parts[0] : (composeParts(parts) ?? parts[0]);
                        if (!composed) continue;
                        const cycles =
                            first.cycles.kind === "directional"
                                ? first.cycles.directions.map((direction) => direction.sequenceIndex)
                                : first.cycles.sequenceIndices;
                        const golden = cycles.flatMap((cycle) => {
                            const index = composed.sequences[cycle]?.frameRefs.find(
                                (frameRef) => composed.frames[frameRef] !== undefined,
                            );
                            const frame = index === undefined ? undefined : composed.frames[index];
                            return frame
                                ? [[frame.width, frame.height, frame.offsetX, frame.offsetY, frame.pixels]]
                                : [];
                        });
                        expect(
                            actual.pictures.find((picture) => picture.armour === variant.armour)?.frames,
                            `picture 0x${declaration.id.toString(16)} level ${variant.armour}`,
                        ).toEqual(golden);
                        pictures += 1;
                    }
                    // The inventory includes every resolved filename, including unreadable members.
                    const declared = [...declaration.prefixByArmour.keys()].flatMap((armour) =>
                        setMembers(declaration, armour, exists).flatMap((member) => member.parts),
                    );
                    expect(new Set(actual.inventory.map((member) => member.resref))).toEqual(new Set(declared));
                    // Each native call owns its output; yielding between sets bounds memory and runs the deadline.
                    // eslint-disable-next-line no-await-in-loop
                    await yieldToTimers();
                }
                totals.sets += selected.length;
                totals.members += members;
                totals.unresolved += unresolved;
                totals.pictures += pictures;
                process.stdout.write(
                    `${install} part ${partition + 1}: sets=${selected.length}, member round trips=${members}, pictures=${pictures}\n`,
                );
            },
            180000,
        );
    });
}
