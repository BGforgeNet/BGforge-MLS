/** All stored copies, compared with independent result digests and the unified WeiDU token-row rule. */
import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";
import { defaultCore } from "@bgforge/binary/core";
import { CELL_2DA_COL_TYPES } from "../../src/shared/semantic-tokens";
import { externalTextResources, installedTextResources, type TextResourceInput } from "../shared/text-resource-corpus";

const ROOT = path.resolve(import.meta.dirname, "../../..");
const GAME = process.env.BGFORGE_IE_GAME;
const GOLDENS = JSON.parse(
    fs.readFileSync(path.join(ROOT, "server/test/fixtures/core/two-da-parity.json"), "utf8"),
) as {
    cases: Record<string, { table: string; names: string; format: string; tokens: string; installer: string[] }>;
};
const digest = (value: string | Uint8Array): string => createHash("sha256").update(value).digest("hex");
const hash = (value: unknown): string => digest(JSON.stringify(value));

function sweep(inputs: Iterable<TextResourceInput>): void {
    const counts: Record<string, number> = {};
    for (const input of inputs) {
        const expected = GOLDENS.cases[digest(input.bytes)];
        expect(expected, `Missing independent result for ${input.name}`).toBeDefined();
        const core = defaultCore();
        const archive = core.textRead(input.bytes, { format: "2da", profile: "archive" });
        const text = Buffer.from(input.bytes).toString("utf8");
        const editor = core.textRead(text, { format: "2da", profile: "editor" });
        const formatted = core.textFormat(text, { format: "2da", profile: "editor" });
        const tokens = [];
        for (const row of editor.tokens) {
            for (let i = 2; i < row.length; i += 2)
                tokens.push({
                    line: row[0],
                    startChar: row[i],
                    length: row[i + 1],
                    tokenType: CELL_2DA_COL_TYPES[(row[1]! + (i - 2) / 2) % 6],
                    tokenModifiers: 0,
                });
        }
        const format = formatted.warning
            ? { text: formatted.text, warning: formatted.warning }
            : { text: formatted.text };
        expect(
            {
                table: hash({ columns: archive.columns, rows: archive.rows }),
                names: hash(archive.rows.map((row, index) => [index, row.name])),
                format: hash(format),
                tokens: hash(tokens),
                installer: [0, 1, 2, 3].map((minColumns) =>
                    hash(core.textRead(text, { format: "2da", profile: "installer", minColumns }).entries),
                ),
            },
            input.name,
        ).toEqual(expected);
        counts[input.category] = (counts[input.category] ?? 0) + 1;
    }
    expect(Object.values(counts).reduce((sum, count) => sum + count, 0)).toBeGreaterThan(0);
    console.log(
        `2DA parity: ${JSON.stringify(counts)}; archive, formatter, semantic and installer views; zero one-sided refusals`,
    );
}

describe.skipIf(!GAME)("2DA core parity across an install", () => {
    it("matches every effective, archived and loose table", () => sweep(installedTextResources(GAME!, "2da")), 120_000);
});
const external = [...externalTextResources(path.join(ROOT, "external"), "2da")];
describe.skipIf(external.length === 0)("2DA core parity across external files", () => {
    it("matches every external table", () => sweep(external), 120_000);
});
