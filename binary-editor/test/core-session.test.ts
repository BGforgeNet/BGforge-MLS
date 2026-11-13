/**
 * An ITM opened through the format core, driven through the worker protocol. Structural output is checked
 * against committed byte fixtures from the retired codec; field edits, snapshots and history use the real core.
 */
import fs from "node:fs";
import path from "node:path";
import { afterAll, afterEach, beforeAll, describe, expect, test } from "vitest";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts";
import { CoreError, instantiateCore, Status, type Core } from "@bgforge/binary/core";
import type { ParsedField } from "@bgforge/binary";
import { dispatch, type Request, type Response } from "../src/protocol";
import { configureCore, sessionStore, type EditorSession } from "../src/session";
import { isCoreTrap } from "../src/core-doc";
import type { StructureOpRequest } from "../src/structure-ops";
import type { NodeId } from "../src/types";

const REPO = path.resolve(import.meta.dirname, "../..");
const MODULE = path.join(REPO, "binary/wasm/formats-ie.wasm");
const FIXTURES = path.join(REPO, "crates/formats-ie/tests/fixtures");
/** Equipping effects [0, 1), ability 0 effects [1, 3), ability 1 effects [3, 4). */
const fixture = new Uint8Array(fs.readFileSync(path.join(FIXTURES, "two-abilities.itm")));
/** A real item from a mod, for the open parity. */
const misc8j = new Uint8Array(
    fs.readFileSync(path.join(REPO, "grammars/weidu-tp2/test/samples/core/items/misc8j.itm")),
);
/** The header's abilities offset, per the ITM spec export. */
const ABILITIES_OFFSET_AT = 0x64;
const URI = "file:///fixture.itm";

/** The fixture with its abilities moved past the end of the file: a section the core cannot read. */
function truncated(): Uint8Array {
    const bytes = new Uint8Array(fixture);
    new DataView(bytes.buffer).setUint32(ABILITIES_OFFSET_AT, 0x1000, true);
    return bytes;
}

let core: Core;
const opened: string[] = [];

/** Sends `request` and returns the response, failing unless it is of type `type`. */
function call<T extends Response["type"]>(request: Request, type: T): Extract<Response, { type: T }> {
    const response = dispatch(request);
    if (response.type !== type) throw new Error(`expected ${type}, got ${JSON.stringify(response)}`);
    // Narrowed by the type check above; `Extract` names the member that check selects.
    return response as Extract<Response, { type: T }>;
}

/** Opens `bytes`, recording the session for the teardown. */
function openResult(bytes: Uint8Array) {
    const { result } = call({ type: "open", uri: URI, bytes }, "opened");
    if (result.sessionId) opened.push(result.sessionId);
    return result;
}

/** As `openResult`, with the package's default core instead of an injected instance. */
function openDefaultResult(bytes: Uint8Array) {
    configureCore(undefined);
    try {
        return openResult(bytes);
    } finally {
        configureCore(core);
    }
}

function sessionOf(result: ReturnType<typeof openResult>): EditorSession {
    const session = sessionStore.get(result.sessionId);
    if (!session) throw new Error(`no session: ${result.errors.join("; ")}`);
    return session;
}

const open = (bytes: Uint8Array) => sessionOf(openResult(bytes));
const expectedBytes = (suffix: string) =>
    new Uint8Array(fs.readFileSync(path.join(REPO, `crates/formats-ie/tests/fixtures/two-abilities.${suffix}.itm`)));

function nodeAt(session: EditorSession, ...names: string[]): NodeId {
    const node = session.model.nodes.find((n) => n.namePath.join("\0") === names.join("\0"));
    if (!node) throw new Error(`no node ${names.join(" / ")}`);
    return node.id;
}

/** The `index`-th entry of a top-level list group. */
function entry(session: EditorSession, group: string, index: number): NodeId {
    const kids = session.model.childrenByParent.get(nodeAt(session, group)) ?? [];
    const node = kids[index] === undefined ? undefined : session.model.nodes[kids[index]];
    if (!node) throw new Error(`no ${group} entry ${index}`);
    return node.id;
}

function value(session: EditorSession, ...names: string[]): unknown {
    const index = session.model.byId.get(nodeAt(session, ...names))!;
    return (session.model.nodes[index]!.source as ParsedField).value;
}

function coreOf(session: EditorSession) {
    if (!session.core) throw new Error("the session is not on the core");
    return session.core;
}

function bytesOf(session: EditorSession): Uint8Array {
    return call({ type: "serialize", sessionId: session.id }, "serialized").bytes;
}

function edit(session: EditorSession, nodeId: NodeId, to: number | string) {
    return call({ type: "editField", sessionId: session.id, nodeId, value: to }, "edited").result;
}

function op(session: EditorSession, request: StructureOpRequest) {
    return call({ type: "structureOp", sessionId: session.id, op: request }, "structure").result;
}

describe.skipIf(!builtArtifactsPresent([MODULE], "pnpm core:build"))("ITM through the format core", () => {
    beforeAll(async () => {
        core = await instantiateCore(fs.readFileSync(MODULE));
        configureCore(core);
    });

    afterEach(() => {
        for (const sessionId of opened.splice(0)) dispatch({ type: "close", sessionId });
    });

    afterAll(() => {
        configureCore(undefined);
    });

    test.each([
        ["the fixture", fixture],
        ["a real item", misc8j],
    ])("opening %s uses the core even without an injected instance", (_what, bytes) => {
        const viaCore = openResult(bytes);
        const automatic = openDefaultResult(bytes);
        const session = sessionStore.get(viaCore.sessionId)!;
        expect(session.core).toBeDefined();
        expect(sessionStore.get(automatic.sessionId)!.core).toBeDefined();
        // Layout, root window rows, warnings and errors: everything but the session's own id.
        expect({ ...viaCore, sessionId: "" }).toEqual({ ...automatic, sessionId: "" });
        expect(session.model.parseResult).toEqual(sessionStore.get(automatic.sessionId)!.model.parseResult);
    });

    test("bytes that are not an ITM fail the open with the core's reason", () => {
        const notItm = new Uint8Array(fixture);
        notItm.set(new TextEncoder().encode("SPL "), 0);
        const { result } = call({ type: "open", uri: URI, bytes: notItm }, "opened");
        expect(result).toEqual({
            sessionId: "",
            format: "itm",
            formatName: "Infinity Engine ITM v1",
            layout: { formatId: "itm" },
            warnings: [],
            errors: ['signature "SPL ", expected "ITM "'],
            rootWindow: [],
        });
    });

    test("opens an ITM with a damaged effects count and keeps its diagnostic", () => {
        const bytes = new Uint8Array(fixture);
        new DataView(bytes.buffer).setUint16(0x70, 0xffff, true);
        const result = openResult(bytes);

        expect(result.sessionId).not.toBe("");
        expect(result.errors).toContain("effects 0..65535 past the 4 effects of the file");
        expect(result.layout.layout).toBeDefined();
        expect(call({ type: "validate", sessionId: result.sessionId }, "diagnostics").diagnostics).toContainEqual({
            nodeId: nodeAt(sessionOf(result), "ITM Header", "Feature Blocks Index"),
            severity: "error",
            message: "effects 0..65535 past the 4 effects of the file",
        });
    });

    test("opens a truncated effects section as a locked, unreadable section", () => {
        const result = openResult(fixture.slice(0, 0xfa));

        expect(result.sessionId).not.toBe("");
        expect(result.errors).toContain(
            "24 bytes from the effects offset 0xe2 to the end of the file are not a multiple of 0x30",
        );
        const effects = result.rootWindow.find((row) => row.name === "Effects");
        expect(effects).toMatchObject({ editingLocked: true });
        expect(call({ type: "validate", sessionId: result.sessionId }, "diagnostics").diagnostics).toContainEqual({
            nodeId: effects!.id,
            severity: "error",
            message: "24 bytes from the effects offset 0xe2 to the end of the file are not a multiple of 0x30",
        });
    });

    test("unreadable effects expose the snapshot and effect-add refusal reasons", () => {
        const result = openResult(fixture.slice(0, 0xfa));
        const session = sessionOf(result);
        const view = call({ type: "getEffectTree", sessionId: session.id }, "effectTree").view;
        expect.soft(result.snapshotDisabledReason).toBe("No JSON snapshot: the effects could not be read");
        expect.soft(view.effectAddDisabledReason).toBe("Effects could not be read, so the file cannot be re-laid out");
        expect(dispatch({ type: "snapshot", sessionId: session.id })).toEqual({
            type: "error",
            message: result.snapshotDisabledReason,
        });
        const before = coreOf(session).doc.bytes();
        const added = op(session, { op: "addChild", entryId: entry(session, "Abilities", 0), childSection: "Effects" });
        expect(added.undoStep).toBe(false);
        expect(added.changeSet.diagnostics[0]?.message).toBe(view.effectAddDisabledReason);
        expect(coreOf(session).doc.bytes()).toEqual(before);
    });

    test("unreadable abilities also prevent an effect addition and a snapshot", () => {
        const result = openResult(truncated());
        expect.soft(result.snapshotDisabledReason).toBe("No JSON snapshot: the abilities could not be read");
        const view = call({ type: "getEffectTree", sessionId: result.sessionId }, "effectTree").view;
        expect
            .soft(view.effectAddDisabledReason)
            .toBe("Abilities could not be read, so the file cannot be re-laid out");
    });

    test("readable sections keep effect addition and snapshots available despite count findings", () => {
        const bytes = new Uint8Array(fixture);
        new DataView(bytes.buffer).setUint16(0x70, 0xffff, true);
        const result = openResult(bytes);
        expect(result.errors.length).toBeGreaterThan(0);
        expect(result.snapshotDisabledReason).toBeUndefined();
        const view = call({ type: "getEffectTree", sessionId: result.sessionId }, "effectTree").view;
        expect(view.effectAddDisabledReason).toBeUndefined();
        expect(dispatch({ type: "snapshot", sessionId: result.sessionId }).type).toBe("snapshot");
    });

    test("a damaged count remains writable, while a truncated section refuses save", () => {
        const countBytes = new Uint8Array(fixture);
        new DataView(countBytes.buffer).setUint16(0x70, 0xffff, true);
        const count = openResult(countBytes);
        expect(dispatch({ type: "serialize", sessionId: count.sessionId }).type).toBe("serialized");

        const truncatedResult = openResult(fixture.slice(0, 0xfa));
        expect(dispatch({ type: "serialize", sessionId: truncatedResult.sessionId })).toEqual({
            type: "error",
            message:
                "The file cannot be saved: 24 bytes from the effects offset 0xe2 to the end of the file are not a multiple of 0x30",
        });
        expect(dispatch({ type: "snapshot", sessionId: truncatedResult.sessionId })).toEqual({
            type: "error",
            message: "No JSON snapshot: the effects could not be read",
        });
    });

    test("an unchanged document saves to the fixture bytes", () => {
        for (const bytes of [fixture, misc8j]) {
            expect(bytesOf(open(bytes))).toEqual(bytes);
        }
    });

    test("a field edit lands in the core and shows the accepted value", () => {
        const session = open(fixture);
        const price = nodeAt(session, "ITM Header", "Price");
        const { changeSet, undoStep } = edit(session, price, 1234);
        expect(undoStep).toBeUndefined();
        expect(changeSet.changed[0]).toMatchObject({ id: price, rawValue: 1234 });
        expect(changeSet.dirty).toBe(true);
        expect(coreOf(session).doc.get(0, 0, "price")).toEqual({ kind: "int", value: 1234 });
        expect(value(session, "ITM Header", "Price")).toBe(1234);
    });

    test("an edit of an array field's element sets that element alone", () => {
        const session = open(fixture);
        const before = coreOf(session).doc.get(1, 1, "meleeAnimation");
        if (before.kind !== "ints") throw new Error("meleeAnimation is not an array");
        edit(session, nodeAt(session, "Abilities", "Ability 2", "Melee Animation", "Backhand"), 77);
        expect(coreOf(session).doc.get(1, 1, "meleeAnimation")).toEqual({
            kind: "ints",
            values: [before.values[0], 77, before.values[2]],
        });
    });

    test("a text field edit crosses as its bytes", () => {
        const session = open(fixture);
        edit(session, nodeAt(session, "ITM Header", "Inventory Icon"), "SW1H01");
        expect(value(session, "ITM Header", "Inventory Icon")).toBe("SW1H01");
    });

    test("an edit and its cascade are one undo step, and a refused cascade set is reported on its node", () => {
        const session = open(fixture);
        const price = nodeAt(session, "ITM Header", "Price");
        const weight = nodeAt(session, "ITM Header", "Weight");
        const count = nodeAt(session, "ITM Header", "Extended Headers Count");
        const rel = session.relationshipModel!;
        // The ITM overlay cascades nothing, so this one stands in for a format whose does: an edit of the price
        // also sets the weight, and tries to set the abilities count, which is the core's to derive.
        session.relationshipModel = {
            ...rel,
            cascade: (model, node) =>
                node.id === price
                    ? [
                          { nodeId: weight, value: 9 },
                          { nodeId: count, value: 5 },
                      ]
                    : rel.cascade(model, node),
        };
        const { changeSet, undoStep } = edit(session, price, 50);
        expect(undoStep).toBeUndefined();
        expect(changeSet.changed.slice(0, 2).map((r) => [r.id, r.rawValue])).toEqual([
            [price, 50],
            [weight, 9],
        ]);
        expect(changeSet.diagnostics[0]).toEqual({
            nodeId: count,
            severity: "warning",
            message: "extendedHeadersCount is DerivedCount and cannot be set",
        });
        expect(value(session, "ITM Header", "Weight")).toBe(9);
        call({ type: "undo", sessionId: session.id }, "structure");
        expect(bytesOf(session)).toEqual(fixture);
        expect(coreOf(session).doc.journal()).toEqual({ dirty: false, canUndo: false, canRedo: true });
    });

    test("a refused edit changes nothing, records no step and says why on the node", () => {
        const session = open(fixture);
        const icon = nodeAt(session, "ITM Header", "Inventory Icon");
        const before = value(session, "ITM Header", "Inventory Icon");
        const { changeSet, undoStep } = edit(session, icon, "TOOLONG01");
        const refusal = {
            nodeId: icon,
            severity: "warning",
            message: 'inventoryIcon = "TOOLONG01" is not up to 8 printable ASCII bytes',
        };
        expect(undoStep).toBe(false);
        expect(changeSet.diagnostics[0]).toEqual(refusal);
        expect(changeSet.changed[0]).toMatchObject({ id: icon, displayValue: before });
        expect(changeSet.dirty).toBe(false);
        expect(bytesOf(session)).toEqual(fixture);
        // The refusal outlives the debounced validate that follows the edit.
        expect(call({ type: "validate", sessionId: session.id }, "diagnostics").diagnostics).toContainEqual(refusal);
    });

    test("a value of the wrong kind is refused before it reaches the core", () => {
        const session = open(fixture);
        const price = nodeAt(session, "ITM Header", "Price");
        expect(edit(session, price, "cheap").changeSet.diagnostics[0]).toEqual({
            nodeId: price,
            severity: "warning",
            message: '"Price" takes a whole number',
        });
        expect(bytesOf(session)).toEqual(fixture);
    });

    const fixtureOps: [string, (s: EditorSession) => StructureOpRequest, string][] = [
        ["remove an ability", (s) => ({ op: "remove", entryId: entry(s, "Abilities", 0) }), "remove-ability-0"],
        [
            "move an ability down",
            (s) => ({ op: "reorder", entryId: entry(s, "Abilities", 0), direction: "down" }),
            "reorder-ability-0-down",
        ],
        [
            "move an ability up",
            (s) => ({ op: "reorder", entryId: entry(s, "Abilities", 1), direction: "up" }),
            "reorder-ability-0-down",
        ],
        [
            "duplicate an ability",
            (s) => ({ op: "duplicate", entryId: entry(s, "Abilities", 0) }),
            "duplicate-ability-0",
        ],
        [
            "insert an effect before one",
            (s) => ({ op: "insert", entryId: entry(s, "Effects", 2), position: "before" }),
            "insert-effect-before-2",
        ],
        [
            "insert an effect after its owner's last",
            (s) => ({ op: "insert", entryId: entry(s, "Effects", 0), position: "after" }),
            "add-effect-equipping",
        ],
        ["remove an effect", (s) => ({ op: "remove", entryId: entry(s, "Effects", 2) }), "remove-effect-2"],
        [
            "move an effect up within its owner",
            (s) => ({ op: "reorder", entryId: entry(s, "Effects", 2), direction: "up" }),
            "reorder-effect-2-up",
        ],
        ["duplicate an effect", (s) => ({ op: "duplicate", entryId: entry(s, "Effects", 0) }), "duplicate-effect-0"],
        [
            "add an effect to an ability",
            (s) => ({ op: "addChild", entryId: entry(s, "Abilities", 1), childSection: "Effects" }),
            "add-effect-ability-1",
        ],
        [
            "add an effect to the list, which the header owns",
            (s) => ({ op: "add", sectionId: nodeAt(s, "Effects") }),
            "add-effect-equipping",
        ],
    ];

    test.each(fixtureOps)("%s: matches the committed byte fixture", (_what, request, suffix) => {
        const session = open(fixture);
        const result = op(session, request(session));
        expect(result.undoStep).toBeUndefined();
        expect(bytesOf(session)).toEqual(expectedBytes(suffix));
    });

    test("removing an ability's effect removes that flat effect", () => {
        const session = open(fixture);
        const ability = entry(session, "Abilities", 0);
        // The ability's second effect is flat effect 2: its range is [1, 3).
        const result = op(session, { op: "removeChild", entryId: ability, childSection: "Effects", childIndex: 1 });
        expect(bytesOf(session)).toEqual(expectedBytes("remove-effect-2"));
        expect(result.selection).toBe(ability);
    });

    test.each([
        ["add", (s: EditorSession) => ({ op: "add", sectionId: nodeAt(s, "Abilities") }) as const, 2],
        [
            "insert before",
            (s: EditorSession) => ({ op: "insert", entryId: entry(s, "Abilities", 0), position: "before" }) as const,
            0,
        ],
        [
            "insert after",
            (s: EditorSession) => ({ op: "insert", entryId: entry(s, "Abilities", 0), position: "after" }) as const,
            1,
        ],
    ])("ability %s creates an ability that owns no effects", (_what, request, at) => {
        const session = open(fixture);
        const result = op(session, request(session));
        const layout = coreOf(session).doc.layout();
        expect(layout.sections.map((s) => (s.state === "readable" ? s.count : -1))).toEqual([1, 3, 4]);
        expect(layout.effectRanges.find((r) => r.ownerSection === 1 && r.ownerIndex === at)?.count).toBe(0);
        expect(value(session, "Abilities", `Ability ${at + 1}`, "Feature Block Count")).toBe(0);
        expect(result.selection).toBe(entry(session, "Abilities", at));
    });

    test.each([
        // Effect 1 opens ability 0's range; the position above it is the header's.
        ["out of the owner's range", 1, "effect 0 is outside the effects 1..3 Ability(0) owns"],
        ["above the first", 0, "Effects #1 is already first"],
    ])("an effect moved %s is refused on its entry and changes nothing", (_what, index, message) => {
        const session = open(fixture);
        const target = entry(session, "Effects", index);
        const result = op(session, { op: "reorder", entryId: target, direction: "up" });
        expect(result.undoStep).toBe(false);
        expect(result.changeSet.diagnostics[0]).toEqual({ nodeId: target, severity: "warning", message });
        expect(bytesOf(session)).toEqual(fixture);
        expect(coreOf(session).doc.journal().canUndo).toBe(false);
    });

    test("an op on a target that is no list entry is an error", () => {
        const session = open(fixture);
        const header = nodeAt(session, "ITM Header");
        expect(dispatch({ type: "structureOp", sessionId: session.id, op: { op: "remove", entryId: header } })).toEqual(
            { type: "error", message: `Node ${header} is not a list section or an entry of one` },
        );
    });

    test("undo and redo step the journal, and dirty follows it and the saved point", () => {
        const session = open(fixture);
        const price = nodeAt(session, "ITM Header", "Price");
        const original = value(session, "ITM Header", "Price");
        edit(session, price, 7);
        const undone = call({ type: "undo", sessionId: session.id }, "structure").result;
        expect(undone.changeSet.dirty).toBe(false);
        expect(value(session, "ITM Header", "Price")).toBe(original);
        expect(call({ type: "redo", sessionId: session.id }, "structure").result.changeSet.dirty).toBe(true);
        expect(value(session, "ITM Header", "Price")).toBe(7);
        call({ type: "markSaved", sessionId: session.id }, "saved");
        expect(call({ type: "getWindow", sessionId: session.id, start: 0, end: 1 }, "window").dirty).toBe(false);
        expect(call({ type: "undo", sessionId: session.id }, "structure").result.changeSet.dirty).toBe(true);
        // With nothing left to undo, the current state.
        expect(call({ type: "undo", sessionId: session.id }, "structure").result.changeSet.dirty).toBe(true);
    });

    test("a JSON snapshot loads back as one undo step", () => {
        const session = open(fixture);
        const { json } = call({ type: "snapshot", sessionId: session.id }, "snapshot");
        edit(session, nodeAt(session, "ITM Header", "Price"), 3);
        const edited = bytesOf(session);
        const { result } = call({ type: "loadJson", sessionId: session.id, json }, "opened");
        expect(result.sessionId).toBe(session.id);
        expect(bytesOf(session)).toEqual(fixture);
        expect(value(session, "ITM Header", "Price")).not.toBe(3);
        call({ type: "undo", sessionId: session.id }, "structure");
        expect(bytesOf(session)).toEqual(edited);
    });

    test("a JSON snapshot of another format is refused and changes nothing", () => {
        const session = open(fixture);
        const response = dispatch({ type: "loadJson", sessionId: session.id, json: '{"format":"spl"}' });
        expect(response.type).toBe("error");
        expect(bytesOf(session)).toEqual(fixture);
    });

    test("JSON load preserves raw string bytes that ordinary edits refuse", () => {
        const bytes = new Uint8Array(fixture);
        bytes.set([65, 0, 255], 0x3a);
        const session = open(bytes);
        const { json } = call({ type: "snapshot", sessionId: session.id }, "snapshot");
        edit(session, nodeAt(session, "ITM Header", "Inventory Icon"), "SW1H01");
        call({ type: "loadJson", sessionId: session.id, json }, "opened");
        expect(bytesOf(session)).toEqual(bytes);
        call({ type: "undo", sessionId: session.id }, "structure");
        expect(value(session, "ITM Header", "Inventory Icon")).toBe("SW1H01");
    });

    test("validate puts the core's finding on the node its path names", () => {
        const session = open(fixture);
        const attackType = nodeAt(session, "Abilities", "Ability 2", "Attack Type");
        const target = nodeAt(session, "Effects", "Effect 2", "Target");
        edit(session, attackType, 200);
        edit(session, target, 99);
        const { diagnostics } = call({ type: "validate", sessionId: session.id }, "diagnostics");
        expect(diagnostics.slice(0, 2)).toEqual([
            {
                nodeId: attackType,
                severity: "warning",
                message: "attackType = 200 is none of the 5 values its enum lists",
            },
            { nodeId: target, severity: "warning", message: "target = 99 is none of the 10 values its enum lists" },
        ]);
    });

    test("a file whose abilities lie past its end opens with readable fields editable", () => {
        const session = open(truncated());
        const message = "2 abilities of 0x38 bytes at 0x1000 extend past the end of the file (0x1a2)";
        expect(session.model.parseResult.errors).toEqual([message]);
        expect(session.model.childrenByParent.get(nodeAt(session, "Abilities"))).toBeUndefined();
        // Fields of the readable sections stay editable.
        edit(session, nodeAt(session, "ITM Header", "Price"), 11);
        expect(coreOf(session).doc.get(0, 0, "price")).toEqual({ kind: "int", value: 11 });
        const add = op(session, { op: "add", sectionId: nodeAt(session, "Effects") });
        expect(add.undoStep).toBe(false);
        expect(add.changeSet.diagnostics[0]?.message).toBe(
            "Abilities could not be read, so the file cannot be re-laid out",
        );
        expect(call({ type: "validate", sessionId: session.id }, "diagnostics").diagnostics).toContainEqual({
            nodeId: nodeAt(session, "Abilities"),
            severity: "error",
            message,
        });
        expect(dispatch({ type: "serialize", sessionId: session.id })).toEqual({
            type: "error",
            message: `The file cannot be saved: ${message}`,
        });
        expect(dispatch({ type: "snapshot", sessionId: session.id })).toEqual({
            type: "error",
            message: "No JSON snapshot: the abilities could not be read",
        });
    });

    test("a spellbook edit on a core session is an error, not a change behind the core", () => {
        const session = open(fixture);
        expect(
            dispatch({ type: "spellbookEdit", sessionId: session.id, op: { op: "removeOrphan", memorizedIndex: 0 } }),
        ).toEqual({ type: "error", message: "ITM files have no spellbook to edit" });
    });

    test("closing the session frees its document in the core", () => {
        const session = open(fixture);
        const { doc } = coreOf(session);
        dispatch({ type: "close", sessionId: session.id });
        expect(() => doc.bytes()).toThrow(CoreError);
        expect(() => doc.bytes()).toThrow(expect.objectContaining({ status: Status.BadHandle }));
    });

    test("a trap of the module is told apart from any other error", () => {
        // Node provides the global; this package's lib has no WebAssembly declarations.
        const wasm = (globalThis as unknown as { WebAssembly: { RuntimeError: new (m: string) => Error } }).WebAssembly;
        expect(isCoreTrap(new wasm.RuntimeError("unreachable"))).toBe(true);
        expect(isCoreTrap(new CoreError(Status.BadInput, "bad"))).toBe(false);
    });
});
