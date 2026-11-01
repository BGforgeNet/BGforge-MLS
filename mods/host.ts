/**
 * What a mod gets beside the core's typed documents: the component it runs as, the install's files read as WeiDU
 * reads them, and the text passes over dialogs and scripts (the core has no DLG or BCS codec yet). Every pass reads
 * the resource's current bytes, which are the staged ones once the mod staged it, re-reads its output with the
 * format's own reader, and stages only when something was replaced.
 */

import fs from "node:fs";
import path from "node:path";
import { Language, Parser } from "web-tree-sitter";
import { openGame } from "../binary/src/archive/game";
import { resourceTypeCode } from "../binary/src/archive/resource-type";
import { buildDlg, readDlg, toDlgBuildInput } from "../binary/src/dlg";
import {
    type BcsCompileSymbols,
    type BcsEngine,
    type BcsSymbols,
    bcsEngineForScriptStyle,
    compileBaf,
    compileSymbolsFrom,
    decompileBcs,
    readBcs,
    writeBcs,
} from "../compilers/bcs/src/index";
import type { Game } from "../crates/core-node/ts/generated.ts";

const PARSERS = path.resolve(import.meta.dirname, "../shared/parsers");

interface Scripts {
    readonly parser: Parser;
    readonly symbols: BcsSymbols;
    readonly compileSymbols: BcsCompileSymbols;
    readonly engine: BcsEngine;
}

const latin1 = (bytes: Uint8Array) => Buffer.from(bytes).toString("latin1");
const latin1Bytes = (text: string) => new Uint8Array(Buffer.from(text, "latin1"));

/** ASCII-only lower case of one-byte text, the folding `Str`'s case-insensitive matching does. */
function asciiLower(text: string): string {
    const bytes = Buffer.from(text, "latin1");
    for (let i = 0; i < bytes.length; i++) {
        const b = bytes[i] as number;
        if (b >= 0x41 && b <= 0x5a) bytes[i] = b + 0x20;
    }
    return bytes.toString("latin1");
}

/** Whether one-byte text holds any of `needles`, ASCII case folded. */
function containsAny(bytes: Uint8Array, needles: readonly string[]): boolean {
    const folded = asciiLower(latin1(bytes));
    return needles.some((needle) => folded.includes(asciiLower(needle)));
}

/** The case-folded literal search `Str.regexp_string_case_fold` makes, over one-byte text. */
function indexOfFolded(text: string, needle: string, from: number): number {
    return asciiLower(text).indexOf(asciiLower(needle), from);
}

export class ModHost {
    readonly game: Game;
    readonly gameDir: string;
    /** The WeiDU component number the mod runs as. */
    readonly component: number;
    private readonly parser: Parser;
    private scriptTables: Scripts | undefined;

    private constructor(game: Game, gameDir: string, component: number, parser: Parser) {
        this.game = game;
        this.gameDir = gameDir;
        this.component = component;
        this.parser = parser;
    }

    /** Loads the BAF parser; the install's script tables load on the first script pass. */
    static async open(game: Game, gameDir: string, component: number): Promise<ModHost> {
        await Parser.init({ wasmBinary: fs.readFileSync(path.join(PARSERS, "web-tree-sitter.wasm")) });
        const parser = new Parser();
        parser.setLanguage(await Language.load(path.join(PARSERS, "tree-sitter-baf.wasm")));
        return new ModHost(game, path.resolve(gameDir), component, parser);
    }

    /** A file under the game directory (a mod's own data, relative to it, as WeiDU's paths are), as one-byte text. */
    readText(relative: string): string {
        return fs.readFileSync(path.join(this.gameDir, relative), "latin1");
    }

    /**
     * WeiDU's `FILE_EXISTS_IN_GAME ~<name>.<ext>~`: a resource of a known type through the core; any other file
     * only as a loose file in `override`, the one place WeiDU looks for it.
     */
    fileExistsInGame(file: string): boolean {
        const dot = file.lastIndexOf(".");
        const ext = file.slice(dot + 1);
        if (dot > 0 && resourceTypeCode(ext) !== undefined) return this.game.exists(file.slice(0, dot), ext);
        const override = path.join(this.gameDir, "override");
        return fs.existsSync(override) && fs.readdirSync(override).some((f) => f.toLowerCase() === file.toLowerCase());
    }

    /** A dialog's action texts, by action index. */
    dialogActions(resref: string): readonly string[] {
        return readDlg(this.game.read(resref, "dlg")).actions;
    }

    /**
     * Rewrites a dialog's action texts through `patch` and stages the dialog when one changed; returns how many
     * changed. `mustContain`, when given, lists strings one of which every change needs in the dialog's bytes
     * (case-folded): a dialog holding none is not parsed. Sound because the action texts are stored as written.
     */
    patchDialogActions(resref: string, patch: (action: string) => string, mustContain?: readonly string[]): number {
        const bytes = this.game.read(resref, "dlg");
        if (mustContain !== undefined && !containsAny(bytes, mustContain)) return 0;
        const input = toDlgBuildInput(bytes);
        let changed = 0;
        const actions = input.actions.map((action) => {
            const next = patch(action);
            if (next !== action) changed++;
            return next;
        });
        if (changed === 0) return 0;
        const out = buildDlg({ ...input, actions });
        readDlg(out);
        this.game.stageBytes(resref, "dlg", out);
        return changed;
    }

    private scripts(): Scripts {
        if (this.scriptTables === undefined) {
            // The script tables (IDS) and the engine's script style through the archive layer the editor and the
            // comparer resolve them with, so a script decompiles here as it does there.
            const archive = openGame(this.gameDir, { mode: "weidu" });
            this.scriptTables = {
                parser: this.parser,
                symbols: {
                    trigger: (id) => archive.idsAll("TRIGGER")?.get(id) ?? [],
                    action: (id) => archive.idsAll("ACTION")?.get(id) ?? [],
                    ids: (table) => archive.ids(table),
                },
                compileSymbols: compileSymbolsFrom(archive),
                engine: bcsEngineForScriptStyle(archive.identity.scriptStyle),
            };
        }
        return this.scriptTables;
    }

    /** A script decompiled to BAF text. */
    scriptText(resref: string): string {
        const s = this.scripts();
        return decompileBcs(readBcs(latin1(this.game.read(resref, "bcs"))), s.symbols, s.engine);
    }

    /**
     * Decompiles a script, rewrites the text through `patch`, and compiles and stages it when the text changed;
     * returns whether it did. `mustContain`, when given, lists strings one of which every change needs in the
     * compiled bytes (case-folded): a script holding none is not decompiled. Sound for a string argument, which the
     * decompiler prints as the script stores it.
     */
    patchScriptText(resref: string, patch: (text: string) => string, mustContain?: readonly string[]): boolean {
        const bytes = this.game.read(resref, "bcs");
        if (mustContain !== undefined && !containsAny(bytes, mustContain)) return false;
        const s = this.scripts();
        const text = decompileBcs(readBcs(latin1(bytes)), s.symbols, s.engine);
        const next = patch(text);
        if (next === text) return false;
        const out = writeBcs(compileBaf(s.parser, next, s.compileSymbols, s.engine));
        readBcs(out);
        this.game.stageBytes(resref, "bcs", latin1Bytes(out));
        return true;
    }

    /**
     * WeiDU's `REPLACE_BCS_BLOCK CASE_INSENSITIVE`: `oldBaf` and `newBaf` compiled, and every occurrence of the old
     * block's bytes in the script replaced by the new block's, case-folded. Returns false, staging nothing, when
     * the old block is absent (the caller's `ON_MISMATCH`). An empty new block removes the old one with its line
     * end; WeiDU leaves that line end, a blank line in the script.
     */
    replaceScriptBlock(resref: string, oldBaf: string, newBaf: string): boolean {
        const s = this.scripts();
        const body = (baf: string) => {
            const text = writeBcs(compileBaf(s.parser, baf, s.compileSymbols, s.engine));
            // Between the opening `SC` line and the closing one, without the line end before `SC`, as WeiDU cuts it.
            return text.slice(text.indexOf("\n") + 1, text.lastIndexOf("S") - 1);
        };
        const find = body(oldBaf);
        const replace = body(newBaf);
        if (find === "") throw new Error(`${resref}.bcs: the block to replace compiles to nothing`);
        const original = latin1(this.game.read(resref, "bcs"));
        let out = "";
        let from = 0;
        for (let at = indexOfFolded(original, find, 0); at !== -1; at = indexOfFolded(original, find, from)) {
            out += original.slice(from, at) + replace;
            from = at + find.length;
            if (replace === "" && original[from] === "\n") from++;
        }
        if (from === 0) return false;
        out += original.slice(from);
        readBcs(out);
        this.game.stageBytes(resref, "bcs", latin1Bytes(out));
        return true;
    }
}
