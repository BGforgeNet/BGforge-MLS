import { FRM_FACINGS, parseFrm } from "@bgforge/binary-editor/image";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { setImmediate as yieldToTimers } from "node:timers/promises";
import { describe, expect, it } from "vitest";
import { decodeActionCode } from "../../src/animation/animation-schemes/actions";
import { FALLOUT_FRM } from "../../src/animation/convert/target";
import { convertSetCore } from "../../src/animation/core-set";
import type { NeutralSet } from "../../src/animation/neutral/model";
import { hasReference, reference } from "./animation-reference";

interface DatArchive {
    entries(): { name: string }[];
    read(name: string): Uint8Array;
    free(): void;
}
interface DatLibrary {
    Archive: { fromBytes(bytes: Uint8Array): DatArchive };
}
const directory = process.env.BGFORGE_FALLOUT_GAME;
const modulePath = process.env.BGFORGE_DAT_MODULE;
const digest = (bytes: Uint8Array): string => createHash("sha256").update(bytes).digest("hex");

describe.skipIf(directory === undefined || modulePath === undefined || !hasReference)(
    "neutral conversion over the installed Fallout archives",
    () => {
        it("keeps every FRM and split-member conversion equal to the reference", async () => {
            // The generated archive library supplies this API; its location is an explicit fixture input.
            const library = createRequire(import.meta.url)(modulePath!) as DatLibrary;
            const archives = readdirSync(directory!)
                .filter((name) => /\.dat$/i.test(name) && !/^unins\d+\.dat$/i.test(name))
                .sort();
            expect(archives.length).toBeGreaterThan(0);
            let checked = 0;
            let split = 0;
            for (const archiveName of archives) {
                const archive = library.Archive.fromBytes(readFileSync(path.join(directory!, archiveName)));
                let members = 0;
                try {
                    for (const entry of archive.entries().filter((candidate) => /\.fr[m0-5]$/i.test(candidate.name))) {
                        const animation = parseFrm(archive.read(entry.name));
                        const resref = path.posix.basename(entry.name.replaceAll("\\", "/")).replace(/\.[^.]+$/, "");
                        const action = decodeActionCode("fallout-critter", resref.slice(-2).toLowerCase());
                        const set: NeutralSet = {
                            identity: {
                                sourceId: 0,
                                code: resref,
                                name: resref,
                                sourceFlavour: "fallout2",
                                sourceSection: undefined,
                            },
                            variants: [
                                {
                                    armour: undefined,
                                    files: new Map([[resref, animation]]),
                                    actions: [
                                        {
                                            label: resref,
                                            action,
                                            resrefs: [resref],
                                            band: 0,
                                            cycles: {
                                                kind: "directional",
                                                directions: FRM_FACINGS.map((facing, sequenceIndex) => ({
                                                    facing,
                                                    sequenceIndex,
                                                })),
                                            },
                                        },
                                    ],
                                },
                            ],
                        };
                        const options = {
                            prefix: "TARGET",
                            scheme: "fallout-critter",
                            targetId: 0,
                            notes: false,
                        } as const;
                        const expected = reference().convertSet(set, FALLOUT_FRM, options);
                        const actual = convertSetCore(set, FALLOUT_FRM, options);
                        expect(actual.outcome, `${archiveName}:${entry.name}`).toBe(expected.outcome);
                        expect(actual.outcome, `${archiveName}:${entry.name}`).not.toBe("refused");
                        if (actual.outcome === "refused" || expected.outcome === "refused") continue;
                        expect(
                            actual.writes.map((file) => [file.resref, file.extension, digest(file.bytes)]),
                            `${archiveName}:${entry.name}`,
                        ).toEqual(expected.writes.map((file) => [file.resref, file.extension, digest(file.bytes)]));
                        checked += 1;
                        members += 1;
                        if (!/\.frm$/i.test(entry.name)) split += 1;
                        // Serial batches retain one owned image result and permit deadline checks.
                        // eslint-disable-next-line no-await-in-loop
                        if (checked % 64 === 0) await yieldToTimers();
                    }
                } finally {
                    archive.free();
                }
                process.stdout.write(`${archiveName}: converted members=${members}\n`);
            }
            expect(checked).toBeGreaterThan(0);
            expect(split).toBeGreaterThan(0);
            process.stdout.write(`Fallout: converted members=${checked}, split members=${split}\n`);
        }, 900000);
    },
);
