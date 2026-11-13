/** Field and byte goldens captured from the TypeScript EFF codec. */
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { beforeAll, describe, expect, test } from "vitest";
import { instantiateCore, type Core } from "../../src/core/index";
import { effHeaderSpec } from "../../src/eff/specs/header";
import { effBodySpecAnnotated } from "../../src/eff/specs/body.overrides";
import goldens from "./eff-goldens.json";
import { createIeInvariants, emptyTally } from "./ie-parity-check";

const ROOT = path.resolve(import.meta.dirname, "../../..");
const hash = (bytes: Uint8Array | string) => createHash("sha256").update(bytes).digest("hex");
let core: Core;
describe("EFF golden parity", () => {
    beforeAll(async () => {
        core = await instantiateCore(fs.readFileSync(path.join(ROOT, "binary/wasm/formats-ie.wasm")));
    });
    test("goldens cover the EFF fixtures", () => {
        expect(goldens.map((g) => path.basename(g.file)).sort()).toEqual(
            fs.readdirSync(path.join(ROOT, "binary/test/fixtures/eff")).sort(),
        );
    });
    test.each(goldens)("matches the captured values and bytes of $file", (golden) => {
        const bytes = fs.readFileSync(path.join(ROOT, golden.file));
        expect(hash(bytes)).toBe(golden.inputSha256);
        const opened = core.open(bytes, "eff");
        if (!opened.ok) throw new Error(JSON.stringify(opened.diagnostics));
        const doc = opened.value;
        try {
            const values = [effHeaderSpec, effBodySpecAnnotated].flatMap((spec, section) =>
                Object.keys(spec).map((name) => ({ section, index: 0, name, value: doc.get(section, 0, name) })),
            );
            expect(values.length).toBe(golden.fields);
            expect(hash(JSON.stringify(values))).toBe(golden.valuesSha256);
            const written = doc.write();
            if (!written.ok) throw new Error(JSON.stringify(written.diagnostics));
            expect(hash(written.value)).toBe(golden.writtenSha256);
        } finally {
            doc.free();
        }
    });
    test("opens and stably writes every fixture through the core", () => {
        const invariants = createIeInvariants(core, "eff");
        const tally = emptyTally();
        for (const golden of goldens)
            invariants.check(golden.file, fs.readFileSync(path.join(ROOT, golden.file)), tally, new Map());
        expect(tally.failures).toEqual([]);
        expect(tally.writesCompared).toBe(goldens.length);
        expect(tally.refused).toBe(0);
    });
});
