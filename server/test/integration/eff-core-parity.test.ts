/** Core-only invariants over every installed EFF, including loose overrides and BIF resources. */
import fs from "node:fs";
import { describe, expect, it } from "vitest";
import { openGame } from "@bgforge/binary/archive";
import { instantiateCore } from "../../../binary/src/core/index";
import { CORE_MODULE, createIeInvariants, emptyTally, formatTally } from "../../../binary/test/core/ie-parity-check";

const GAME = process.env.BGFORGE_IE_GAME;
describe.skipIf(!GAME)("EFF parity on an install", () => {
    it("opens every installed EFF and writes stable bytes", async () => {
        const core = await instantiateCore(fs.readFileSync(CORE_MODULE));
        const invariants = createIeInvariants(core, "eff");
        const game = openGame(GAME!);
        const tally = emptyTally();
        const missing: string[] = [];
        let truncated = 0;
        try {
            const files = game
                .list()
                .filter((r) => r.ext === "eff")
                .sort((a, b) => (a.resref < b.resref ? -1 : a.resref > b.resref ? 1 : 0));
            for (const ref of files) {
                const label = `${ref.resref.toLowerCase()}.eff`;
                if (!game.canRead(ref.resref, ref.type)) {
                    missing.push(`${label} (${ref.bif})`);
                    continue;
                }
                const bytes = game.read(ref.resref, ref.type);
                // BGEE ships this effect one byte short. It opens with findings and cannot be saved.
                const expectedTruncation = label === "spandead.eff" && bytes.length === 271;
                const allowed = new Map<string, string>();
                if (expectedTruncation) {
                    allowed.set(label, "The final effect byte is absent");
                    truncated++;
                }
                invariants.check(label, bytes, tally, allowed);
            }
            process.stdout.write(`${formatTally("EFF", GAME!, tally)}\nMissing: ${JSON.stringify(missing)}\n`);
            expect(tally.files).toBe(files.length - missing.length);
            expect(tally.files).toBeGreaterThan(0);
            expect(tally.failures).toEqual([]);
            expect(tally.refused).toBe(0);
            expect(tally.gracefulRead).toBe(truncated);
            expect(tally.writesCompared + tally.gracefulRead).toBe(tally.opened);
        } finally {
            game.close();
        }
    }, 600_000);
});
