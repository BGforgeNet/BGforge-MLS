/** Core-only creature open, stable-write and validator invariants over the local corpus. */
import fs from "node:fs";
import path from "node:path";
import { beforeAll, describe, expect, test } from "vitest";
import { instantiateCore, type Core } from "../../src/core/index";
import { CORE_MODULE, createIeInvariants, emptyTally, formatTally } from "./ie-parity-check";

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
describe("CRE core invariants", () => {
    beforeAll(async () => {
        core = await instantiateCore(fs.readFileSync(CORE_MODULE));
    });
    test.each(["crates/formats-ie/tests/fixtures", "external/infinity-engine"])(
        "all creatures in %s",
        (directory) => {
            const tally = emptyTally();
            const invariants = createIeInvariants(core, "cre");
            for (const file of files(path.join(ROOT, directory)))
                invariants.check(path.relative(ROOT, file), fs.readFileSync(file), tally, new Map());
            process.stdout.write(`${formatTally("CRE", directory, tally)}\n`);
            expect(tally.failures.length, tally.failures.slice(0, 5).join("\n")).toBe(0);
            expect(tally.files).toBeGreaterThan(0);
            expect(tally.refused).toBe(0);
            expect(tally.writesCompared).toBe(tally.opened);
        },
        600_000,
    );
});
