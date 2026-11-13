/** Field and byte goldens captured from the TypeScript creature codec. */
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { beforeAll, describe, expect, test } from "vitest";
import { instantiateCore, type Core } from "../../src/core/index";
import { creHeaderSpecAnnotated } from "../../src/cre/specs/header.overrides";
import { creKnownSpellSpecAnnotated } from "../../src/cre/specs/known-spell.overrides";
import { creSpellMemInfoSpecAnnotated } from "../../src/cre/specs/spell-mem-info.overrides";
import { creMemorizedSpellSpecAnnotated } from "../../src/cre/specs/memorized-spell.overrides";
import { creItemSpecAnnotated } from "../../src/cre/specs/item.overrides";
import { effectSpecAnnotated } from "../../src/ie-common/specs/effect.overrides";
import { effBodySpecAnnotated } from "../../src/eff/specs/body.overrides";
import { CORE_MODULE } from "./ie-parity-check";
import goldens from "./cre-goldens.json";

const ROOT = path.resolve(import.meta.dirname, "../../..");
const hash = (bytes: Uint8Array | string) => createHash("sha256").update(bytes).digest("hex");
let core: Core;
describe("CRE golden parity", () => {
    beforeAll(async () => {
        core = await instantiateCore(fs.readFileSync(CORE_MODULE));
    });
    test("covers each repository fixture and both effect versions", () => {
        const directory = "crates/formats-ie/tests/fixtures";
        expect(goldens.filter((g) => g.file.startsWith(directory)).map((g) => path.basename(g.file))).toEqual(
            fs
                .readdirSync(path.join(ROOT, directory))
                .filter((name) => name.endsWith(".cre"))
                .sort(),
        );
        expect(new Set(goldens.map((g) => g.effectKind))).toEqual(new Set(["v1", "v2"]));
    });
    test.for(goldens)("$file", (golden, context) => {
        context.skip(!fs.existsSync(path.join(ROOT, golden.file)));
        const bytes = fs.readFileSync(path.join(ROOT, golden.file));
        expect(hash(bytes)).toBe(golden.inputSha256);
        const opened = core.open(bytes, "cre");
        if (!opened.ok) throw new Error(JSON.stringify(opened.diagnostics));
        const doc = opened.value;
        try {
            const counts = doc.layout().sections.map((s) => (s.state === "readable" ? s.count : -1));
            expect(counts).toEqual(golden.counts);
            const specs = [
                creHeaderSpecAnnotated,
                creKnownSpellSpecAnnotated,
                creSpellMemInfoSpecAnnotated,
                creMemorizedSpellSpecAnnotated,
                golden.effectKind === "v1" ? effectSpecAnnotated : effBodySpecAnnotated,
                creItemSpecAnnotated,
                { value: {} },
            ];
            const values = counts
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
            expect(values.length).toBe(golden.fields);
            expect(hash(JSON.stringify(values))).toBe(golden.valuesSha256);
            const written = doc.write();
            if (!written.ok) throw new Error(JSON.stringify(written.diagnostics));
            expect(hash(written.value)).toBe(golden.writtenSha256);
        } finally {
            doc.free();
        }
    });
});
