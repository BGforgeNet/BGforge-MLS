/**
 * Sweeps SSL scripts for the compiler's named checks (`src/checks.ts`), through the same pipeline the CLI
 * compiles with, so `bgforge-ignore` comments apply and positions are the source's.
 *
 *   pnpm ssl-checks <dir|file>... [-I<dir>]...
 *
 * Prints one tab-separated line per finding: file, line, check. Directive problems print with `-` for the
 * check. Scripts that do not compile are listed on stderr with their first problem; the last stderr line
 * counts scripts, failures and findings. Exits 1 when any finding or directive problem was printed.
 */

import * as fs from "node:fs";
import * as path from "node:path";
import { Language, Parser } from "web-tree-sitter";
import { buildProgram, toSourceError, toSourceOptions } from "../src/compile.ts";
import { problemsOf } from "../src/problems.ts";
import { preprocessWithOrigins } from "../src/preprocess.ts";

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

async function main(): Promise<boolean> {
    const args = process.argv.slice(2);
    const includeDirs = args.filter((a) => a.startsWith("-I")).map((a) => a.slice(2));
    const roots = args.filter((a) => !a.startsWith("-"));
    if (roots.length === 0) throw new Error("usage: ssl-checks <dir|file>... [-I<dir>]...");

    await Parser.init({ wasmBinary: fs.readFileSync(path.join(WASM_DIR, "web-tree-sitter.wasm")) });
    const parser = new Parser();
    parser.setLanguage(await Language.load(path.join(WASM_DIR, "tree-sitter-ssl.wasm")));

    let scripts = 0;
    let failed = 0;
    let findings = 0;
    for (const root of roots) {
        for (const file of sslFiles(root)) {
            scripts++;
            const lines: string[] = [];
            try {
                const source = preprocessWithOrigins(file, { includeDirs });
                const options = toSourceOptions(
                    {
                        // Only the named checks and the directives' own problems: the rest are the compiler's
                        // general warnings, which this sweep is not about.
                        onWarning: (w) => {
                            if (w.check === undefined && !w.message.startsWith("bgforge-ignore")) return;
                            lines.push([w.file ?? file, w.line, w.check ?? "-"].join("\t"));
                        },
                    },
                    source,
                    file,
                );
                try {
                    buildProgram(parser, source.text, options);
                } catch (error) {
                    throw toSourceError(error, source, file);
                }
            } catch (error) {
                failed++;
                process.stderr.write(`SKIP\t${file}\t${problemsOf(error)[0]?.message ?? ""}\n`);
                continue;
            }
            findings += lines.length;
            for (const line of lines) process.stdout.write(`${line}\n`);
        }
    }
    process.stderr.write(`scripts ${scripts}, not compiled ${failed}, findings ${findings}\n`);
    return findings === 0;
}

process.exitCode = (await main()) ? 0 : 1;
