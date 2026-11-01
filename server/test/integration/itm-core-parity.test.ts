/**
 * Parity tier (b): the Rust core against the TypeScript ITM codec over every ITM an installed game's index lists,
 * override and BIFs alike, each read once through `openGame`. The checks are
 * `binary/test/core/itm-parity-check.ts`'s, shared with tier (a) (`binary/test/core/itm-parity.test.ts`).
 *
 * Skips on an unset BGFORGE_IE_GAME, as the other install-gated suites do: game data is not redistributable, so
 * CI has no install to point it at. Set it to a local install to run this suite.
 */
import fs from "node:fs";
import { beforeAll, describe, expect, it } from "vitest";
import { openGame, type Game, type GameResourceRef } from "@bgforge/binary/archive";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts";
import { instantiateCore } from "../../../binary/src/core/index";
import {
    CORE_MODULE,
    comparedPerOp,
    createItmParity,
    emptyTally,
    formatTally,
    type ItmParity,
} from "../../../binary/test/core/itm-parity-check";

/** An installed IE game directory. Unset means "skip". */
const GAME = process.env.BGFORGE_IE_GAME;

/** Validator errors accepted on a file both sides read, by `<resref>.itm` and with the reviewed reason. None so far. */
const ALLOWLIST: ReadonlyMap<string, string> = new Map();

/**
 * A hang detector, not a stopwatch: the sweep is one synchronous loop over a few thousand files, each opened
 * several times by the core (once per structure op) and parsed as often by TypeScript.
 */
const SWEEP_TIMEOUT_MS = 600_000;

/**
 * Checks every listed ITM. A resource the index lists whose bytes are not installed (a KEY naming an absent BIF)
 * is counted and named, never dropped silently.
 */
function sweep(game: Game, items: readonly GameResourceRef[], parity: ItmParity) {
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
    let parity: ItmParity;

    beforeAll(async () => {
        // The describe is skipped without GAME, so this runs only with it set.
        game = openGame(GAME!);
        // Sorted by code unit, not locale, so the order (and the first failures reported) is the same everywhere.
        items = game
            .list()
            .filter((ref) => ref.ext === "itm")
            .sort((a, b) => (a.resref < b.resref ? -1 : a.resref > b.resref ? 1 : 0));
        parity = createItmParity(await instantiateCore(fs.readFileSync(CORE_MODULE)));
    });

    it(
        "agrees on every ITM the install lists",
        () => {
            const { tally, notInstalled } = sweep(game, items, parity);
            console.log(formatTally(`${GAME} (${items.length} listed, ${notInstalled.length} not installed)`, tally));
            console.log(`  not installed: ${notInstalled.length === 0 ? "none" : notInstalled.join(", ")}`);

            expect({ count: tally.failures.length, first: tally.failures.slice(0, 40) }).toEqual({
                count: 0,
                first: [],
            });
            // Population floors, so a collapsed sweep cannot pass vacuously: files judged, and each op compared.
            expect(tally.files).toBe(items.length - notInstalled.length);
            expect(tally.openedBoth).toBeGreaterThan(0);
            expect(Object.values(comparedPerOp(tally)).every((compared) => compared > 0)).toBe(true);
        },
        SWEEP_TIMEOUT_MS,
    );
});
