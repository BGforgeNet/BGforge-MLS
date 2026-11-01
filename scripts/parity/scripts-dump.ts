/**
 * Writes the oracle side of the DLG and BCS parity check between the TypeScript codecs and `crates/scripts-ie`:
 * every dialog and script of an install with what the TypeScript side makes of it, the install's IDS tables, and
 * every `.baf` under a directory with its TypeScript compile. `fgbin scripts parity <dir>` recomputes each output in
 * Rust and compares.
 *
 * Usage: pnpm exec tsx scripts/parity/scripts-dump.ts <game> <out> [--baf <dir>]
 *   <out>/ids/<NAME>.ids                 the install's IDS tables
 *   <out>/dlg/<RES>.dlg, .build          a dialog, and buildDlg(toDlgBuildInput(bytes)) or a .refused message
 *   <out>/bcs/<RES>.bcs, .write, .baf, .compiled
 *                                        a script; writeBcs(readBcs()); decompileBcs(); compileBaf() of that text
 *   <out>/baf/<N>.baf, .compiled         an external source and its compile (or .refused)
 */

import fs from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";
import { openGame } from "../../binary/src/archive/game";
import { resourceTypeCode } from "../../binary/src/archive/resource-type";
import { buildDlg, toDlgBuildInput } from "../../binary/src/dlg/index";
import { compileBaf, decompileBcs, readBcs, writeBcs } from "../../compilers/bcs/src/index";
import { scriptContextFor } from "./normalize";

const { values, positionals } = parseArgs({ allowPositionals: true, options: { baf: { type: "string" } } });
const [gameDir, outDir] = positionals;
if (gameDir === undefined || outDir === undefined) throw new Error("usage: scripts-dump.ts <game> <out> [--baf <dir>]");

const type = (ext: string): number => {
    const code = resourceTypeCode(ext);
    if (code === undefined) throw new Error(`no resource type ${ext}`);
    return code;
};
const message = (error: unknown) => (error instanceof Error ? error.message : String(error));
const latin1 = (bytes: Uint8Array) => Buffer.from(bytes).toString("latin1");

const game = openGame(gameDir, { mode: "weidu" });
const ctx = await scriptContextFor(game);
for (const sub of ["ids", "dlg", "bcs", "baf"]) fs.mkdirSync(path.join(outDir, sub), { recursive: true });
const counts: Record<string, number> = {};
const bump = (key: string) => (counts[key] = (counts[key] ?? 0) + 1);

const names = (ext: string) =>
    [
        ...new Set(
            game
                .list()
                .filter((r) => r.type === type(ext) && game.canRead(r.resref, r.type))
                .map((r) => r.resref),
        ),
    ].sort();

for (const resref of names("ids")) {
    fs.writeFileSync(path.join(outDir, "ids", `${resref}.ids`), game.read(resref, type("ids")));
    bump("ids");
}

for (const resref of names("dlg")) {
    const bytes = game.read(resref, type("dlg"));
    const base = path.join(outDir, "dlg", resref);
    fs.writeFileSync(`${base}.dlg`, bytes);
    try {
        fs.writeFileSync(`${base}.build`, buildDlg(toDlgBuildInput(bytes)));
        bump("dlg");
    } catch (error) {
        fs.writeFileSync(`${base}.refused`, message(error));
        bump("dlgRefused");
    }
}

for (const resref of names("bcs")) {
    const bytes = game.read(resref, type("bcs"));
    const base = path.join(outDir, "bcs", resref);
    fs.writeFileSync(`${base}.bcs`, bytes);
    let text: string;
    try {
        const script = readBcs(latin1(bytes));
        fs.writeFileSync(`${base}.write`, writeBcs(script), "latin1");
        text = decompileBcs(script, ctx.symbols, ctx.engine);
        fs.writeFileSync(`${base}.baf`, text, "latin1");
        bump("bcs");
    } catch (error) {
        fs.writeFileSync(`${base}.refused`, message(error));
        bump("bcsRefused");
        continue;
    }
    try {
        fs.writeFileSync(
            `${base}.compiled`,
            writeBcs(compileBaf(ctx.parser, text, ctx.compileSymbols, ctx.engine)),
            "latin1",
        );
        bump("bcsCompiled");
    } catch (error) {
        fs.writeFileSync(`${base}.compile-refused`, message(error));
        bump("bcsCompileRefused");
    }
}

if (values.baf !== undefined) {
    const sources: string[] = [];
    const walk = (dir: string) => {
        for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
            const full = path.join(dir, entry.name);
            if (entry.isDirectory()) walk(full);
            else if (entry.name.toLowerCase().endsWith(".baf")) sources.push(full);
        }
    };
    walk(values.baf);
    sources.sort();
    sources.forEach((source, i) => {
        const base = path.join(outDir, "baf", String(i).padStart(4, "0"));
        const bytes = fs.readFileSync(source);
        fs.writeFileSync(`${base}.baf`, bytes);
        fs.writeFileSync(`${base}.source`, path.relative(values.baf ?? "", source));
        try {
            fs.writeFileSync(
                `${base}.compiled`,
                writeBcs(compileBaf(ctx.parser, latin1(bytes), ctx.compileSymbols, ctx.engine)),
                "latin1",
            );
            bump("baf");
        } catch (error) {
            fs.writeFileSync(`${base}.refused`, message(error));
            bump("bafRefused");
        }
    });
}

console.log(JSON.stringify({ engine: ctx.engine, ...counts }));
