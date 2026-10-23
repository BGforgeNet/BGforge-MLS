/**
 * Compares two installs' states: every resource either install's `override` holds, read through `openGame()` on
 * each side (so a side that did not write a resource reads the original), plus `dialog.tlk` and `chitin.key`.
 * Byte-identical resources are the same; others are decoded and compared after the normalizations in
 * `normalize.ts`, reporting the first differing path. A format without a codec here compares by bytes.
 *
 * Usage: pnpm exec tsx scripts/parity/install-compare.ts <gameA> <gameB> [--report <file.json>] [--list <n>]
 * Prints per-format counts and the first differences; exits 1 on any difference or one-sided read.
 */

import fs from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";
import { openGame, type Game } from "../../binary/src/archive/game";
import { resourceTypeCode, resourceTypeExt } from "../../binary/src/archive/resource-type";
import {
    NORMALIZATIONS,
    type Plain,
    creRustCanonical,
    normalizeBcs,
    normalizeCre,
    normalizeDlg,
    normalizeInPlace,
    normalizeItm,
    normalizeKey,
    normalizeTlk,
    scriptContextFor,
} from "./normalize";

type Verdict = "identical" | "same" | "different" | "unreadable";

interface Outcome {
    readonly name: string;
    readonly verdict: Verdict;
    readonly detail?: string;
}

/** The first path where two plain values differ, or undefined when they are equal. */
export function firstDifference(a: Plain, b: Plain, at = ""): { path: string; a: Plain; b: Plain } | undefined {
    if (a === b) return undefined;
    if (Array.isArray(a) && Array.isArray(b)) {
        for (let i = 0; i < Math.max(a.length, b.length); i++) {
            const found = firstDifference(a[i] ?? null, b[i] ?? null, `${at}[${i}]`);
            if (found) return found;
        }
        return a.length === b.length ? undefined : { path: `${at}.length`, a: a.length, b: b.length };
    }
    if (
        a !== null &&
        b !== null &&
        typeof a === "object" &&
        typeof b === "object" &&
        !Array.isArray(a) &&
        !Array.isArray(b)
    ) {
        // `Array.isArray` does not narrow a readonly array out of the union; the checks above have excluded it.
        const recA = a as Readonly<Record<string, Plain>>;
        const recB = b as Readonly<Record<string, Plain>>;
        for (const key of new Set([...Object.keys(recA), ...Object.keys(recB)])) {
            const found = firstDifference(recA[key] ?? null, recB[key] ?? null, `${at}.${key}`);
            if (found) return found;
        }
        return undefined;
    }
    return { path: at || "(value)", a, b };
}

function show(value: Plain): string {
    const text = JSON.stringify(value);
    return text.length > 160 ? `${text.slice(0, 160)}...` : text;
}

/** Override file names a game dir holds, as (resref, type) keys, the name kept for the report. */
function overrideKeys(gameDir: string): Map<string, string> {
    const dir = fs.readdirSync(gameDir).find((n) => n.toLowerCase() === "override");
    const keys = new Map<string, string>();
    if (dir === undefined) return keys;
    for (const name of fs.readdirSync(path.join(gameDir, dir))) {
        const dot = name.lastIndexOf(".");
        if (dot <= 0 || resourceTypeCode(name.slice(dot + 1)) === undefined) continue;
        keys.set(name.toUpperCase(), name);
    }
    return keys;
}

/** A game-relative file found case-insensitively segment by segment, or undefined. */
function findFile(gameDir: string, relative: string): string | undefined {
    let current = gameDir;
    for (const segment of relative.split("/")) {
        const hit = fs.existsSync(current)
            ? fs.readdirSync(current).find((n) => n.toLowerCase() === segment.toLowerCase())
            : undefined;
        if (hit === undefined) return undefined;
        current = path.join(current, hit);
    }
    return current;
}

async function main(): Promise<number> {
    const { values, positionals } = parseArgs({
        allowPositionals: true,
        options: { report: { type: "string" }, list: { type: "string" } },
    });
    const [dirA, dirB] = positionals;
    if (dirA === undefined || dirB === undefined) {
        throw new Error("usage: install-compare.ts <gameA> <gameB> [--report <file.json>] [--list <n>]");
    }
    const listLimit = Number(values.list ?? 20);
    const gameA = openGame(dirA);
    const gameB = openGame(dirB);
    const ctx = await scriptContextFor(gameA);
    const normalizers: Readonly<Record<string, (bytes: Uint8Array) => Plain>> = {
        dlg: (bytes) => normalizeDlg(bytes, ctx),
        bcs: (bytes) => normalizeBcs(bytes, ctx),
        cre: normalizeCre,
        itm: normalizeItm,
        are: (bytes) => normalizeInPlace(bytes, "are"),
        sto: (bytes) => normalizeInPlace(bytes, "sto"),
    };
    const fallbacks: Readonly<Record<string, (bytes: Uint8Array) => Plain>> = { cre: creRustCanonical };

    const outcomes = new Map<string, Outcome[]>();
    const record = (format: string, outcome: Outcome) =>
        outcomes.set(format, [...(outcomes.get(format) ?? []), outcome]);

    const compareBytes = (
        format: string,
        name: string,
        a: Uint8Array | undefined,
        b: Uint8Array | undefined,
        normalize?: (bytes: Uint8Array) => Plain,
    ) => {
        if (a === undefined || b === undefined) {
            record(format, { name, verdict: "unreadable", detail: `${a === undefined ? "A" : "B"} cannot read it` });
            return;
        }
        if (Buffer.from(a).equals(Buffer.from(b))) {
            record(format, { name, verdict: "identical" });
            return;
        }
        if (normalize === undefined) {
            record(format, { name, verdict: "different", detail: "bytes differ; no codec in the comparer" });
            return;
        }
        let na: Plain;
        let nb: Plain;
        const message = (error: unknown) => (error instanceof Error ? error.message : String(error));
        try {
            na = normalize(a);
            nb = normalize(b);
        } catch (error) {
            // A second reader for the format judges both files of the pair, so neither side's verdict depends on
            // which reader accepted it.
            const fallback = fallbacks[format];
            if (fallback === undefined) {
                record(format, { name, verdict: "unreadable", detail: message(error) });
                return;
            }
            try {
                na = fallback(a);
                nb = fallback(b);
            } catch (fallbackError) {
                const detail = `${message(error)}; then ${message(fallbackError)}`;
                record(format, { name, verdict: "unreadable", detail });
                return;
            }
        }
        const diff = firstDifference(na, nb);
        record(
            format,
            diff === undefined
                ? { name, verdict: "same" }
                : { name, verdict: "different", detail: `${diff.path}: ${show(diff.a)} vs ${show(diff.b)}` },
        );
    };

    const read = (game: Game, resref: string, type: number): Uint8Array | undefined =>
        game.canRead(resref, type) ? game.read(resref, type) : undefined;
    const names = new Set([...overrideKeys(dirA).keys(), ...overrideKeys(dirB).keys()]);
    for (const upper of [...names].sort()) {
        const dot = upper.lastIndexOf(".");
        const resref = upper.slice(0, dot);
        const ext = upper.slice(dot + 1).toLowerCase();
        const type = resourceTypeCode(ext);
        if (type === undefined) continue;
        compareBytes(
            resourceTypeExt(type) ?? ext,
            upper,
            read(gameA, resref, type),
            read(gameB, resref, type),
            normalizers[ext],
        );
    }
    for (const [format, relative, normalize] of [
        ["tlk", "lang/en_US/dialog.tlk", normalizeTlk],
        ["key", "chitin.key", normalizeKey],
    ] as const) {
        const fileA = findFile(dirA, relative);
        const fileB = findFile(dirB, relative);
        const bytesA = fileA === undefined ? undefined : fs.readFileSync(fileA);
        const bytesB = fileB === undefined ? undefined : fs.readFileSync(fileB);
        compareBytes(format, relative, bytesA, bytesB, normalize);
    }
    gameA.close();
    gameB.close();

    let failures = 0;
    const summary: Record<string, Record<Verdict, number>> = {};
    for (const [format, list] of [...outcomes].sort(([x], [y]) => x.localeCompare(y))) {
        const counts = { identical: 0, same: 0, different: 0, unreadable: 0 };
        for (const o of list) counts[o.verdict]++;
        summary[format] = counts;
        console.log(`${format}: ${JSON.stringify(counts)}`);
        const bad = list.filter((o) => o.verdict === "different" || o.verdict === "unreadable");
        failures += bad.length;
        for (const o of bad.slice(0, listLimit)) console.log(`  ${o.verdict} ${o.name}: ${o.detail ?? ""}`);
        if (bad.length > listLimit) console.log(`  ... and ${bad.length - listLimit} more`);
    }
    console.log(`normalizations: ${NORMALIZATIONS.map((n) => n.id).join(", ")}`);
    if (values.report !== undefined) {
        fs.writeFileSync(
            values.report,
            `${JSON.stringify({ summary, normalizations: NORMALIZATIONS, outcomes: Object.fromEntries(outcomes) }, null, 1)}\n`,
        );
    }
    return failures === 0 ? 0 : 1;
}

try {
    process.exitCode = await main();
} catch (error) {
    console.error(`install-compare: ${error instanceof Error ? error.message : String(error)}`);
    process.exitCode = 1;
}
