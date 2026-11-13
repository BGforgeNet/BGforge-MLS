/** Full EFF corpus parity, including loose overrides and BIF resources. */
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { openGame } from "@bgforge/binary/archive";
import { instantiateCore } from "../../../binary/src/core/index";
import { compareEff, effParityTally } from "../../../binary/test/core/eff-codec-compare";

const GAME = process.env.BGFORGE_IE_GAME;
describe.skipIf(!GAME)("EFF parity on an install", () => {
    it("compares every installed EFF field and unchanged write", async () => {
        const core = await instantiateCore(
            fs.readFileSync(path.resolve(import.meta.dirname, "../../../binary/wasm/formats-ie.wasm")),
        );
        const game = openGame(GAME!);
        const tally = effParityTally();
        const missing: string[] = [];
        try {
            const files = game
                .list()
                .filter((r) => r.ext === "eff")
                .sort((a, b) => (a.resref < b.resref ? -1 : a.resref > b.resref ? 1 : 0));
            for (const ref of files) {
                if (game.canRead(ref.resref, ref.type))
                    compareEff(core, `${ref.resref}.eff`, game.read(ref.resref, ref.type), tally);
                else missing.push(`${ref.resref}.eff (${ref.bif})`);
            }
            process.stdout.write(`EFF parity ${JSON.stringify({ listed: files.length, missing, ...tally })}\n`);
            expect(tally.files).toBe(files.length - missing.length);
            expect(tally.files).toBeGreaterThan(0);
            expect(tally.failures).toEqual([]);
            expect(tally.oneSidedRefusals).toBe(0);
            expect(tally.writes).toBe(tally.tsOpened);
        } finally {
            game.close();
        }
    }, 600_000);
});
