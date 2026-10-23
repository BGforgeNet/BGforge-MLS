/**
 * The "same state" normalizations the install comparer applies, one rationale line each. A difference outside
 * this list is a difference. Each normalizer turns a resource's bytes into a plain value two installs can be
 * compared on.
 */

import fs from "node:fs";
import path from "node:path";
import { Language, Parser } from "web-tree-sitter";
import {
    type BcsCompileSymbols,
    type BcsEngine,
    type BcsSymbols,
    bcsEngineForScriptStyle,
    compileBaf,
    compileSymbolsFrom,
    decompileBcs,
    readBcs,
} from "../../compilers/bcs/src/index";
import type { Game } from "../../binary/src/archive/game";
import { parseKey } from "../../binary/src/archive/key";
import { parseTlk } from "../../binary/src/archive/tlk";
import { getCreCanonicalDocument } from "../../binary/src/cre/canonical-reader";
import { creParser } from "../../binary/src/cre/index";
import { creHeaderSpecAnnotated } from "../../binary/src/cre/specs/header.overrides";
import { creItemSpecAnnotated } from "../../binary/src/cre/specs/item.overrides";
import { effBodySpecAnnotated } from "../../binary/src/eff/specs/body.overrides";
import { effectSpecAnnotated } from "../../binary/src/ie-common/specs/effect.overrides";
import { readDlg } from "../../binary/src/dlg/index";
import { getItmCanonicalDocument } from "../../binary/src/itm/canonical-reader";
import { itmParser } from "../../binary/src/itm/index";
import { itmHeaderSpecAnnotated } from "../../binary/src/itm/specs/header.overrides";
import { itmAbilitySpecAnnotated } from "../../binary/src/itm/specs/ability.overrides";
import { loadAddon } from "../../crates/core-node/ts/addon.ts";

/** The normalization set, as the report prints it. */
export const NORMALIZATIONS: readonly { readonly id: string; readonly rationale: string }[] = [
    {
        id: "script-text-reprint",
        rationale:
            "DLG trigger and action text and BCS scripts compare after our compiler and decompiler re-print them " +
            "against the install's IDS: WeiDU re-emits text through its own printer (StartCutScene(x) becomes " +
            "StartCutSceneEx(x,FALSE)), and the two spellings compile to the same records.",
    },
    {
        id: "whitespace-only-text",
        rationale:
            "an empty or whitespace-only trigger or action equals none, its presence flag folded into the value: " +
            "WeiDU's re-emission drops such text and clears the flag, and the engine evaluates neither.",
    },
    {
        id: "journal-kind-without-entry",
        rationale:
            "a transition's unsolved-quest, solved-quest and journal-note flags are dropped when it has no journal " +
            "entry: they qualify the entry, WeiDU's re-emission drops them without one, and the engine reads none.",
    },
    {
        id: "dlg-by-reference",
        rationale:
            "a DLG compares as its states and the transitions each references, texts resolved through their tables: " +
            "table order and an index whose flag is clear carry no meaning.",
    },
    {
        id: "resref-case",
        rationale:
            "a resource reference (a field the spec declares a ref) compares up to its first NUL and " +
            "case-insensitively, as the engine resolves it; UA writes its replacements in lower case.",
    },
    {
        id: "derived-fields",
        rationale:
            "CRE and ITM section offsets and counts are dropped: they follow from the records and the layout, which decision 1 leaves free.",
    },
    {
        id: "cre-effect-version",
        rationale:
            "CRE effects of version 1 and 2 compare on their common fields: WeiDU's DELETE_CRE_ITEM converts v1 to " +
            "v2 when monkfist.2da exists, and ours leaves the version alone.",
    },
    {
        id: "cre-empty-mem-info",
        rationale:
            "a CRE spell-memorization record with nothing memorizable and nothing memorized is dropped: WeiDU's " +
            "FJ_CRE_VALIDITY appends the innate record a creature lacks, and an empty record holds no spell.",
    },
    {
        id: "cre-rust-canonical",
        rationale:
            "a CRE pair one file of which the TypeScript parser refuses compares as the core's canonical encodings: " +
            "the core decodes tolerantly, and two files encoding the same decode to the same document.",
    },
    {
        id: "in-place-layout",
        rationale:
            "ARE and STO compare as their header without section offsets, the sections the topology names record " +
            "by record, and every other byte in file order: both sides edit in place, and a section offset is " +
            "layout (WeiDU's DELETE_STORE_ITEM leaves the drinks offset stale).",
    },
    {
        id: "tlk-entry-list",
        rationale: "dialog.tlk compares as its entry list (strref and text).",
    },
    {
        id: "key-entry-set",
        rationale:
            "chitin.key compares as its BIF list and its entry set (name, type, BIF name, index): layout and padding carry no meaning.",
    },
];

export type Plain = string | number | boolean | null | readonly Plain[] | { readonly [key: string]: Plain };

/** The tables and engine a script text is compiled and decompiled against. */
export interface ScriptContext {
    readonly parser: Parser;
    readonly symbols: BcsSymbols;
    readonly compileSymbols: BcsCompileSymbols;
    readonly engine: BcsEngine;
}

const PARSERS = path.resolve(import.meta.dirname, "../../shared/parsers");

/**
 * The BAF parser, loaded here rather than through `shared/parsers`: that factory finds its wasm through
 * `__dirname`, which exists in its bundled and test contexts but not in an ES module run by `tsx`.
 */
async function bafParser(): Promise<Parser> {
    await Parser.init({ wasmBinary: fs.readFileSync(path.join(PARSERS, "web-tree-sitter.wasm")) });
    const parser = new Parser();
    parser.setLanguage(await Language.load(path.join(PARSERS, "tree-sitter-baf.wasm")));
    return parser;
}

/** The parser and an install's tables, one read for both directions, as the editor resolves them. */
export async function scriptContextFor(game: Game): Promise<ScriptContext> {
    return {
        parser: await bafParser(),
        symbols: {
            trigger: (id) => game.idsAll("TRIGGER")?.get(id) ?? [],
            action: (id) => game.idsAll("ACTION")?.get(id) ?? [],
            ids: (table) => game.ids(table),
        },
        compileSymbols: compileSymbolsFrom(game),
        engine: bcsEngineForScriptStyle(game.identity.scriptStyle),
    };
}

const reprinted = new Map<string, string>();

/**
 * A trigger list or action list re-printed through our compiler and decompiler, inside a one-block script whose
 * other half is fixed. Text that does not compile stays as written, marked, so two unequal spellings of it differ.
 */
function reprint(ctx: ScriptContext, kind: "trigger" | "action", text: string): string {
    if (text.trim() === "") return "";
    const key = `${kind}\0${text}`;
    const known = reprinted.get(key);
    if (known !== undefined) return known;
    const source =
        kind === "trigger"
            ? `IF\n${text}\nTHEN\nRESPONSE #100\nNoAction()\nEND\n`
            : `IF\nTrue()\nTHEN\nRESPONSE #100\n${text}\nEND\n`;
    let out: string;
    try {
        const lines = decompileBcs(compileBaf(ctx.parser, source, ctx.compileSymbols), ctx.symbols, ctx.engine)
            .split("\n")
            .map((line) => line.trim());
        // Only the half under comparison: the trigger lines between IF and THEN, or the action lines after the
        // response marker. Text that compiles to no record (a comment alone) re-prints as empty.
        const [from, to] = kind === "trigger" ? ["IF", "THEN"] : ["RESPONSE #100", "END"];
        out = lines.slice(lines.indexOf(from) + 1, lines.indexOf(to, lines.indexOf(from))).join("\n");
    } catch {
        // Not a compile error report: an uncompilable fragment is kept raw, and only an identical raw spelling
        // on the other side compares equal.
        out = `uncompiled: ${text}`;
    }
    reprinted.set(key, out);
    return out;
}

/** Re-printed text, or null for none: an absent entry and an empty or whitespace-only one are the same. */
function scriptText(ctx: ScriptContext, kind: "trigger" | "action", present: boolean, text: string | undefined): Plain {
    const out = present ? reprint(ctx, kind, text ?? "") : "";
    return out === "" ? null : out;
}

/** Flags whose meaning the trigger and action values carry; see the whitespace-only rule. */
const PRESENCE_FLAGS = new Set(["trigger", "action"]);
/** Flags that qualify a journal entry; see the journal-kind rule. */
const JOURNAL_KIND_FLAGS = new Set(["addUnsolvedQuest", "addSolvedQuest", "addJournalNote"]);

export function normalizeDlg(bytes: Uint8Array, ctx: ScriptContext): Plain {
    const dlg = readDlg(bytes);
    const transition = (index: number): Plain => {
        const t = dlg.transitions[index];
        if (t === undefined) return { missing: index };
        const flags = plain(t.flags);
        const dropped = (flag: Plain) =>
            typeof flag === "string" &&
            (PRESENCE_FLAGS.has(flag) || (!t.hasJournalEntry && JOURNAL_KIND_FLAGS.has(flag)));
        return {
            flags: Array.isArray(flags) ? flags.filter((flag: Plain) => !dropped(flag)) : flags,
            text: t.hasText ? t.text : null,
            journalText: t.hasJournalEntry ? t.journalText : null,
            trigger: scriptText(ctx, "trigger", t.hasTrigger, dlg.transitionTriggers[t.triggerIndex]),
            action: scriptText(ctx, "action", t.hasAction, dlg.actions[t.actionIndex]),
            nextDialog: t.terminatesDialog ? null : t.nextDialog.toUpperCase(),
            nextState: t.terminatesDialog ? null : t.nextState,
        };
    };
    return {
        states: dlg.states.map((s) => ({
            text: s.text,
            trigger: scriptText(ctx, "trigger", s.triggerIndex >= 0, dlg.stateTriggers[s.triggerIndex]),
            transitions: Array.from({ length: s.transitionCount }, (_, i) => transition(s.firstTransition + i)),
        })),
    };
}

/** The decompiled script as lines, so a difference names its line. */
export function normalizeBcs(bytes: Uint8Array, ctx: ScriptContext): Plain {
    return decompileBcs(readBcs(Buffer.from(bytes).toString("latin1")), ctx.symbols, ctx.engine).split("\n");
}

/** A decoded document as plain data, checked rather than asserted: a function or symbol inside it throws. */
export function plain(value: unknown): Plain {
    if (value === null || typeof value === "string" || typeof value === "number" || typeof value === "boolean") {
        return value;
    }
    if (value === undefined) return null;
    if (Array.isArray(value)) return value.map((v) => plain(v));
    if (typeof value === "object") return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, plain(v)]));
    throw new Error(`not plain data: ${typeof value}`);
}

function record(value: Plain, what: string): Readonly<Record<string, Plain>> {
    if (value === null || typeof value !== "object" || Array.isArray(value)) throw new Error(`${what} is not a record`);
    // `Array.isArray` does not narrow a readonly array out of the union; the check above has excluded it.
    return value as Readonly<Record<string, Plain>>;
}

/** Names of a spec's fields with a derived role. */
function derivedFields(spec: Readonly<Record<string, unknown>>): Set<string> {
    return new Set(
        Object.entries(spec)
            .filter(([, field]) => {
                const role = typeof field === "object" && field !== null && "role" in field ? field.role : undefined;
                return role === "derivedOffset" || role === "derivedCount";
            })
            .map(([name]) => name),
    );
}

const CRE_DERIVED = derivedFields(creHeaderSpecAnnotated);
const ITM_DERIVED = new Set([...derivedFields(itmHeaderSpecAnnotated), ...derivedFields(itmAbilitySpecAnnotated)]);

/** Names of a spec's fields declared as references to a resource. */
function resrefFields(...specs: readonly Readonly<Record<string, unknown>>[]): Set<string> {
    return new Set(
        specs.flatMap((spec) =>
            Object.entries(spec)
                .filter(([, field]) => typeof field === "object" && field !== null && "ref" in field)
                .map(([name]) => name),
        ),
    );
}

const CRE_RESREFS = resrefFields(
    creHeaderSpecAnnotated,
    creItemSpecAnnotated,
    effectSpecAnnotated,
    effBodySpecAnnotated,
);
const ITM_RESREFS = resrefFields(itmHeaderSpecAnnotated, itmAbilitySpecAnnotated, effectSpecAnnotated);

/** Every reference field at any depth up to its first NUL and in upper case; see the resref-case rule. */
function foldResrefs(value: Plain, names: ReadonlySet<string>): Plain {
    if (Array.isArray(value)) return value.map((v: Plain) => foldResrefs(v, names));
    if (value === null || typeof value !== "object") return value;
    return Object.fromEntries(
        Object.entries(value).map(([name, v]) => [
            name,
            names.has(name) && typeof v === "string" ? v.split("\0")[0]!.toUpperCase() : foldResrefs(v, names),
        ]),
    );
}

/** Every record in a value without the named fields, at any depth. */
function without(value: Plain, drop: ReadonlySet<string>): Plain {
    if (Array.isArray(value)) return value.map((v: Plain) => without(v, drop));
    if (value === null || typeof value !== "object") return value;
    return Object.fromEntries(
        Object.entries(value)
            .filter(([name]) => !drop.has(name))
            .map(([name, v]) => [name, without(v, drop)]),
    );
}

/**
 * Effect fields both CRE effect versions carry under one name. A version-1 effect is the 0x30 ITM feature block, a
 * version-2 one the EFF body; where the versions differ a record compares on these alone.
 */
const COMMON_EFFECT_FIELDS = [
    "opcode",
    "target",
    "power",
    "parameter1",
    "parameter2",
    "timing",
    "duration",
    "probability1",
    "probability2",
    "resource",
    "diceThrown",
    "diceSides",
    "savingThrowType",
    "savingThrowBonus",
];

export function normalizeCre(bytes: Uint8Array): Plain {
    const parsed = creParser.parse(bytes);
    if (parsed.errors?.length) throw new Error(`CRE parse: ${parsed.errors.join("; ")}`);
    const doc = record(plain(getCreCanonicalDocument(parsed)), "CRE document");
    const effectRecords = record(doc["effects"] ?? null, "CRE effects")["records"];
    const effects = (Array.isArray(effectRecords) ? effectRecords : []).map((effect: Plain) => {
        const fields = record(effect, "CRE effect");
        return Object.fromEntries(COMMON_EFFECT_FIELDS.map((name) => [name, fields[name] ?? null]));
    });
    // The header names the effect version; it is what the cre-effect-version rule folds.
    const header = without(doc["header"] ?? null, new Set([...CRE_DERIVED, "effStructureVersion"]));
    const memInfo = doc["spellMemInfo"];
    const spellMemInfo = (Array.isArray(memInfo) ? memInfo : []).filter((entry: Plain) => {
        const fields = record(entry, "CRE spell-memorization record");
        return !(
            fields["numMemorizable"] === 0 &&
            fields["numMemorizableEffective"] === 0 &&
            fields["memorizedSpellCount"] === 0
        );
    });
    return foldResrefs({ ...doc, header, effects, spellMemInfo }, CRE_RESREFS);
}

/** The cre-rust-canonical rule, applied to both files of a pair when the TypeScript parser refuses either. */
export function creRustCanonical(bytes: Uint8Array): Plain {
    return { rustCanonical: loadAddon().creCanonical(bytes).toString("hex") };
}

export function normalizeItm(bytes: Uint8Array): Plain {
    const parsed = itmParser.parse(bytes);
    if (parsed.errors?.length) throw new Error(`ITM parse: ${parsed.errors.join("; ")}`);
    return foldResrefs(without(plain(getItmCanonicalDocument(parsed)), ITM_DERIVED), ITM_RESREFS);
}

interface ExportedField {
    readonly name: string;
    readonly offset: number;
    readonly size: number;
    readonly kind: string;
    readonly codec?: string;
    readonly role?: string;
    readonly ref?: { readonly kind: string };
}

interface InPlaceSpec {
    readonly structs: Readonly<Record<string, { readonly size: number; readonly fields: readonly ExportedField[] }>>;
    readonly topology: {
        readonly header: string;
        readonly sections: readonly {
            readonly name: string;
            readonly struct: string;
            readonly offsetField: string;
            readonly countField: string;
        }[];
    };
}

const SPEC_DIR = path.resolve(import.meta.dirname, "../../crates/formats-ie/spec");
const inPlaceSpecs = new Map<string, InPlaceSpec>();

function inPlaceSpec(format: "are" | "sto"): InPlaceSpec {
    let spec = inPlaceSpecs.get(format);
    if (spec === undefined) {
        // The export and topology files are the core's own generated and checked inputs (spec-export.test.ts).
        const exported = JSON.parse(fs.readFileSync(path.join(SPEC_DIR, `${format}.json`), "utf8")) as Pick<
            InPlaceSpec,
            "structs"
        >;
        const topology = JSON.parse(
            fs.readFileSync(path.join(SPEC_DIR, `${format}.topology.json`), "utf8"),
        ) as InPlaceSpec["topology"];
        spec = { structs: exported.structs, topology };
        inPlaceSpecs.set(format, spec);
    }
    return spec;
}

/** An ARE or STO as the in-place-layout rule compares it. */
export function normalizeInPlace(bytes: Uint8Array, format: "are" | "sto"): Plain {
    const spec = inPlaceSpec(format);
    const buf = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const struct = (name: string) => {
        const found = spec.structs[name];
        if (found === undefined) throw new Error(`${format} export has no struct ${name}`);
        return found;
    };
    const field = (f: ExportedField, at: number): Plain => {
        const o = at + f.offset;
        if (o + f.size > buf.length) throw new Error(`${f.name} at ${o} runs past the file end ${buf.length}`);
        if (f.kind === "scalar" && f.codec !== undefined) {
            const signed = f.codec.startsWith("int");
            if (f.size === 1) return signed ? buf.readInt8(o) : buf.readUInt8(o);
            if (f.size === 2) return signed ? buf.readInt16LE(o) : buf.readUInt16LE(o);
            if (f.size === 4) return signed ? buf.readInt32LE(o) : buf.readUInt32LE(o);
        }
        if (f.kind === "chars") {
            const raw = buf.subarray(o, o + f.size);
            const end = raw.indexOf(0);
            const text = raw.subarray(0, end === -1 ? raw.length : end).toString("latin1");
            return f.ref?.kind === "resource" ? text.toUpperCase() : text;
        }
        return buf.subarray(o, o + f.size).toString("hex");
    };
    const decode = (name: string, at: number, skip: (f: ExportedField) => boolean = () => false) =>
        Object.fromEntries(
            struct(name)
                .fields.filter((f) => !skip(f))
                .map((f) => [f.name, field(f, at)]),
        );
    const headerFields = struct(spec.topology.header).fields;
    const raw = (name: string): number => {
        const f = headerFields.find((h) => h.name === name);
        if (f === undefined) throw new Error(`${format} header has no field ${name}`);
        const value = field(f, 0);
        if (typeof value !== "number") throw new Error(`${format} header field ${name} is not a number`);
        return value;
    };
    const covered: [number, number][] = [[0, struct(spec.topology.header).size]];
    const sections: Record<string, Plain> = {};
    for (const s of spec.topology.sections) {
        const size = struct(s.struct).size;
        const offset = raw(s.offsetField);
        const count = raw(s.countField);
        sections[s.name] = Array.from({ length: count }, (_, i) => decode(s.struct, offset + i * size));
        if (count > 0) covered.push([offset, offset + count * size]);
    }
    covered.sort((a, b) => a[0] - b[0]);
    let rest = "";
    let from = 0;
    for (const [start, end] of covered) {
        if (start > from) rest += buf.subarray(from, start).toString("hex");
        from = Math.max(from, end);
    }
    rest += buf.subarray(from).toString("hex");
    return { header: decode(spec.topology.header, 0, (f) => f.role === "derivedOffset"), sections, rest };
}

export function normalizeTlk(bytes: Uint8Array): Plain {
    const tlk = parseTlk(bytes, { encoding: "utf-8" });
    return Array.from({ length: tlk.count }, (_, strref) => tlk.get(strref) ?? null);
}

export function normalizeKey(bytes: Uint8Array): Plain {
    const key = parseKey(bytes);
    const entries = key.resources
        .map(
            (r) => `${r.resref}|${r.type}|${key.bifs[r.bifIndex]?.name ?? r.bifIndex}|${r.fileIndex}|${r.tilesetIndex}`,
        )
        .sort();
    return { bifs: key.bifs.map((b) => b.name), entries };
}
