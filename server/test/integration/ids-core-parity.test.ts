/** Installed and external IDS views pinned to independent, pre-cutover result digests. */
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { externalTextResources, installedTextResources, type TextResourceInput } from "../shared/text-resource-corpus";

const ROOT = path.resolve(import.meta.dirname, "../../..");
const GAME = process.env.BGFORGE_IE_GAME;
const CAPTURE = process.env.BGFORGE_IDS_CORPUS_OUTPUT;
if (CAPTURE) {
    if (!path.isAbsolute(CAPTURE)) throw new Error("BGFORGE_IDS_CORPUS_OUTPUT must be absolute");
    fs.writeFileSync(CAPTURE, new Uint8Array(), { flag: "wx" });
}
const GOLDENS = JSON.parse(fs.readFileSync(path.join(ROOT, "server/test/fixtures/core/ids-parity.json"), "utf8")) as {
    cases: Record<string, { last: string; aliases: string; animation: string }>;
};
const digest = (input: string | Uint8Array): string => createHash("sha256").update(input).digest("hex");

function sweep(inputs: Iterable<TextResourceInput>): void {
    const counts: Record<string, number> = {};
    for (const input of inputs) {
        const expected = GOLDENS.cases[digest(input.bytes)];
        expect(expected, `Missing independent result for ${input.name}`).toBeDefined();
        const archive = defaultCore().textRead(input.bytes, { format: "ids", profile: "archive" });
        const animation = defaultCore().textRead(input.bytes, { format: "ids", profile: "animation" });
        const aliases = new Map<number, string[]>();
        const entries = archive.values.map((value, i) => [value, archive.names[i]!] as const);
        expect(archive.values.length).toBe(archive.names.length);
        expect(animation.values.length).toBe(animation.names.length);
        for (const [value, name] of entries) {
            const previous = aliases.get(value);
            if (previous) previous.push(name);
            else aliases.set(value, [name]);
        }
        expect(
            {
                last: digest(JSON.stringify([...new Map(entries)])),
                aliases: digest(JSON.stringify([...aliases])),
                animation: digest(JSON.stringify(animation.values.map((value, i) => [value, animation.names[i]]))),
            },
            input.name,
        ).toEqual(expected);
        if (CAPTURE) {
            const name = Buffer.from(`${input.category}/${input.name}`);
            const header = Buffer.alloc(8);
            header.writeUInt32LE(name.length);
            header.writeUInt32LE(input.bytes.length, 4);
            fs.appendFileSync(CAPTURE, Buffer.concat([header, name, input.bytes]));
        }
        counts[input.category] = (counts[input.category] ?? 0) + 1;
    }
    expect(Object.values(counts).reduce((sum, count) => sum + count, 0)).toBeGreaterThan(0);
    console.log(`IDS parity: ${JSON.stringify(counts)}; three views; zero one-sided refusals`);
}

describe.skipIf(!GAME)("IDS core parity across an install", () => {
    it("matches every effective, archived and loose table", () => {
        sweep(installedTextResources(GAME!, "ids"));
    }, 120_000);
});

const external = [...externalTextResources(path.join(ROOT, "external"), "ids")];
describe.skipIf(external.length === 0)("IDS core parity across external files", () => {
    it("matches every loose external table", () => sweep(external));
});
