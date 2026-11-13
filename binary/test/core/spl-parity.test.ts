/**
 * Tier (a): committed goldens captured from the TypeScript SPL codec immediately before its removal in
 * the commit introducing spl-goldens.json. Capture covered every tracked SPL fixture and then retired with
 * that codec. SHA-256 pins every decoded field value and the serialized bytes independently of the core.
 * Tier (b) and the optional external corpus check core-only invariants; no TypeScript reference remains.
 */
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { beforeAll, describe, expect, test } from "vitest";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts";
import { instantiateCore, type Core } from "../../src/core/index";
import { splHeaderSpecAnnotated } from "../../src/spl/specs/header.overrides";
import { splAbilitySpecAnnotated } from "../../src/spl/specs/ability.overrides";
import { effectSpecAnnotated } from "../../src/ie-common/specs/effect.overrides";
import goldens from "./spl-goldens.json";
import { CORE_MODULE, createSplInvariants, emptyTally, formatTally } from "./spl-parity-check";

const ROOT = path.resolve(import.meta.dirname, "../../..");
const NOT_FIXTURES = new Set(["node_modules", "external", "tmp", "target", "dist", "coverage", "out"]);
function findSpls(root: string, skip: (name: string) => boolean): string[] {
    if (!fs.existsSync(root)) return [];
    return fs
        .readdirSync(root, { withFileTypes: true })
        .flatMap((entry) => {
            const file = path.join(root, entry.name);
            if (entry.isDirectory()) return skip(entry.name) ? [] : findSpls(file, skip);
            return entry.isFile() && /\.spl$/i.test(entry.name) ? [path.relative(ROOT, file)] : [];
        })
        .sort();
}
const files = findSpls(ROOT, (name) => name.startsWith(".") || NOT_FIXTURES.has(name));
const external = findSpls(path.join(ROOT, "external/infinity-engine"), (name) => name === ".git");
const hash = (bytes: Uint8Array | string) => createHash("sha256").update(bytes).digest("hex");
const specs = [splHeaderSpecAnnotated, splAbilitySpecAnnotated, effectSpecAnnotated];
let core: Core;
describe.skipIf(!builtArtifactsPresent([CORE_MODULE], "pnpm core:build"))("SPL golden parity", () => {
    beforeAll(async () => {
        core = await instantiateCore(fs.readFileSync(CORE_MODULE));
    });
    test("goldens cover every repository SPL fixture", () => {
        expect(goldens.map((g) => g.file)).toEqual(files);
    });
    test.each(goldens)("matches the retired codec for $file", (golden) => {
        const bytes = fs.readFileSync(path.join(ROOT, golden.file));
        expect(hash(bytes)).toBe(golden.inputSha256);
        const opened = core.open(bytes, "spl");
        if (!opened.ok) throw new Error(JSON.stringify(opened.diagnostics));
        const doc = opened.value;
        try {
            const counts = doc.layout().sections.map((s) => (s.state === "readable" ? s.count : -1));
            expect(counts).toEqual(golden.counts);
            const fields = counts
                .flatMap((count, section) =>
                    Array.from({ length: count }, (_, index) =>
                        Object.keys(specs[section]!).map((name) => ({
                            section,
                            index,
                            name,
                            value: doc.get(section, index, name),
                        })),
                    ),
                )
                .flat();
            expect(fields.length).toBe(golden.fields);
            expect(hash(JSON.stringify(fields))).toBe(golden.valuesSha256);
            const written = doc.write();
            if (!written.ok) throw new Error(JSON.stringify(written.diagnostics));
            expect(hash(written.value)).toBe(golden.writtenSha256);
        } finally {
            doc.free();
        }
    });
    test.skipIf(!external.length)("stable writes over the external SPL corpus", () => {
        const tally = emptyTally();
        const check = createSplInvariants(core);
        for (const file of external) check.check(file, fs.readFileSync(path.join(ROOT, file)), tally, new Map());
        console.log(formatTally("external/infinity-engine", tally));
        expect(tally.failures).toEqual([]);
        expect(tally.opened).toBe(external.length);
        expect(tally.writesCompared).toBe(external.length);
    });
    test("counts graceful reads and refuses an unchanged write with an unreadable section", () => {
        const bytes = new Uint8Array(fs.readFileSync(path.join(ROOT, goldens.find((g) => g.counts[1]! > 0)!.file)));
        new DataView(bytes.buffer).setUint32(0x64, 0x10000, true);
        const tally = emptyTally();
        createSplInvariants(core).check(
            "unreadable",
            bytes,
            tally,
            new Map([["unreadable", "planted unreadable section"]]),
        );
        expect({
            opened: tally.opened,
            graceful: tally.gracefulRead,
            writes: tally.writesCompared,
            failures: tally.failures,
        }).toEqual({ opened: 1, graceful: 1, writes: 0, failures: [] });
    });
    test("counts and fails a file that is not SPL", () => {
        const tally = emptyTally();
        createSplInvariants(core).check("not-spl", new Uint8Array(0x72), tally, new Map());
        expect(tally.refused).toBe(1);
        expect(tally.failures).toHaveLength(1);
        expect(tally.failures[0]).toContain("signature");
    });
});
