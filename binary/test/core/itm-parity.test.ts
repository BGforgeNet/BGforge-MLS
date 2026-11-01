/**
 * Parity tier (a), run in CI with no game install: the Rust core against the TypeScript ITM codec over every
 * `.itm` the repository holds, and over the external mod corpus when it is checked out (`pnpm test:external`).
 * The checks are `./itm-parity-check.ts`'s; tier (b), over an installed game, is
 * `server/test/integration/itm-core-parity.test.ts`.
 */
import fs from "node:fs";
import path from "node:path";
import { beforeAll, describe, expect, test } from "vitest";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts";
import { instantiateCore } from "@bgforge/binary/core";
import {
    CORE_MODULE,
    comparedPerOp,
    createItmParity,
    emptyTally,
    formatTally,
    type ItmParity,
    type ParityTally,
} from "./itm-parity-check";

const REPO_ROOT = path.resolve(import.meta.dirname, "../../..");
const EXTERNAL = path.join(REPO_ROOT, "external/infinity-engine");
const CLEAN_FIXTURE = path.join(REPO_ROOT, "crates/formats-ie/tests/fixtures/two-abilities.itm");

/**
 * Directories that hold no repository fixture: dependencies, build output, scratch and caches (all gitignored),
 * and the external corpus, walked on its own below. Hidden directories (`.git`, editor and tool state) are skipped
 * as well.
 */
const NOT_FIXTURES = new Set(["node_modules", "external", "tmp", "target", "dist", "coverage", "out"]);

/** Every `.itm` under `root`, any case, as sorted paths relative to the repository. */
function findItms(root: string, skipDir: (name: string) => boolean): string[] {
    const found: string[] = [];
    const walk = (dir: string): void => {
        for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
            const full = path.join(dir, entry.name);
            if (entry.isDirectory() && !skipDir(entry.name)) walk(full);
            else if (entry.isFile() && entry.name.toLowerCase().endsWith(".itm")) found.push(full);
        }
    };
    if (fs.existsSync(root)) walk(root);
    return found.map((file) => path.relative(REPO_ROOT, file)).sort();
}

const repoFiles = findItms(REPO_ROOT, (name) => name.startsWith(".") || NOT_FIXTURES.has(name));
const externalFiles = findItms(EXTERNAL, (name) => name === ".git");
if (externalFiles.length === 0) {
    console.warn(`[itm parity] ${EXTERNAL} holds no ITM (0 files): the external leg is skipped`);
}

/** Validator errors accepted on a file both sides read, by file and with the reviewed reason. None so far. */
const ALLOWLIST: ReadonlyMap<string, string> = new Map();

let parity: ItmParity;

function sweep(files: readonly string[]): ParityTally {
    const tally = emptyTally();
    for (const file of files) {
        parity.check(file, new Uint8Array(fs.readFileSync(path.join(REPO_ROOT, file))), tally, ALLOWLIST);
    }
    return tally;
}

/** One planted copy of the clean fixture, checked alone. */
function checkOne(label: string, bytes: Uint8Array, allowlist = ALLOWLIST): ParityTally {
    const tally = emptyTally();
    parity.check(label, bytes, tally, allowlist);
    return tally;
}

/** The first failures, enough to name the classes without flooding the report. */
const failureSummary = (tally: ParityTally) => ({ count: tally.failures.length, first: tally.failures.slice(0, 40) });

describe.skipIf(!builtArtifactsPresent([CORE_MODULE], "pnpm core:build"))("ITM parity, core against TypeScript", () => {
    beforeAll(async () => {
        parity = createItmParity(await instantiateCore(fs.readFileSync(CORE_MODULE)));
    });

    test(`agrees on every repository fixture (${repoFiles.length} files)`, () => {
        const tally = sweep(repoFiles);
        console.log(formatTally("repository fixtures", tally));
        expect(failureSummary(tally)).toEqual({ count: 0, first: [] });
        // Every repository fixture is a well-formed ITM; a malformed one would be a graceful read, named here.
        expect({ files: tally.files, openedBoth: tally.openedBoth, graceful: tally.gracefulRead }).toEqual({
            files: repoFiles.length,
            openedBoth: repoFiles.length,
            graceful: 0,
        });
        expect(Object.values(comparedPerOp(tally)).every((compared) => compared > 0)).toBe(true);
    });

    test.skipIf(externalFiles.length === 0)(`agrees on the external corpus (${externalFiles.length} files)`, () => {
        const tally = sweep(externalFiles);
        console.log(formatTally("external/infinity-engine", tally));
        expect(failureSummary(tally)).toEqual({ count: 0, first: [] });
        expect(tally.files).toBe(externalFiles.length);
        expect(tally.openedBoth).toBeGreaterThan(0);
        expect(Object.values(comparedPerOp(tally)).every((compared) => compared > 0)).toBe(true);
    });

    // Controls: the classes the clean population never shows, each shown able to register.
    test("a file TypeScript fails on opens in the core as a graceful read", () => {
        const bytes = new Uint8Array(fs.readFileSync(CLEAN_FIXTURE));
        // The header's abilities offset (0x64), moved past the end of the file.
        new DataView(bytes.buffer).setUint32(0x64, 0x1000, true);
        const tally = checkOne("abilities-outside-file", bytes);
        expect(failureSummary(tally)).toEqual({ count: 0, first: [] });
        expect({ graceful: tally.gracefulRead, codes: [...tally.gracefulDiagnostics] }).toEqual({
            graceful: 1,
            codes: [["error:section-outside-file", 1]],
        });
    });

    test("bytes that are not an ITM are refused by both sides", () => {
        const tally = checkOne("not-an-itm", new TextEncoder().encode("CRE V1.0".padEnd(0x72, "\0")));
        expect({ failures: tally.failures, bothRefused: tally.bothRefused, graceful: tally.gracefulRead }).toEqual({
            failures: [],
            bothRefused: 1,
            graceful: 0,
        });
    });

    test("a value outside a closed enum is a validator warning, tallied and not failed", () => {
        const bytes = new Uint8Array(fs.readFileSync(CLEAN_FIXTURE));
        // Ability 0's attack type (the first byte after the 0x72-byte header): 9 is no attack type.
        bytes[0x72] = 9;
        const tally = checkOne("attack-type-9", bytes);
        expect(failureSummary(tally)).toEqual({ count: 0, first: [] });
        expect([...tally.validate]).toEqual([["warning:enum-unknown", 1]]);
    });

    test("a validator error on a file TypeScript accepts is a failure unless the allowlist names the file", () => {
        const bytes = new Uint8Array(fs.readFileSync(CLEAN_FIXTURE));
        // The header's equipping effect count (0x70): 9 effects from 0 run past the file's 4.
        new DataView(bytes.buffer).setUint16(0x70, 9, true);
        const label = "equipping-range-past-effects";
        const flagged = checkOne(label, bytes);
        const accepted = checkOne(label, bytes, new Map([[label, "the control's own planted range"]]));
        expect({ flagged: flagged.failures, accepted: accepted.failures, allowlisted: accepted.allowlisted }).toEqual({
            flagged: [`${label}: validate: effect-range-outside-list (effects 0..9 past the 4 effects of the file)`],
            accepted: [],
            allowlisted: 1,
        });
    });
});
