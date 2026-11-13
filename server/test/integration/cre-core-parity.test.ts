/** Core-only invariants over every loose and archived creature in a local install. */
import fs from "node:fs";
import { describe, expect, it } from "vitest";
import { openGame } from "@bgforge/binary/archive";
import { instantiateCore } from "../../../binary/src/core/index";
import { CORE_MODULE, createIeInvariants, emptyTally, formatTally } from "../../../binary/test/core/ie-parity-check";

const GAME = process.env.BGFORGE_IE_GAME;
// BGEE ships these unowned memorized spells. Opening and stable writes retain them.
const ALLOWLIST: ReadonlyMap<string, string> = new Map([
    ["bpowyn.cre", "Six memorized spells have no owning range"],
    ["bpaluend.cre", "SPWI309 at memorized index 5 has no owning range"],
]);
describe.skipIf(!GAME)("CRE parity on an install", () => {
    it("opens every creature and writes stable bytes", async () => {
        const core = await instantiateCore(fs.readFileSync(CORE_MODULE));
        const game = openGame(GAME!);
        const tally = emptyTally();
        const invariants = createIeInvariants(core, "cre");
        const missing: string[] = [];
        try {
            const files = game
                .list()
                .filter((r) => r.ext === "cre")
                .sort((a, b) => a.resref.localeCompare(b.resref));
            for (const ref of files) {
                const label = `${ref.resref.toLowerCase()}.cre`;
                if (!game.canRead(ref.resref, ref.type)) {
                    missing.push(label);
                    continue;
                }
                invariants.check(label, game.read(ref.resref, ref.type), tally, ALLOWLIST);
            }
            process.stdout.write(`${formatTally("CRE", GAME!, tally)}\nMissing: ${JSON.stringify(missing)}\n`);
            expect(tally.files).toBe(files.length - missing.length);
            expect(tally.files).toBeGreaterThan(0);
            expect(tally.failures.length, tally.failures.slice(0, 5).join("\n")).toBe(0);
            expect(tally.refused).toBe(0);
            expect(tally.writesCompared + tally.gracefulRead).toBe(tally.opened);
        } finally {
            game.close();
        }
    }, 600_000);
});
