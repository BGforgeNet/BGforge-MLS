/** Field, write and operation parity while both creature codecs are present. */
import fs from "node:fs";
import path from "node:path";
import { beforeAll, describe, expect, test } from "vitest";
import { instantiateCore, type Core } from "../../src/core/index";
import { CORE_MODULE } from "./ie-parity-check";
import { checkCre, creSummary, emptyCreTally } from "./cre-parity-check";

const ROOT = path.resolve(import.meta.dirname, "../../..");
function files(root: string): string[] {
    if (!fs.existsSync(root)) return [];
    return fs
        .readdirSync(root, { withFileTypes: true })
        .flatMap((entry) => {
            const full = path.join(root, entry.name);
            return entry.isDirectory() ? files(full) : entry.name.toLowerCase().endsWith(".cre") ? [full] : [];
        })
        .sort();
}
let core: Core;
describe("CRE codec parity", () => {
    beforeAll(async () => {
        core = await instantiateCore(fs.readFileSync(CORE_MODULE));
    });
    test.each(["crates/formats-ie/tests/fixtures", "external/infinity-engine"])(
        "all creatures in %s",
        (directory) => {
            const tally = emptyCreTally();
            for (const file of files(path.join(ROOT, directory)))
                checkCre(core, path.relative(ROOT, file), fs.readFileSync(file), tally);
            process.stdout.write(`CRE parity: ${creSummary(tally)}\n`);
            expect(tally.failures.length, tally.failures.slice(0, 5).join("\n")).toBe(0);
            expect(tally.writes).toBe(tally.tsOpened);
        },
        600_000,
    );
});
