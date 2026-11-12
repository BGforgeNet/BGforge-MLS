/**
 * Tier (b): core-only open, stable-write and validator invariants over every ITM an installed game's index lists,
 * override and BIFs alike, each read once through `openGame`. The checks are
 * `binary/test/core/itm-parity-check.ts`'s, shared with tier (a) (`binary/test/core/itm-parity.test.ts`).
 *
 * Skips on an unset BGFORGE_IE_GAME, as the other install-gated suites do: game data is not redistributable, so
 * CI has no install to point it at. Set it to a local install to run this suite.
 */
import fs from "node:fs";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { openGame, type Game, type GameResourceRef } from "@bgforge/binary/archive";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts";
import { instantiateCore } from "../../../binary/src/core/index";
import {
    CORE_MODULE,
    createItmInvariants,
    emptyTally,
    formatTally,
    type ItmInvariants,
} from "../../../binary/test/core/itm-parity-check";

/** An installed IE game directory. Unset means "skip". */
const GAME = process.env.BGFORGE_IE_GAME;

/** Accepted validator errors, by `<resref>.itm` and with the technical reason. None so far. */
const ALLOWLIST: ReadonlyMap<string, string> = new Map();

/**
 * A hang detector: the synchronous sweep opens and writes a few thousand files twice each.
 */
const SWEEP_TIMEOUT_MS = 600_000;

/**
 * Checks every listed ITM. A resource the index lists whose bytes are not installed (a KEY naming an absent BIF)
 * is counted and named, never dropped silently.
 */
function sweep(game: Game, items: readonly GameResourceRef[], parity: ItmInvariants) {
    const tally = emptyTally();
    const notInstalled: string[] = [];
    for (const ref of items) {
        const label = `${ref.resref}.itm`;
        if (game.canRead(ref.resref, ref.type)) parity.check(label, game.read(ref.resref, ref.type), tally, ALLOWLIST);
        else notInstalled.push(`${label} (${ref.bif})`);
    }
    return { tally, notInstalled };
}

describe.skipIf(!GAME || !builtArtifactsPresent([CORE_MODULE], "pnpm core:build"))("ITM parity on an install", () => {
    let game: Game;
    let items: GameResourceRef[];
    let parity: ItmInvariants;

    beforeAll(async () => {
        // The describe is skipped without GAME, so this runs only with it set.
        game = openGame(GAME!);
        // Sorted by code unit, not locale, so the order (and the first failures reported) is the same everywhere.
        items = game
            .list()
            .filter((ref) => ref.ext === "itm")
            .sort((a, b) => (a.resref < b.resref ? -1 : a.resref > b.resref ? 1 : 0));
        parity = createItmInvariants(await instantiateCore(fs.readFileSync(CORE_MODULE)));
    });
    afterAll(() => game?.close());

    it(
        "opens every ITM the install lists and writes stable bytes",
        () => {
            const { tally, notInstalled } = sweep(game, items, parity);
            console.log(formatTally(`${GAME} (${items.length} listed, ${notInstalled.length} not installed)`, tally));
            console.log(`  not installed: ${notInstalled.length === 0 ? "none" : notInstalled.join(", ")}`);

            expect({ count: tally.failures.length, first: tally.failures.slice(0, 40) }).toEqual({
                count: 0,
                first: [],
            });
            // Population floors prevent a collapsed sweep from passing vacuously.
            expect(tally.files).toBe(items.length - notInstalled.length);
            expect(tally.opened).toBeGreaterThan(0);
            expect(tally.refused).toBe(0);
            expect(tally.writesCompared + tally.gracefulRead).toBe(tally.opened);
        },
        SWEEP_TIMEOUT_MS,
    );
});
