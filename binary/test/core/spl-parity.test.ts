/** Field and byte goldens captured from the TypeScript SPL codec. */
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
import { CORE_MODULE, createSplParity, emptyTally, formatTally, comparedPerOp } from "./spl-parity-check";

const ROOT = path.resolve(import.meta.dirname, "../../..");
const hash = (bytes: Uint8Array | string) => createHash("sha256").update(bytes).digest("hex");
const specs = [splHeaderSpecAnnotated, splAbilitySpecAnnotated, effectSpecAnnotated];
let core: Core;

describe.skipIf(!builtArtifactsPresent([CORE_MODULE], "pnpm core:build"))("SPL golden parity", () => {
    beforeAll(async () => {
        core = await instantiateCore(fs.readFileSync(CORE_MODULE));
    });
    test("covers every synthetic SPL fixture", () => {
        const dir = "binary/test/fixtures/spl";
        expect(goldens.map((g) => g.file)).toEqual(
            fs
                .readdirSync(path.join(ROOT, dir))
                .sort()
                .map((name) => `${dir}/${name}`),
        );
    });
    test.each(goldens)("matches TypeScript field and write goldens for $file", (golden) => {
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
    test("compares every structure operation with the TypeScript codec", () => {
        const tally = emptyTally();
        const parity = createSplParity(core);
        for (const golden of goldens)
            parity.check(golden.file, fs.readFileSync(path.join(ROOT, golden.file)), tally, new Map());
        console.log(formatTally("synthetic fixtures", tally));
        expect(tally.failures).toEqual([]);
        expect(tally.openedBoth).toBe(goldens.length);
        expect(Object.values(comparedPerOp(tally)).every((count) => count > 0)).toBe(true);
    });
});
