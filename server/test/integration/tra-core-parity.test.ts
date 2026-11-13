import { appendFileSync, readFileSync } from "node:fs";
import path from "node:path";
import * as fg from "fast-glob";
import { beforeAll, describe, expect, it } from "vitest";
import {
    defaultCore,
    readTraFile,
    readTraEntries,
    formatTraText,
    rewriteTraEntries,
    appendTraEntries,
    updateTraEntries,
    readInstallerTra,
} from "@bgforge/binary/core";
import { parseEntries, projectEntries } from "../../src/translation/entries";
import { readTraFile as oldRead } from "../tra-oracles/entries";
import { formatTra as oldFormat } from "../tra-oracles/format";
import { rewriteTraEntries as oldRewrite, appendTraEntries as oldAppend } from "../tra-oracles/edit";
import { readTra as oldInstaller } from "../tra-oracles/installer";
import { compareTra as oldCompare } from "../tra-oracles/compare";
import { stripCommentsTra, validateFormatting } from "../../../format/src/format-utils";
import { decodeFileBytes } from "../../src/translation/encoding";
import * as grammar from "@bgforge/shared/parsers/weidu-tra";
import { IE_FIXTURES } from "./test-helpers";

function outcome<T>(body: () => T): { value: T } | { error: string } {
    try {
        return { value: body() };
    } catch (error) {
        return { error: error instanceof Error ? error.message : String(error) };
    }
}

type Refusals = Record<
    "formatter" | "cliGuard" | "installer" | "rewrite" | "append" | "update",
    { ts: number; core: number }
>;
const refusalKinds: readonly (keyof Refusals)[] = ["formatter", "cliGuard", "installer", "rewrite", "append", "update"];
const oldNormalizer = Object.assign((text: string) => oldCompare(text).code, {
    omitted: (text: string) => oldCompare(text).comments,
});

function compare(text: string): Refusals {
    expect(readTraFile(text)).toEqual(oldRead(text));
    expect(projectEntries(text, readTraEntries(text))).toEqual(projectEntries(text, oldRead(text).entries));
    expect(parseEntries(text, "tra")).toEqual(projectEntries(text, oldRead(text).entries));
    const formatted = formatTraText(text),
        oldFormatted = oldFormat(text);
    expect(formatted).toEqual(oldFormatted);
    const expectedComparison = oldCompare(text);
    expect(stripCommentsTra(text)).toBe(expectedComparison.code);
    expect(stripCommentsTra.omitted!(text)).toEqual(expectedComparison.comments);
    const formattedComparison = oldCompare(oldFormatted.text);
    expect(stripCommentsTra(formatted.text)).toBe(formattedComparison.code);
    expect(stripCommentsTra.omitted!(formatted.text)).toEqual(formattedComparison.comments);
    const cliGuard = validateFormatting(text, formatted.text, stripCommentsTra);
    const oldGuard = validateFormatting(text, oldFormatted.text, oldNormalizer);
    expect(cliGuard).toEqual(oldGuard);
    const installer = outcome(() => [...readInstallerTra(text)]),
        oldInstall = outcome(() => [...oldInstaller(text)]);
    expect(installer).toEqual(oldInstall);
    const old = oldRead(text);
    const existing = old.entries[0]?.key ?? "1";
    const keys = new Set(old.entries.map((e) => e.key));
    let fresh = 900000000;
    while (keys.has(String(fresh))) fresh++;
    const messages = { [existing]: 'changed~"% text\uD800', [fresh]: "new\nline\uD83D\uDE00" };
    const rewrite = outcome(() => rewriteTraEntries(text, messages));
    const oldRewritten = outcome(() => oldRewrite(text, messages));
    const append = outcome(() => appendTraEntries(text, messages));
    const oldAppended = outcome(() => oldAppend(text, messages));
    const update = outcome(() => updateTraEntries(text, messages));
    const oldUpdated = outcome(() => oldAppend(oldRewrite(text, messages), messages));
    expect(rewrite).toEqual(oldRewritten);
    expect(append).toEqual(oldAppended);
    expect(update).toEqual(oldUpdated);
    return {
        formatter: { ts: Number(oldFormatted.warning !== undefined), core: Number(formatted.warning !== undefined) },
        cliGuard: { ts: Number(oldGuard !== null), core: Number(cliGuard !== null) },
        installer: { ts: Number("error" in oldInstall), core: Number("error" in installer) },
        rewrite: { ts: Number("error" in oldRewritten), core: Number("error" in rewrite) },
        append: { ts: Number("error" in oldAppended), core: Number("error" in append) },
        update: { ts: Number("error" in oldUpdated), core: Number("error" in update) },
    };
}

const probes = [
    "",
    "\uFEFF",
    "\uFEFF@1=~x~\r\n",
    "@01 = ~a~ ^ bare [M] %b% [F]\n@2 = @01\n@3 = #5\n@4 = (AT ~sym~)\n",
    '@1 = "unclosed\n@2 = ~two~\n',
    "/* unclosed\n@2 = ~two~\n",
    "@1 = ~~~~~unclosed\n@2 = ~two~\n",
    "@1 = ~a\r\nb~\r@2 = \uD800\n",
    "@1 = ~\uD800\uD83D\uDE00~ ^ %x%\n@2 = @1\n",
    "@1 = ~a~ ^\n",
    "@1 =\n@2 = ~b~\n",
    "@1 = ~a~\n@1 = ~b~\n@2 = @1\n",
    "@1 = @2\n@2 = @1\n",
    "@1 /* c */ = /* c */ ~a~ [M] ~b~ [F]\n",
    "@1 = ~a~ [S\nND]\n",
    "@1 = ~a~ [@2 = bare]\n",
    "@1 = (AT/*c*/~sym~)\n",
    "@1 = ~a~\n/* x /* y */ z */\n@2 = ~b~\n",
    "@ 1=~a~\n",
    "@-0 = ~a~\n@0 = ~b~\n",
    "@1234567890123456789012345678901234567890 = ~x~\n",
    '@1 = ~a~ // 100% "~\n',
];

describe("TRA consumer compatibility", () => {
    it.each(probes)("preserves consumer views for %j", (text) => {
        compare(text);
    });
});

describe("TRA grammar and index profiles", () => {
    beforeAll(async () => {
        await grammar.initParser();
    });
    it.each([
        "@/* number */1 = ~one~\n",
        "@\n1 = ~one~\n",
        "@1\u000B=\u000C~one~\n",
        "@1 = ~one~\u000B^\u000C~two~\n",
        "@1 = (AT\u000B~name~)\n",
        "\u000B@1 = ~one~\n",
    ])("reads grammar extras without widening the old index for %j", (text) => {
        const tree = grammar.getParser().parse(text)!;
        expect(tree.rootNode.hasError).toBe(false);
        const document = defaultCore().textRead(text, { format: "tra", profile: "document" });
        expect(document.diagnostics).toEqual([]);
        expect(document.entries).toHaveLength(1);
        const entry = tree.rootNode.namedChildren.find((node) => node.type === "entry")!;
        expect(document.entries[0]!.slice(4, 6)).toEqual([
            entry.childForFieldName("text")!.startIndex,
            entry.childForFieldName("text")!.endIndex,
        ]);
        expect(readTraFile(text)).toEqual(oldRead(text));
        tree.delete();
    });
    it.each(["@1\u00A0= ~one~\n", "@1 = (AT\u00A0~name~)\n"])("keeps non-grammar whitespace invalid for %j", (text) => {
        const tree = grammar.getParser().parse(text)!;
        expect(tree.rootNode.hasError).toBe(true);
        expect(defaultCore().textRead(text, { format: "tra", profile: "document" }).diagnostics.length).toBeGreaterThan(
            0,
        );
        tree.delete();
    });
});

const external = fg.sync("**/*.tra", { cwd: IE_FIXTURES, absolute: true, caseSensitiveMatch: false }).sort();
const installedRoot = process.env.BGFORGE_TRA_CORPUS;
const installed = installedRoot
    ? fg.sync("**/*.tra", { cwd: installedRoot, absolute: true, caseSensitiveMatch: false }).sort()
    : [];

describe.skipIf(external.length === 0 && !installedRoot)("TRA real-file parity", () => {
    beforeAll(async () => {
        await grammar.initParser();
    });
    it("compares every file through each host decoding policy and the grammar", () => {
        expect(external).toHaveLength(1892);
        expect(installed).toHaveLength(installedRoot ? 15 : 0);
        const output = process.env.BGFORGE_TRA_PARITY_REPORT;
        if (output && !path.isAbsolute(output)) throw new Error("Parity output must be absolute");
        const refusalCounts: { decoder: string; counts: Refusals }[] = ["server", "cli", "installer"].map(
            (decoder) => ({
                decoder,
                counts: {
                    formatter: { ts: 0, core: 0 },
                    cliGuard: { ts: 0, core: 0 },
                    installer: { ts: 0, core: 0 },
                    rewrite: { ts: 0, core: 0 },
                    append: { ts: 0, core: 0 },
                    update: { ts: 0, core: 0 },
                },
            }),
        );
        let bytes = 0,
            entries = 0,
            files = 0,
            grammarEntries = 0,
            views = 0;
        for (const file of [...external, ...installed]) {
            const raw = readFileSync(file);
            const server = decodeFileBytes(raw).text;
            let cli: string;
            try {
                new TextDecoder("utf-8", { fatal: true }).decode(raw);
                cli = raw.toString("utf8");
            } catch {
                cli = raw.toString("latin1");
            }
            for (const [index, text] of [server, cli, raw.toString("latin1")].entries()) {
                try {
                    const refusals = compare(text);
                    for (const key of refusalKinds) {
                        refusalCounts[index]!.counts[key].ts += refusals[key].ts;
                        refusalCounts[index]!.counts[key].core += refusals[key].core;
                    }
                } catch (error) {
                    throw new Error(`TRA parity ${path.relative(IE_FIXTURES, file)} view ${views}: ${String(error)}`, {
                        cause: error,
                    });
                }
                views++;
                entries += oldRead(text).entries.length;
            }
            const tree = grammar.getParser().parse(server)!;
            const read = defaultCore().textRead(server, { format: "tra", profile: "document" });
            expect(read.diagnostics.length === 0, `Grammar acceptance: ${file}`).toBe(!tree.rootNode.hasError);
            const byStart = new Map(read.entries.map((row, index) => [row[2], { row, detail: read.details![index]! }]));
            for (const entry of tree.rootNode.namedChildren) {
                if (entry.type !== "entry" || entry.hasError) continue;
                const result = byStart.get(entry.startIndex);
                expect(result, `${file}: entry ${entry.startIndex}`).toBeDefined();
                const value = entry.childForFieldName("text")!;
                expect(result!.row.slice(4, 6)).toEqual([value.startIndex, value.endIndex]);
                expect(result!.detail.end).toBe(entry.endIndex);
                const female = entry.childForFieldName("female_text");
                expect(result!.detail.female).toEqual(female ? [female.startIndex, female.endIndex] : null);
                expect(result!.detail.sounds).toEqual(
                    [entry.childForFieldName("sound"), entry.childForFieldName("female_sound")]
                        .filter((n) => n !== null)
                        .map((n) => [n!.startIndex, n!.endIndex]),
                );
                grammarEntries++;
            }
            tree.delete();
            files++;
            bytes += raw.length;
        }
        expect(entries).toBeGreaterThan(files);
        expect(grammarEntries).toBeGreaterThan(files);
        const summary = {
            refusalCounts,
            files,
            external: external.length,
            installed: installed.length,
            bytes,
            views,
            entries,
            grammarEntries,
            oneSidedRefusals: 0,
        };
        process.stdout.write(`TRA parity ${JSON.stringify(summary)}\n`);
        if (output) {
            appendFileSync(output, JSON.stringify(summary) + "\n");
        }
    }, 600000);
});
