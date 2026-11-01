/**
 * Runs a mod script over an install and places what it staged with WeiDU's bookkeeping, as the command of a WeiDU
 * component (`AT_NOW`, with the game directory as working directory). The mod gets the core's generated API, the
 * `--var` values and a `ModHost` (`host.ts`). Every staged document is validated first; a refusal places nothing.
 *
 * Usage: tsx mods/run-mod.ts <mod.ts> --game <dir> --backup <dir> --component <n> [--fail-after <k>]
 *        [--var <key>=<value> ...] [--corrupt-staged <resref>]
 *
 * `--backup` is the component's backup directory relative to the game directory (`<BACKUP>/<n>`). `--fail-after`
 * stops placement after that many files and `--corrupt-staged` points one staged item's equipping-effect range past
 * its effect list after the mod ran: both are controls for WeiDU's rollback and for validate-before-place.
 * Prints one `run-mod:` JSON line (phase times, the mod's counts, staged warnings by code); exits 1 with the
 * reason on stderr when the mod throws, a staged document is refused, or placement fails.
 */

import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { Game } from "../crates/core-node/ts/generated.ts";
import { ModHost } from "./host.ts";

export interface ModReport {
    readonly counts: Readonly<Record<string, number>>;
    /** Per-phase times the mod measured itself, in milliseconds. */
    readonly phases?: Readonly<Record<string, number>>;
}

type Mod = (game: Game, vars: ReadonlyMap<string, string>, host: ModHost) => ModReport;

const ITM_EXPORT = path.resolve(import.meta.dirname, "../crates/formats-ie/spec/itm.json");

function required(name: string, value: string | undefined): string {
    if (value === undefined) throw new Error(`--${name} is required`);
    return value;
}

function count(name: string, value: string | undefined): number | undefined {
    if (value === undefined) return undefined;
    const n = Number(value);
    if (!Number.isInteger(n) || n < 0) throw new Error(`--${name} must be a non-negative integer, got ${value}`);
    return n;
}

/** The byte offset of a header field, from the spec export the core was built from. */
function headerOffset(field: string): number {
    const exported = JSON.parse(fs.readFileSync(ITM_EXPORT, "utf8")) as {
        structs: { header: { fields: { name: string; offset: number }[] } };
    };
    const found = exported.structs.header.fields.find((f) => f.name === field);
    if (!found) throw new Error(`the ITM export has no header field ${field}`);
    return found.offset;
}

function corrupt(game: Game, resref: string): void {
    const bytes = game.native.stagedBytes(resref, "itm");
    if (bytes === null) throw new Error(`--corrupt-staged ${resref}: the mod did not stage it`);
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    view.setUint16(headerOffset("featureBlocksIndex"), 0xffff, true);
    view.setUint16(headerOffset("featureBlocksCount"), 1, true);
    game.native.stageRawForTest(resref, "itm", bytes);
}

async function main(): Promise<number> {
    const { values, positionals } = parseArgs({
        allowPositionals: true,
        options: {
            game: { type: "string" },
            backup: { type: "string" },
            component: { type: "string" },
            "fail-after": { type: "string" },
            var: { type: "string", multiple: true },
            "corrupt-staged": { type: "string" },
        },
    });
    const [modPath] = positionals;
    const gameDir = required("game", values.game);
    const backup = required("backup", values.backup);
    const component = count("component", required("component", values.component)) ?? 0;
    const failAfter = count("fail-after", values["fail-after"]);
    if (modPath === undefined) throw new Error("the mod script path is required");
    const vars = new Map<string, string>();
    for (const assignment of values.var ?? []) {
        const eq = assignment.indexOf("=");
        if (eq <= 0) throw new Error(`--var takes key=value, got ${assignment}`);
        vars.set(assignment.slice(0, eq), assignment.slice(eq + 1));
    }

    const phases: Record<string, number> = {};
    let mark = performance.now();
    const lap = (name: string) => {
        const now = performance.now();
        phases[name] = Math.round(now - mark);
        mark = now;
    };

    const mod = (await import(pathToFileURL(path.resolve(modPath)).href)) as { default: Mod };
    lap("loadMs");
    const game = Game.open(gameDir);
    lap("openMs");
    const host = await ModHost.open(game, gameDir, component);
    lap("hostMs");
    const report = mod.default(game, vars, host);
    lap("runMs");
    if (values["corrupt-staged"] !== undefined) corrupt(game, values["corrupt-staged"]);

    const refusals = game.native.validateStaged();
    const warnings: Record<string, number> = {};
    for (const finding of game.native.stagedFindings()) {
        if (finding.severity === "warning") warnings[finding.code] = (warnings[finding.code] ?? 0) + 1;
    }
    lap("validateMs");
    if (refusals.length > 0) {
        for (const r of refusals) console.error(`run-mod: refused ${r.resref}: ${r.message}`);
        console.error(`run-mod: ${refusals.length} staged documents refused; nothing placed`);
        return 1;
    }
    const placed = game.native.place(backup, component, failAfter);
    lap("placeMs");
    console.log(
        `run-mod: ${JSON.stringify({ staged: game.native.stagedCount(), placed, phases, warnings, counts: report.counts, modPhases: report.phases ?? {} })}`,
    );
    return 0;
}

try {
    process.exitCode = await main();
} catch (error) {
    console.error(`run-mod: ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 1;
}
