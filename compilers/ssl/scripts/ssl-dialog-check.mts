/**
 * Sweeps SSL scripts for dialog options added without a reply (`src/dialog-check.ts`).
 *
 *   pnpm exec tsx compilers/ssl/scripts/ssl-dialog-check.mts <dir|file>... [-I<dir>]... [--exhaustive-chains]
 *
 * Prints one tab-separated line per finding: file, line, procedure, kind, call, message id. The line is
 * located in the source by the procedure and the message id, since the lowered program keeps no
 * positions; `?` where that search finds nothing. Scripts that do not preprocess or lower are listed
 * on stderr with the first problem.
 */

import * as fs from "node:fs";
import * as path from "node:path";
import { Language, Parser } from "web-tree-sitter";
import { checkDialogReplies, type DialogFinding } from "../src/dialog-check.ts";
import { lowerProgram } from "../src/lower.ts";
import { preprocess } from "../src/preprocess.ts";

// The shared repo-root helper reads `__dirname`, which an ES module lacks (as in `ssl-verdicts.mts`).
const REPO_ROOT = path.resolve(import.meta.dirname, "..", "..", "..");
const WASM_DIR = path.join(REPO_ROOT, "server/out");

function sslFiles(root: string): string[] {
    if (fs.statSync(root).isFile()) return [root];
    return fs
        .readdirSync(root, { recursive: true, withFileTypes: true })
        .filter((e) => e.isFile() && e.name.toLowerCase().endsWith(".ssl"))
        .map((e) => path.join(e.parentPath, e.name))
        .sort();
}

/** The source line of a finding: the first line in its procedure's body naming the message id. */
function locate(source: string[], finding: DialogFinding): string {
    const start = source.findIndex((l) =>
        new RegExp(`^\\s*procedure\\s+${finding.procedure}\\b(?!\\s*;)`, "i").test(l),
    );
    if (start === -1) return "?";
    if (finding.messageId === undefined) return String(start + 1);
    const id = new RegExp(`[(,]\\s*${finding.messageId}\\s*[,)]`);
    for (let i = start + 1; i < source.length; i++) {
        if (/^\s*procedure\s/i.test(source[i]!)) break;
        if (id.test(source[i]!)) return String(i + 1);
    }
    return "?";
}

async function main(): Promise<void> {
    const args = process.argv.slice(2);
    const includeDirs = args.filter((a) => a.startsWith("-I")).map((a) => a.slice(2));
    const exhaustiveChains = args.includes("--exhaustive-chains");
    const roots = args.filter((a) => !a.startsWith("-"));
    if (roots.length === 0) throw new Error("usage: ssl-dialog-check.mts <dir|file>... [-I<dir>]...");

    await Parser.init({ wasmBinary: fs.readFileSync(path.join(WASM_DIR, "web-tree-sitter.wasm")) });
    const parser = new Parser();
    parser.setLanguage(await Language.load(path.join(WASM_DIR, "tree-sitter-ssl.wasm")));

    let scripts = 0;
    let failed = 0;
    let findings = 0;
    for (const root of roots) {
        for (const file of sslFiles(root)) {
            scripts++;
            let found: DialogFinding[];
            try {
                const tree = parser.parse(preprocess(file, { includeDirs }));
                if (tree === null) throw new Error("parser returned no tree");
                try {
                    found = checkDialogReplies(lowerProgram(tree), { exhaustiveChains });
                } finally {
                    tree.delete();
                }
            } catch (error) {
                failed++;
                const message = error instanceof Error ? error.message : String(error);
                process.stderr.write(`SKIP\t${file}\t${message.split("\n")[0]}\n`);
                continue;
            }
            const source = fs.readFileSync(file, "latin1").split(/\r?\n/);
            for (const f of found) {
                findings++;
                process.stdout.write(
                    [file, locate(source, f), f.procedure, f.kind, f.call, f.messageId ?? "?"].join("\t") + "\n",
                );
            }
        }
    }
    process.stderr.write(`scripts ${scripts}, not lowered ${failed}, findings ${findings}\n`);
}

await main();
