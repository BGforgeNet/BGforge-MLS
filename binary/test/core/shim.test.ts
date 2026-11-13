/**
 * The shim over the built wasm core, through the package's `./core` entry as a host imports it: one module instance
 * for the file, each test opening its own documents, which are freed after it.
 */
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeAll, describe, expect, test } from "vitest";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts";
import {
    CoreError,
    instantiateCore,
    Status,
    type Core,
    type CoreDoc,
    type Diagnostic,
    type Layout,
    type Outcome,
} from "@bgforge/binary/core";

const REPO_ROOT = path.resolve(import.meta.dirname, "../../..");
const MODULE = path.join(REPO_ROOT, "binary/wasm/formats-ie.wasm");
const SPEC = path.join(REPO_ROOT, "crates/formats-ie/spec/itm.json");
const FIXTURES = path.join(REPO_ROOT, "crates/formats-ie/tests/fixtures");

/** A fixture as plain bytes, so equality with the shim's copies compares contents, not Buffer against Uint8Array. */
function fixtureBytes(name: string): Uint8Array {
    return new Uint8Array(fs.readFileSync(path.join(FIXTURES, name)));
}

/** Equipping effects [0, 1), ability 0 effects [1, 3), ability 1 effects [3, 4); already in canonical layout. */
const fixture = fixtureBytes("two-abilities.itm");
const view = new DataView(fixture.buffer, fixture.byteOffset, fixture.byteLength);
/** Offsets from the ITM spec export: the header's `price` and `extendedHeadersOffset`, an ability's `range`. */
const PRICE_AT = 0x34;
const ABILITIES_OFFSET_AT = 0x64;
const RANGE_AT = 0x0e;
const ABILITY_SIZE = 0x38;
/** Where this fixture's abilities start: right after the header, as canonical layout puts them. */
const ABILITIES_AT = 0x72;

/**
 * The canonical layout of an ITM whose header owns `equipping` effects and whose abilities own `perAbility` effects
 * each: header, abilities, then effects, each owner's run right after the previous one's.
 */
function canonical(equipping: number, ...perAbility: number[]): Layout {
    let start = equipping;
    const abilityRanges = perAbility.map((count, ownerIndex) => {
        const range = { ownerSection: 1, ownerIndex, start, count };
        start += count;
        return range;
    });
    return {
        sections: [
            { id: 0, name: "header", recordSize: 114, state: "readable", offset: 0, count: 1 },
            { id: 1, name: "abilities", recordSize: 56, state: "readable", offset: 114, count: perAbility.length },
            {
                id: 2,
                name: "effects",
                recordSize: 48,
                state: "readable",
                offset: 114 + 56 * perAbility.length,
                count: start,
            },
        ],
        effectRanges: [{ ownerSection: 0, ownerIndex: 0, start: 0, count: equipping }, ...abilityRanges],
        structureEditable: true,
    };
}

const fixtureLayout = canonical(1, 2, 1);

/** The CoreError `run` throws, or an error saying it threw something else or nothing. */
function coreError(run: () => unknown): { status: Status; message: string } {
    try {
        run();
    } catch (error: unknown) {
        if (error instanceof CoreError) return { status: error.status, message: error.message };
        throw error;
    }
    throw new Error("expected a CoreError; the call returned");
}

/** The diagnostics of a refused outcome, or an error saying the call succeeded. */
function refusal(outcome: Outcome<unknown>): readonly Diagnostic[] {
    if (outcome.ok) throw new Error("expected a refusal; the call succeeded");
    return outcome.diagnostics;
}

function hex(handle: number): string {
    return `0x${handle.toString(16).padStart(8, "0")}`;
}

let core: Core;
const opened: CoreDoc[] = [];

/** Opens `bytes` and fails the test unless the core accepted them. */
function open(bytes: Uint8Array = fixture): CoreDoc {
    const outcome = core.open(bytes, "itm");
    if (!outcome.ok) throw new Error(`the core refused the bytes: ${JSON.stringify(outcome.diagnostics)}`);
    opened.push(outcome.value);
    return outcome.value;
}

describe.skipIf(!builtArtifactsPresent([MODULE], "pnpm core:build"))("wasm core shim", () => {
    beforeAll(async () => {
        core = await instantiateCore(fs.readFileSync(MODULE));
    });

    afterEach(() => {
        for (const doc of opened.splice(0)) doc.free();
    });

    test("creates an empty document with a clean journal and no seeded effects", () => {
        const outcome = core.create("itm");
        if (!outcome.ok) throw new Error(JSON.stringify(outcome.diagnostics));
        opened.push(outcome.value);
        expect(outcome.value.layout()).toEqual(canonical(0));
        expect(outcome.value.journal()).toEqual({ dirty: false, canUndo: false, canRedo: false });
        expect(outcome.value.op({ op: "add", section: 1 }).ok).toBe(true);
        expect(outcome.value.layout()).toEqual(canonical(0, 0));
    });

    test("construction restores raw fields, while ordinary edits still refuse them", () => {
        const outcome = core.create("itm", [[{ inventoryIcon: { kind: "chars", bytes: [65, 0, 255] } }], [], []]);
        if (!outcome.ok) throw new Error(JSON.stringify(outcome.diagnostics));
        opened.push(outcome.value);
        expect(outcome.value.bytes().slice(0x3a, 0x42)).toEqual(new Uint8Array([65, 0, 255, 0, 0, 0, 0, 0]));
        expect(outcome.value.set(0, 0, "inventoryIcon", { kind: "chars", bytes: [65, 0, 255] }).ok).toBe(false);
        expect(core.create("itm", [[{ price: { kind: "int", value: -1 } }], [], []]).ok).toBe(false);
        expect(() => core.create("unsupported")).toThrow("unknown format");
    });

    test("info lists the supported formats with their spec hashes and sections", () => {
        const spec = JSON.parse(fs.readFileSync(SPEC, "utf8")) as { hash: string };
        const effSpec = JSON.parse(fs.readFileSync(path.join(path.dirname(SPEC), "eff.json"), "utf8")) as {
            hash: string;
        };
        const splSpec = JSON.parse(fs.readFileSync(path.join(path.dirname(SPEC), "spl.json"), "utf8")) as {
            hash: string;
        };
        const creSpec = JSON.parse(fs.readFileSync(path.join(path.dirname(SPEC), "cre.json"), "utf8")) as {
            hash: string;
        };
        expect(core.info()).toEqual({
            textSpecs: expect.any(Array),
            tlkSpec: expect.any(String),
            formats: [
                {
                    id: "itm",
                    specHash: spec.hash,
                    sections: [
                        { id: 0, name: "header", recordSize: 114 },
                        { id: 1, name: "abilities", recordSize: 56 },
                        { id: 2, name: "effects", recordSize: 48 },
                    ],
                },
                {
                    id: "spl",
                    specHash: splSpec.hash,
                    sections: [
                        { id: 0, name: "header", recordSize: 114 },
                        { id: 1, name: "abilities", recordSize: 40 },
                        { id: 2, name: "effects", recordSize: 48 },
                    ],
                },
                {
                    id: "eff",
                    specHash: effSpec.hash,
                    sections: [
                        { id: 0, name: "header", recordSize: 8 },
                        { id: 1, name: "effects", recordSize: 264 },
                    ],
                },
                {
                    id: "cre",
                    specHash: creSpec.hash,
                    sections: [
                        { id: 0, name: "header", recordSize: 724 },
                        { id: 1, name: "knownSpells", recordSize: 12 },
                        { id: 2, name: "spellMemInfo", recordSize: 16 },
                        { id: 3, name: "memorizedSpells", recordSize: 12 },
                        { id: 4, name: "effects", recordSize: 48 },
                        { id: 5, name: "items", recordSize: 20 },
                        { id: 6, name: "itemSlots", recordSize: 2 },
                    ],
                },
            ],
        });
    });

    test("a module the host compiled itself instantiates too", async () => {
        // A second instance, since this is the path that skips compiling; its documents never meet the shared one's.
        // The package has no WebAssembly lib, so the global is typed by the member called here; Node provides it.
        const webAssembly = (globalThis as unknown as { WebAssembly: { compile(b: Uint8Array): Promise<object> } })
            .WebAssembly;
        const other = await instantiateCore(await webAssembly.compile(fs.readFileSync(MODULE)));
        expect(other.info()).toEqual(core.info());
    });

    test("an ITM opens with no diagnostics, its bytes and layout as the file has them", () => {
        const doc = open();
        expect(doc.openDiagnostics).toEqual([]);
        const bytes = doc.bytes();
        expect(bytes).toEqual(fixture);
        // A copy: changing it changes nothing in the core.
        bytes[PRICE_AT] = 0xff;
        expect(doc.bytes()).toEqual(fixture);
        expect(doc.layout()).toEqual(fixtureLayout);
    });

    test("bytes that are not an ITM are refused with one not-format diagnostic", () => {
        const outcome = core.open(new TextEncoder().encode("CRE V1.0"), "itm");
        expect(refusal(outcome).map(({ severity, code, path: at }) => ({ severity, code, at }))).toEqual([
            { severity: "error", code: "not-format", at: undefined },
        ]);
    });

    test("an unknown format is bad input", () => {
        expect(coreError(() => core.open(fixture, "unknown"))).toEqual({
            status: Status.BadInput,
            message: 'unknown format "unknown"; this core opens "itm", "spl", "eff" and "cre"',
        });
    });

    test("get reads a header field and an ability field as the file stores them", () => {
        const doc = open();
        expect(doc.get(0, 0, "price")).toEqual({ kind: "int", value: view.getUint32(PRICE_AT, true) });
        const secondAbility = ABILITIES_AT + ABILITY_SIZE;
        expect(doc.get(1, 1, "range")).toEqual({ kind: "int", value: view.getUint16(secondAbility + RANGE_AT, true) });
    });

    test("a get the core refuses throws with its diagnostic", () => {
        const doc = open();
        expect(coreError(() => doc.get(1, 5, "range"))).toEqual({
            status: Status.Refused,
            message: "Abilities has 2 records, no record 5",
        });
    });

    test("a set is read back by get and lands in the bytes", () => {
        const doc = open();
        expect(doc.set(0, 0, "price", { kind: "int", value: 99 })).toEqual({ ok: true, value: undefined });
        expect(doc.get(0, 0, "price")).toEqual({ kind: "int", value: 99 });
        const bytes = doc.bytes();
        expect(new DataView(bytes.buffer).getUint32(PRICE_AT, true)).toBe(99);
        // A string field crosses as its bytes.
        const icon = [...new TextEncoder().encode("SW1H01")];
        expect(doc.set(0, 0, "inventoryIcon", { kind: "chars", bytes: icon }).ok).toBe(true);
        expect(doc.get(0, 0, "inventoryIcon")).toEqual({ kind: "chars", bytes: icon });
    });

    test.each([
        ["an unknown field", "noSuchField", { kind: "int", value: 1 }, "unknown-field", undefined],
        [
            "a readonly field",
            "extendedHeadersCount",
            { kind: "int", value: 1 },
            "readonly",
            { section: 0, field: "extendedHeadersCount" },
        ],
        [
            "a string longer than the field",
            "inventoryIcon",
            { kind: "chars", bytes: [...new TextEncoder().encode("TOOLONG01")] },
            "charset",
            { section: 0, field: "inventoryIcon" },
        ],
    ] as const)("a set of %s is refused and changes nothing", (_what, name, value, expectedCode, at) => {
        const doc = open();
        const outcome = doc.set(0, 0, name, value);
        expect(refusal(outcome).map(({ severity, code, path: p }) => ({ severity, code, p }))).toEqual([
            { severity: "error", code: expectedCode, p: at },
        ]);
        expect(doc.bytes()).toEqual(fixture);
        expect(doc.journal()).toEqual({ dirty: false, canUndo: false, canRedo: false });
    });

    // Each expected file is what the TypeScript structure ops produce for the same edit; an op that creates no record
    // reports no index, which the strict comparison tells apart from an undefined one.
    test.each([
        [
            "addChild on the header appends an equipping effect",
            { op: "addChild", ownerSection: 0, ownerIndex: 0, section: 2 },
            { layout: canonical(2, 2, 1), index: 1 },
            "two-abilities.add-effect-equipping.itm",
        ],
        [
            "insertChild puts an effect inside the owner's range",
            { op: "insertChild", ownerSection: 1, ownerIndex: 0, section: 2, at: 1 },
            { layout: canonical(1, 3, 1), index: 2 },
            "two-abilities.insert-effect-before-2.itm",
        ],
        [
            "remove drops an ability and the effects it owns",
            { op: "remove", section: 1, index: 0 },
            { layout: canonical(1, 1) },
            "two-abilities.remove-ability-0.itm",
        ],
        [
            "duplicate copies an ability and its effects after it",
            { op: "duplicate", section: 1, index: 0 },
            { layout: canonical(1, 2, 2, 1), index: 1 },
            "two-abilities.duplicate-ability-0.itm",
        ],
        [
            "reorder moves an effect within its owner's range",
            { op: "reorder", section: 2, index: 2, to: 1 },
            { layout: fixtureLayout },
            "two-abilities.reorder-effect-2-up.itm",
        ],
    ] as const)("op: %s", (_what, op, result, expected) => {
        const doc = open();
        expect(doc.op(op)).toStrictEqual({ ok: true, value: result });
        expect(doc.layout()).toEqual(result.layout);
        expect(doc.bytes()).toEqual(fixtureBytes(expected));
    });

    test("an op the core refuses changes nothing", () => {
        const doc = open();
        // Effect 1 belongs to ability 0, whose range is [1, 3); position 3 is ability 1's.
        const outcome = doc.op({ op: "reorder", section: 2, index: 1, to: 3 });
        expect(refusal(outcome).map(({ severity, code }) => ({ severity, code }))).toEqual([
            { severity: "error", code: "index-out-of-range" },
        ]);
        expect(doc.bytes()).toEqual(fixture);
        expect(doc.layout()).toEqual(fixtureLayout);
    });

    test("an op on a section the format does not have is bad input", () => {
        const doc = open();
        expect(coreError(() => doc.op({ op: "add", section: 9 }))).toEqual({
            status: Status.BadInput,
            message: "an ITM has no section 9",
        });
    });

    test("the clean fixture validates without findings and writes back unchanged", () => {
        const doc = open();
        expect(doc.validate()).toEqual([]);
        expect(doc.write()).toEqual({ ok: true, value: fixture });
    });

    test("an unreadable section is an open diagnostic, and write refuses with it", () => {
        const bytes = new Uint8Array(fixture);
        // The header's abilities offset, moved past the end of the file.
        new DataView(bytes.buffer).setUint32(ABILITIES_OFFSET_AT, 0x1000, true);
        const doc = open(bytes);
        const unreadable = {
            severity: "error",
            code: "section-outside-file",
            message: "2 abilities of 0x38 bytes at 0x1000 extend past the end of the file (0x1a2)",
            path: { section: 1 },
        };
        expect(doc.openDiagnostics).toContainEqual(unreadable);
        expect(doc.layout().structureEditable).toBe(false);
        expect(refusal(doc.write())).toContainEqual(unreadable);
    });

    test("a group of two sets is one undo step", () => {
        const doc = open();
        const result = doc.group(() => {
            doc.set(0, 0, "price", { kind: "int", value: 7 });
            doc.set(0, 0, "weight", { kind: "int", value: 8 });
            return "body's value";
        });
        expect(result).toBe("body's value");
        expect(doc.get(0, 0, "weight")).toEqual({ kind: "int", value: 8 });
        expect(doc.undo()).toEqual({ ok: true, value: { layout: fixtureLayout, diagnostics: [] } });
        expect(doc.bytes()).toEqual(fixture);
        expect(doc.journal()).toEqual({ dirty: false, canUndo: false, canRedo: true });
    });

    test("a group closes when its body throws, and a nested group is bad input", () => {
        const doc = open();
        expect(() =>
            doc.group(() => {
                throw new Error("body failed");
            }),
        ).toThrow(new Error("body failed"));
        // Closed: an undo inside an open group would be bad input, while here it only has nothing to undo.
        expect(doc.undo()).toEqual({ ok: false, diagnostics: [] });
        expect(coreError(() => doc.group(() => doc.group(() => undefined)))).toEqual({
            status: Status.BadInput,
            message: "a group is already open on this document",
        });
        expect(doc.journal()).toEqual({ dirty: false, canUndo: false, canRedo: false });
    });

    test("undo and redo return the document state and flip the journal", () => {
        const doc = open();
        doc.set(0, 0, "price", { kind: "int", value: 99 });
        const changed = doc.bytes();
        expect(doc.journal()).toEqual({ dirty: true, canUndo: true, canRedo: false });
        expect(doc.undo()).toEqual({ ok: true, value: { layout: fixtureLayout, diagnostics: [] } });
        expect(doc.bytes()).toEqual(fixture);
        expect(doc.journal()).toEqual({ dirty: false, canUndo: false, canRedo: true });
        expect(doc.redo()).toEqual({ ok: true, value: { layout: fixtureLayout, diagnostics: [] } });
        expect(doc.bytes()).toEqual(changed);
        expect(doc.journal()).toEqual({ dirty: true, canUndo: true, canRedo: false });
    });

    test("undo and redo with nothing to step to are refused with no diagnostics", () => {
        const doc = open();
        expect(doc.undo()).toEqual({ ok: false, diagnostics: [] });
        expect(doc.redo()).toEqual({ ok: false, diagnostics: [] });
    });

    test("markSaved clears dirty and keeps the undo step", () => {
        const doc = open();
        doc.set(0, 0, "price", { kind: "int", value: 99 });
        doc.markSaved();
        expect(doc.journal()).toEqual({ dirty: false, canUndo: true, canRedo: false });
        doc.undo();
        expect(doc.journal()).toEqual({ dirty: true, canUndo: false, canRedo: true });
    });

    test("replaceBytes rereads the document as one undo step, and refuses bytes that are not an ITM", () => {
        const doc = open();
        const replacement = fixtureBytes("two-abilities.duplicate-ability-0.itm");
        expect(doc.replaceBytes(replacement)).toEqual({
            ok: true,
            value: { layout: canonical(1, 2, 2, 1), diagnostics: [] },
        });
        expect(doc.bytes()).toEqual(replacement);
        const refused = doc.replaceBytes(new TextEncoder().encode("CRE V1.0"));
        expect(refusal(refused).map(({ code }) => code)).toEqual(["not-format"]);
        expect(doc.bytes()).toEqual(replacement);
        expect(doc.undo().ok).toBe(true);
        expect(doc.bytes()).toEqual(fixture);
    });

    test("free twice is a no-op, and any other call after free throws BadHandle", () => {
        const doc = open();
        doc.free();
        doc.free();
        expect(coreError(() => doc.bytes())).toEqual({
            status: Status.BadHandle,
            message: `document handle ${hex(doc.handle)} is freed, stale or never issued`,
        });
    });
});
