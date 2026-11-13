/**
 * The parity check between the Rust core (the wasm module) and the TypeScript SPL codec, shared by the two tiers
 * that run it: `spl-parity.test.ts` over the repository's fixtures and the external corpus, and
 * `server/test/integration/spl-core-parity.test.ts` over every SPL of an installed game.
 *
 * Per file: who opens it (a one-sided refusal is a failure; a file the TypeScript parser fails on must open in the
 * core with an error diagnostic), the layout each side read, every field of every record, the unchanged write,
 * the structure ops, and the core's validator. Failures are collected rather than thrown, so one run names every
 * diverging file; the callers assert on the tally.
 *
 * The TypeScript side is imported by relative path, not as `@bgforge/binary`: the server's integration project
 * maps only `@bgforge/binary/archive` to source, and this module must resolve the same files from both projects.
 */
import path from "node:path";
import type { Core, CoreDoc, Diagnostic, Layout, Op, OpResult, Value } from "../../src/core/index";
import { formatAdapterRegistry, parserRegistry, type ParseResult } from "../../src/index";
import { ABILITIES_SECTION, EFFECTS_SECTION } from "../../src/ie-common/structure-ops";
import { effectSpecAnnotated } from "../../src/ie-common/specs/effect.overrides";
import { splAbilitySpecAnnotated } from "../../src/spl/specs/ability.overrides";
import { splHeaderSpecAnnotated } from "../../src/spl/specs/header.overrides";
import { codecByteLength } from "../../src/spec/codec-meta";
import { flagArrayToInt } from "../../src/spec/coded-projection";
import { isArraySpec, isCharsSpec, type FieldSpec } from "../../src/spec/types";

/** The built core module (`pnpm core:build`). */
export const CORE_MODULE = path.resolve(import.meta.dirname, "../../wasm/formats-ie.wasm");

/** The structure ops compared byte for byte with the TypeScript adapter's. */
const BYTE_OPS = [
    "remove ability 0",
    "add header effect",
    "duplicate effect 0",
    "reorder ability 0 down",
    "remove effect 0",
    "duplicate ability 0",
    "add ability effect",
    "insert effect before 0",
    "reorder effect within owner",
] as const;
/** The ability ops compared by structure only: the core gives a new ability no effects, TypeScript seeds one. */
const STRUCTURAL_OPS = ["add ability", "insert ability at 0"] as const;
type OpName = (typeof BYTE_OPS)[number] | (typeof STRUCTURAL_OPS)[number];

interface OpTally {
    /** Both sides produced a result and it was compared. */
    compared: number;
    /** The files both sides refused, by the pair of reasons, so a change in either reason shows. */
    readonly bothRefused: Map<string, string[]>;
    /** The file lacks the record the op addresses. */
    notApplicable: number;
}

export interface ParityTally {
    files: number;
    tsOpened: number;
    coreOpened: number;
    oneSidedRefusals: number;
    /** Both sides opened the file and every check below ran on it. */
    openedBoth: number;
    /** Both sides refused the bytes as not an SPL at all. */
    bothRefused: number;
    /** Files the TypeScript parser fails on that open in the core, with what the core said about them. */
    gracefulRead: number;
    readonly gracefulDiagnostics: Map<string, number>;
    fieldsCompared: number;
    writesCompared: number;
    readonly ops: Record<OpName, OpTally>;
    /** The open's diagnostics on files both sides accepted, by `severity:code`. */
    readonly openDiagnostics: Map<string, number>;
    /** The core's `validate()` findings on files both sides accepted, by `severity:code`. */
    readonly validate: Map<string, number>;
    /** Files whose validator errors an allowlist entry accepts. */
    allowlisted: number;
    readonly failures: string[];
}

export function emptyTally(): ParityTally {
    const op = (): OpTally => ({ compared: 0, bothRefused: new Map(), notApplicable: 0 });
    const ops = Object.fromEntries([...BYTE_OPS, ...STRUCTURAL_OPS].map((name) => [name, op()]));
    return {
        files: 0,
        tsOpened: 0,
        coreOpened: 0,
        oneSidedRefusals: 0,
        openedBoth: 0,
        bothRefused: 0,
        gracefulRead: 0,
        gracefulDiagnostics: new Map(),
        fieldsCompared: 0,
        writesCompared: 0,
        // Built from the two name lists above, so every OpName has its entry.
        ops: ops as Record<OpName, OpTally>,
        openDiagnostics: new Map(),
        validate: new Map(),
        allowlisted: 0,
        failures: [],
    };
}

/** Every op name with the number of files it was compared on, for a per-class floor. */
export function comparedPerOp(tally: ParityTally): Record<string, number> {
    return Object.fromEntries(Object.entries(tally.ops).map(([name, op]) => [name, op.compared]));
}

function bump(counts: Map<string, number>, key: string): void {
    counts.set(key, (counts.get(key) ?? 0) + 1);
}

/** Map entries in code-unit order of their keys, so the printed tally reads the same everywhere. */
function sorted<T>(entries: ReadonlyMap<string, T>): [string, T][] {
    return [...entries].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
}

function showCounts(counts: ReadonlyMap<string, number>): string {
    if (counts.size === 0) return "none";
    return sorted(counts)
        .map(([key, count]) => `${key}=${count}`)
        .join(", ");
}

function showRefusals(refusals: ReadonlyMap<string, readonly string[]>): string {
    const total = [...refusals.values()].reduce((sum, files) => sum + files.length, 0);
    const classes = sorted(refusals).map(([reasons, files]) => `; ${reasons}: ${files.join(", ")}`);
    return `${total}${classes.join("")}`;
}

/** The tally as the lines a run prints, so a green run still shows what it judged. */
export function formatTally(source: string, tally: ParityTally): string {
    const ops = Object.entries(tally.ops).map(
        ([name, op]) =>
            `  ${name}: compared ${op.compared}, n/a ${op.notApplicable}, refused by both ${showRefusals(op.bothRefused)}`,
    );
    return [
        `SPL parity, ${source}: ${tally.files} files, ${tally.openedBoth} opened by both, ${tally.bothRefused} refused by both, ${tally.gracefulRead} graceful reads (${showCounts(tally.gracefulDiagnostics)})`,
        `  TypeScript opened ${tally.tsOpened}, core opened ${tally.coreOpened}, core-only ${tally.gracefulRead}, core refusals where TypeScript opens ${tally.oneSidedRefusals}`,
        `  fields compared ${tally.fieldsCompared}, writes compared ${tally.writesCompared}`,
        ...ops,
        `  open diagnostics on accepted files: ${showCounts(tally.openDiagnostics)}`,
        `  validate: ${showCounts(tally.validate)}; allowlisted files ${tally.allowlisted}`,
        `  failures ${tally.failures.length}`,
    ].join("\n");
}

/** The registered TypeScript SPL codec and the adapter ops this check compares, each one present. */
interface TsCodec {
    parse(bytes: Uint8Array): ParseResult;
    serialize(parsed: ParseResult): Uint8Array;
    add(parsed: ParseResult, arrayPath: readonly string[]): Uint8Array | undefined;
    addChild(
        parsed: ParseResult,
        arrayPath: readonly string[],
        index: number,
        childSection: string,
    ): Uint8Array | undefined;
    insert(
        parsed: ParseResult,
        arrayPath: readonly string[],
        index: number,
        position: "before" | "after",
    ): Uint8Array | undefined;
    remove(parsed: ParseResult, arrayPath: readonly string[], index: number): Uint8Array | undefined;
    duplicate(parsed: ParseResult, arrayPath: readonly string[], index: number): Uint8Array | undefined;
    move(
        parsed: ParseResult,
        arrayPath: readonly string[],
        index: number,
        direction: "up" | "down",
    ): Uint8Array | undefined;
}

function registeredCodec(): TsCodec {
    const parser = parserRegistry.getById("spl");
    const adapter = formatAdapterRegistry.get("spl");
    const serialize = parser?.serialize;
    const add = adapter?.buildAddEntryBytes;
    const addChild = adapter?.buildAddChildEntryBytes;
    const insert = adapter?.buildInsertEntryBytes;
    const remove = adapter?.buildRemoveEntryBytes;
    const duplicate = adapter?.buildDuplicateEntryBytes;
    const move = adapter?.buildMoveEntryBytes;
    if (parser === undefined || serialize === undefined) {
        throw new Error("no spl parser with a serializer is registered");
    }
    if (add === undefined || insert === undefined || remove === undefined || duplicate === undefined) {
        throw new Error("the spl format adapter lacks a structure op this check compares");
    }
    if (move === undefined || addChild === undefined)
        throw new Error("the spl format adapter lacks a structure op this check compares");
    return {
        parse: (bytes) => parser.parse(bytes),
        serialize: (parsed) => serialize.call(parser, parsed),
        add: (...args) => add.apply(adapter, args),
        addChild: (...args) => addChild.apply(adapter, args),
        insert: (...args) => insert.apply(adapter, args),
        remove: (...args) => remove.apply(adapter, args),
        duplicate: (...args) => duplicate.apply(adapter, args),
        move: (...args) => move.apply(adapter, args),
    };
}

const codec = registeredCodec();

type FieldRecord = Readonly<Record<string, unknown>>;

interface TsDocument {
    readonly header: FieldRecord;
    readonly abilities: readonly FieldRecord[];
    readonly effects: readonly FieldRecord[];
}

function isRecord(value: unknown): value is FieldRecord {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** The canonical `{header, abilities, effects}` document of a TypeScript parse, checked for that shape. */
function tsDocument(parsed: ParseResult): TsDocument {
    const doc: unknown = parsed.document;
    if (!isRecord(doc)) throw new Error("the TypeScript parse produced no canonical document");
    const { header, abilities, effects } = doc;
    if (!isRecord(header) || !Array.isArray(abilities) || !Array.isArray(effects)) {
        throw new Error("the TypeScript canonical document is not {header, abilities, effects}");
    }
    if (
        !abilities.every((a): a is FieldRecord => isRecord(a)) ||
        !effects.every((e): e is FieldRecord => isRecord(e))
    ) {
        throw new Error("a TypeScript ability or effect is not a record");
    }
    return { header, abilities, effects };
}

/**
 * A TypeScript document value in the form the core reports it: a flag field's names packed back into its integer,
 * a string field as its bytes up to the first NUL. Throws on a value whose shape the spec does not give it.
 */
function expectedValue(name: string, spec: FieldSpec, value: unknown): Value {
    if (isCharsSpec(spec)) {
        if (typeof value !== "string") throw new Error(`${name}: TypeScript holds ${typeof value}, not a string`);
        const end = value.indexOf("\0");
        // The codec reads one Latin-1 character per byte, so each character's code point is the byte. A
        // character from spreading a string always has one.
        const bytes = [...(end === -1 ? value : value.slice(0, end))].map((char) => char.codePointAt(0)!);
        return { kind: "chars", bytes };
    }
    if (isArraySpec(spec)) {
        if (!Array.isArray(value) || !value.every((element) => typeof element === "number")) {
            throw new Error(`${name}: TypeScript holds no number array`);
        }
        return { kind: "ints", values: value };
    }
    if (spec.flags !== undefined) {
        if (!Array.isArray(value) || !value.every((element) => typeof element === "string")) {
            throw new Error(`${name}: TypeScript holds no flag-name array`);
        }
        return { kind: "int", value: flagArrayToInt(spec.flags, value, codecByteLength(spec.codec) * 8) };
    }
    if (typeof value !== "number") throw new Error(`${name}: TypeScript holds ${typeof value}, not a number`);
    return { kind: "int", value };
}

function sameNumbers(a: readonly number[], b: readonly number[]): boolean {
    return a.length === b.length && a.every((n, i) => n === b[i]);
}

function sameValue(a: Value, b: Value): boolean {
    switch (a.kind) {
        case "int":
            return b.kind === "int" && a.value === b.value;
        case "chars":
            return b.kind === "chars" && sameNumbers(a.bytes, b.bytes);
        case "ints":
            return b.kind === "ints" && sameNumbers(a.values, b.values);
    }
}

/** The first offset at which two byte strings differ, or undefined when they are equal. */
function firstDifference(a: Uint8Array, b: Uint8Array): number | undefined {
    const shorter = Math.min(a.length, b.length);
    for (let i = 0; i < shorter; i++) if (a[i] !== b[i]) return i;
    return a.length === b.length ? undefined : shorter;
}

function hex(n: number): string {
    return `0x${n.toString(16)}`;
}

function describeError(error: unknown): string {
    return error instanceof Error ? `${error.name}: ${error.message}` : `a thrown ${typeof error}`;
}

function codes(diagnostics: readonly Diagnostic[]): string {
    return diagnostics.length === 0 ? "(no diagnostics)" : diagnostics.map((d) => d.code).join("+");
}

/** What one side of a structure op produced, or why it refused. */
type Side<T> = { readonly ok: true; readonly value: T } | { readonly ok: false; readonly reason: string };

/** The section ids `core_info()` gives the SPL topology's sections. */
interface SectionIds {
    readonly header: number;
    readonly abilities: number;
    readonly effects: number;
}

function sectionIds(core: Core): SectionIds {
    const spl = core.info().formats.find((format) => format.id === "spl");
    if (spl === undefined) throw new Error("the core serves no spl format");
    const id = (name: string): number => {
        const section = spl.sections.find((s) => s.name === name);
        if (section === undefined) throw new Error(`the core's spl format has no ${name} section`);
        return section.id;
    };
    return { header: id("header"), abilities: id("abilities"), effects: id("effects") };
}

function readable(layout: Layout, id: number): { offset: number; count: number } | undefined {
    const section = layout.sections.find((s) => s.id === id);
    return section?.state === "readable" ? { offset: section.offset, count: section.count } : undefined;
}

export interface SplParity {
    /**
     * Runs every check on one file and adds it to `tally`. `allowlist` maps a file label to the technical reason
     * its validator errors are accepted.
     */
    check(label: string, bytes: Uint8Array, tally: ParityTally, allowlist: ReadonlyMap<string, string>): void;
}

/** The check over one core instance; every document it opens is freed before `check` returns. */
export function createSplParity(core: Core): SplParity {
    const ids = sectionIds(core);

    /** Opens `bytes`, runs `body` on the document and frees it, or reports the refusal. */
    function withDoc<T>(bytes: Uint8Array, body: (doc: CoreDoc) => T): T | { refused: readonly Diagnostic[] } {
        const opened = core.open(bytes, "spl");
        if (!opened.ok) return { refused: opened.diagnostics };
        try {
            return body(opened.value);
        } finally {
            opened.value.free();
        }
    }

    /** The TypeScript op on a fresh parse (the builders may cache on it), its output re-serialized canonically. */
    function tsSide(bytes: Uint8Array, run: (parsed: ParseResult) => Uint8Array | undefined): Side<Uint8Array> {
        let built: Uint8Array | undefined;
        try {
            built = run(codec.parse(bytes));
        } catch (error: unknown) {
            // The builders throw where an edit would leave the effect ranges inconsistent: a refusal. The reason
            // is the error's class, not its message, which names the file's own indexes; the tally names the file.
            return { ok: false, reason: `threw ${error instanceof Error ? error.name : typeof error}` };
        }
        if (built === undefined) return { ok: false, reason: "refused" };
        const reparsed = codec.parse(built);
        if (reparsed.errors?.length) {
            throw new Error(`the TypeScript op's output does not parse: ${reparsed.errors.join("; ")}`);
        }
        return { ok: true, value: codec.serialize(reparsed) };
    }

    /** The TypeScript serializer over an unchanged parse. */
    function tsWrite(parsed: ParseResult): Side<Uint8Array> {
        try {
            return { ok: true, value: codec.serialize(parsed) };
        } catch (error: unknown) {
            // A one-sided refusal when the core writes; reported with the whole message, it names this file.
            return { ok: false, reason: `threw ${describeError(error)}` };
        }
    }

    /** The op on a fresh document of `bytes`, and what `read` takes from the result. */
    function coreSide<T>(bytes: Uint8Array, op: Op, read: (doc: CoreDoc, result: OpResult) => Side<T>): Side<T> {
        const result = withDoc(bytes, (doc): Side<T> => {
            const applied = doc.op(op);
            return applied.ok ? read(doc, applied.value) : { ok: false, reason: codes(applied.diagnostics) };
        });
        if ("refused" in result) throw new Error(`the core refused to reopen the file: ${codes(result.refused)}`);
        return result;
    }

    /** The canonical bytes after an op. */
    const written = (doc: CoreDoc): Side<Uint8Array> => {
        const out = doc.write();
        return out.ok
            ? { ok: true, value: out.value }
            : { ok: false, reason: `write refused: ${codes(out.diagnostics)}` };
    };

    /**
     * Who refused, then, where both sides acted, what `differ` says about the two results. Both refusing is
     * agreement, tallied with the reasons and the file.
     */
    function judge<T>(
        label: string,
        name: OpName,
        tally: ParityTally,
        sides: { readonly ours: Side<T>; readonly theirs: Side<Uint8Array> },
        differ: (ours: T, theirs: Uint8Array) => string | undefined,
        failures: string[],
    ): void {
        const { ours, theirs } = sides;
        const op = tally.ops[name];
        if (!ours.ok && !theirs.ok) {
            const reasons = `core ${ours.reason} / TypeScript ${theirs.reason}`;
            op.bothRefused.set(reasons, [...(op.bothRefused.get(reasons) ?? []), label]);
        } else if (!ours.ok) {
            failures.push(`${label}: ${name}: one-sided refusal, the core refused (${ours.reason})`);
        } else if (!theirs.ok) {
            failures.push(`${label}: ${name}: one-sided refusal, TypeScript refused (${theirs.reason})`);
        } else {
            op.compared++;
            const difference = differ(ours.value, theirs.value);
            if (difference !== undefined) failures.push(`${label}: ${name}: ${difference}`);
        }
    }

    function differentBytes(ours: Uint8Array, theirs: Uint8Array): string | undefined {
        const at = firstDifference(ours, theirs);
        return at === undefined
            ? undefined
            : `core and TypeScript bytes differ at ${hex(at)} (core ${ours.length} bytes, TypeScript ${theirs.length})`;
    }

    function byteOps(label: string, bytes: Uint8Array, ts: TsDocument, tally: ParityTally, failures: string[]): void {
        const abilities = ts.abilities.length;
        const effects = ts.effects.length;
        const ranges = [
            {
                section: ids.header,
                index: 0,
                start: Number(ts.header.castingFeatureBlocksIndex),
                count: Number(ts.header.castingFeatureBlocksCount),
            },
            ...ts.abilities.map((ability, index) => ({
                section: ids.abilities,
                index,
                start: Number(ability.featureBlocksOffset),
                count: Number(ability.featureBlocksCount),
            })),
        ];
        const firstOwner = ranges.find((r) => r.start === 0 && r.count > 0);
        const movable = ranges.find((r) => r.count >= 2 && r.start + 1 < effects);
        const table: readonly [OpName, boolean, Op, (parsed: ParseResult) => Uint8Array | undefined][] = [
            [
                "duplicate ability 0",
                abilities >= 1,
                { op: "duplicate", section: ids.abilities, index: 0 },
                (p) => codec.duplicate(p, [ABILITIES_SECTION], 0),
            ],
            [
                "add ability effect",
                abilities >= 1,
                { op: "addChild", ownerSection: ids.abilities, ownerIndex: 0, section: ids.effects },
                (p) => codec.addChild(p, [ABILITIES_SECTION], 0, EFFECTS_SECTION),
            ],
            [
                "insert effect before 0",
                effects >= 1 && firstOwner !== undefined,
                {
                    op: "insertChild",
                    ownerSection: firstOwner?.section ?? ids.header,
                    ownerIndex: firstOwner?.index ?? 0,
                    section: ids.effects,
                    at: 0,
                },
                (p) => codec.insert(p, [EFFECTS_SECTION], 0, "before"),
            ],
            [
                "reorder effect within owner",
                movable !== undefined,
                { op: "reorder", section: ids.effects, index: movable?.start ?? 0, to: (movable?.start ?? 0) + 1 },
                (p) => codec.move(p, [EFFECTS_SECTION], movable?.start ?? 0, "down"),
            ],
            [
                "remove ability 0",
                abilities >= 1,
                { op: "remove", section: ids.abilities, index: 0 },
                (p) => codec.remove(p, [ABILITIES_SECTION], 0),
            ],
            [
                // TypeScript's section-level effect add appends to the header's own (casting) range.
                "add header effect",
                true,
                { op: "addChild", ownerSection: ids.header, ownerIndex: 0, section: ids.effects },
                (p) => codec.add(p, [EFFECTS_SECTION]),
            ],
            [
                "duplicate effect 0",
                effects >= 1,
                { op: "duplicate", section: ids.effects, index: 0 },
                (p) => codec.duplicate(p, [EFFECTS_SECTION], 0),
            ],
            [
                "reorder ability 0 down",
                abilities >= 2,
                { op: "reorder", section: ids.abilities, index: 0, to: 1 },
                (p) => codec.move(p, [ABILITIES_SECTION], 0, "down"),
            ],
            [
                "remove effect 0",
                effects >= 1,
                { op: "remove", section: ids.effects, index: 0 },
                (p) => codec.remove(p, [EFFECTS_SECTION], 0),
            ],
        ];
        for (const [name, applies, op, run] of table) {
            if (!applies) {
                tally.ops[name].notApplicable++;
                continue;
            }
            const sides = { ours: coreSide(bytes, op, written), theirs: tsSide(bytes, run) };
            judge(label, name, tally, sides, differentBytes, failures);
        }
    }

    /**
     * The ability add and insert. Who refuses is compared as for every op; where both sides act, the core's result
     * is checked for its structure: one more ability at `at`, the effect list unchanged, an empty range of its own.
     */
    function structuralOps(label: string, bytes: Uint8Array, before: Layout, tally: ParityTally, failures: string[]) {
        const abilitiesBefore = readable(before, ids.abilities)?.count ?? 0;
        const effectsBefore = readable(before, ids.effects)?.count ?? 0;
        const table: readonly [OpName, boolean, Op, number, (parsed: ParseResult) => Uint8Array | undefined][] = [
            [
                "add ability",
                true,
                { op: "add", section: ids.abilities },
                abilitiesBefore,
                (p) => codec.add(p, [ABILITIES_SECTION]),
            ],
            [
                // TypeScript inserts next to an existing ability, so the op needs one there.
                "insert ability at 0",
                abilitiesBefore >= 1,
                { op: "insert", section: ids.abilities, at: 0 },
                0,
                (p) => codec.insert(p, [ABILITIES_SECTION], 0, "before"),
            ],
        ];
        for (const [name, applies, op, at, run] of table) {
            if (!applies) {
                tally.ops[name].notApplicable++;
                continue;
            }
            const wanted = JSON.stringify({
                index: at,
                abilities: abilitiesBefore + 1,
                effects: effectsBefore,
                own: 0,
            });
            const structure = (_doc: CoreDoc, { layout, index }: OpResult): Side<string> => {
                const range = layout.effectRanges.find((r) => r.ownerSection === ids.abilities && r.ownerIndex === at);
                const abilities = readable(layout, ids.abilities)?.count;
                const effects = readable(layout, ids.effects)?.count;
                return { ok: true, value: JSON.stringify({ index, abilities, effects, own: range?.count }) };
            };
            const sides = { ours: coreSide(bytes, op, structure), theirs: tsSide(bytes, run) };
            judge(
                label,
                name,
                tally,
                sides,
                (found) => (found === wanted ? undefined : `got ${found}, want ${wanted}`),
                failures,
            );
        }
    }

    function compareFields(doc: CoreDoc, ts: TsDocument, tally: ParityTally, label: string, failures: string[]): void {
        const records: readonly [string, number, Readonly<Record<string, FieldSpec>>, readonly FieldRecord[]][] = [
            ["header", ids.header, splHeaderSpecAnnotated, [ts.header]],
            ["ability", ids.abilities, splAbilitySpecAnnotated, ts.abilities],
            ["effect", ids.effects, effectSpecAnnotated, ts.effects],
        ];
        for (const [place, section, spec, tsRecords] of records) {
            tsRecords.forEach((record, index) => {
                for (const [name, field] of Object.entries(spec)) {
                    const expected = expectedValue(name, field, record[name]);
                    const actual = doc.get(section, index, name);
                    tally.fieldsCompared++;
                    if (!sameValue(actual, expected)) {
                        failures.push(
                            `${label}: ${place} ${index} ${name}: core ${JSON.stringify(actual)}, TypeScript ${JSON.stringify(expected)}`,
                        );
                    }
                }
            });
        }
    }

    function compareLayout(layout: Layout, ts: TsDocument, label: string, failures: string[]): void {
        const found = {
            abilities: readable(layout, ids.abilities),
            effects: readable(layout, ids.effects),
            structureEditable: layout.structureEditable,
        };
        const wanted = {
            abilities: { offset: ts.header.extendedHeadersOffset, count: ts.header.extendedHeadersCount },
            effects: { offset: ts.header.featureBlocksOffset, count: ts.effects.length },
            structureEditable: true,
        };
        if (JSON.stringify(found) !== JSON.stringify(wanted)) {
            failures.push(`${label}: layout: core ${JSON.stringify(found)}, TypeScript ${JSON.stringify(wanted)}`);
        }
    }

    function checkAccepted(
        label: string,
        bytes: Uint8Array,
        parsed: ParseResult,
        doc: CoreDoc,
        tally: ParityTally,
        allowlist: ReadonlyMap<string, string>,
        failures: string[],
    ): void {
        tally.openedBoth++;
        for (const d of doc.openDiagnostics) bump(tally.openDiagnostics, `${d.severity}:${d.code}`);
        const ts = tsDocument(parsed);
        const layout = doc.layout();
        compareLayout(layout, ts, label, failures);
        compareFields(doc, ts, tally, label, failures);

        const ours = written(doc);
        const theirs = tsWrite(parsed);
        if (ours.ok && theirs.ok) {
            tally.writesCompared++;
            const difference = differentBytes(ours.value, theirs.value);
            if (difference !== undefined) failures.push(`${label}: write: ${difference}`);
        } else {
            const side = (s: Side<Uint8Array>) => (s.ok ? "wrote" : s.reason);
            failures.push(`${label}: write: the core ${side(ours)}, TypeScript ${side(theirs)}`);
        }

        const findings = doc.validate();
        for (const d of findings) bump(tally.validate, `${d.severity}:${d.code}`);
        const errors = findings.filter((d) => d.severity === "error");
        if (errors.length > 0 && allowlist.has(label)) tally.allowlisted++;
        else if (errors.length > 0) {
            failures.push(`${label}: validate: ${errors.map((d) => `${d.code} (${d.message})`).join("; ")}`);
        }

        byteOps(label, bytes, ts, tally, failures);
        structuralOps(label, bytes, layout, tally, failures);
    }

    /**
     * A file the TypeScript parser fails on: it opens, and says what is wrong. An unreadable section comes with an
     * error and locks structure; a file whose sections all read (an empty section storing an offset past the end)
     * carries at least a warning and stays structure-editable.
     */
    function checkGraceful(
        label: string,
        doc: CoreDoc,
        tsErrors: readonly string[],
        tally: ParityTally,
        failures: string[],
    ) {
        tally.gracefulRead++;
        for (const d of doc.openDiagnostics) bump(tally.gracefulDiagnostics, `${d.severity}:${d.code}`);
        const layout = doc.layout();
        const unreadable = layout.sections.some((s) => s.state === "unreadable");
        const errors = doc.openDiagnostics.filter((d) => d.severity === "error").length;
        const silent = doc.openDiagnostics.length === 0;
        const consistent = unreadable ? errors > 0 && !layout.structureEditable : layout.structureEditable;
        if (silent || !consistent) {
            failures.push(
                `${label}: graceful read: TypeScript failed (${tsErrors.join("; ")}), the core opened with ${doc.openDiagnostics.length} diagnostics (${errors} errors), structureEditable ${String(layout.structureEditable)} with ${unreadable ? "an" : "no"} unreadable section`,
            );
        }
    }

    return {
        check(label, bytes, tally, allowlist) {
            tally.files++;
            const failures: string[] = [];
            try {
                const parsed = codec.parse(bytes);
                const tsErrors = parsed.errors ?? [];
                if (tsErrors.length === 0) tally.tsOpened++;
                const result = withDoc(bytes, (doc) => {
                    tally.coreOpened++;
                    if (tsErrors.length > 0) checkGraceful(label, doc, tsErrors, tally, failures);
                    else checkAccepted(label, bytes, parsed, doc, tally, allowlist, failures);
                });
                if (result !== undefined && tsErrors.length > 0) tally.bothRefused++;
                if (result !== undefined && tsErrors.length === 0) {
                    tally.oneSidedRefusals++;
                    failures.push(`${label}: open: the core refused (${codes(result.refused)}), TypeScript accepted`);
                }
            } catch (error: unknown) {
                // Recorded, not swallowed: the file counts as a failure and the run goes on to name the others.
                failures.push(`${label}: the check threw ${describeError(error)}`);
            }
            tally.failures.push(...failures);
        },
    };
}
