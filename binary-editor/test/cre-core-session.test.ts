/** Creature edits through the real core and worker protocol. */
import fs from "node:fs";
import path from "node:path";
import { afterEach, describe, expect, test } from "vitest";
import { dispatch, type Request, type Response } from "../src/protocol";
import { sessionStore, type EditorSession } from "../src/session";
import { fieldAddress } from "../src/core-doc";
import { projectSpellbook } from "../src/spellbook";
import { buildLayout } from "../src/layout";
import type { SpellbookEditOp } from "../src/spellbook-ops";

const fixture = new Uint8Array(
    fs.readFileSync(path.resolve(import.meta.dirname, "../../crates/formats-ie/tests/fixtures/four-items.cre")),
);
const opened: string[] = [];
function call<T extends Response["type"]>(request: Request, type: T): Extract<Response, { type: T }> {
    const response = dispatch(request);
    if (response.type !== type) throw new Error(JSON.stringify(response));
    return response as Extract<Response, { type: T }>;
}
function open(bytes: Uint8Array = fixture): EditorSession {
    const { result } = call({ type: "open", uri: "file:///fixture.cre", bytes }, "opened");
    const session = sessionStore.get(result.sessionId);
    if (!session?.core) throw new Error(`CRE did not open in the core: ${JSON.stringify(result)}`);
    opened.push(session.id);
    return session;
}
function field(session: EditorSession, section: number, index: number, key: string, element?: number): string {
    const node = session.model.nodes.find((n) => {
        if (n.kind !== "field" || !session.core) return false;
        const at = fieldAddress(session.core, session.model, n);
        return at?.section === section && at.index === index && at.key === key && at.element === element;
    });
    if (!node) throw new Error(`No field ${section}/${index}/${key}/${element}`);
    return node.id;
}
function entry(session: EditorSession, group: string, index: number): string {
    const parent = session.model.nodes.find((n) => n.depth === 0 && n.name === group);
    const child = parent && session.model.childrenByParent.get(parent.id)?.[index];
    if (child === undefined) throw new Error(`No entry ${group}/${index}`);
    return session.model.nodes[child]!.id;
}
function spellbook(session: EditorSession, op: SpellbookEditOp) {
    return call({ type: "spellbookEdit", sessionId: session.id, op }, "structure").result;
}
const bytes = (s: EditorSession) => call({ type: "serialize", sessionId: s.id }, "serialized").bytes;
afterEach(() => {
    for (const sessionId of opened.splice(0)) dispatch({ type: "close", sessionId });
});

describe("CRE core editor", () => {
    test("slot fields, packed parts and sound-array elements address their exact bytes", () => {
        const s = open();
        const before = bytes(s);
        call({ type: "editField", sessionId: s.id, nodeId: field(s, 6, 9, "value"), value: -1 }, "edited");
        expect(s.core!.doc.get(6, 9, "value")).toEqual({ kind: "int", value: -1 });
        call({ type: "undo", sessionId: s.id }, "structure");
        expect(bytes(s)).toEqual(before);
        call({ type: "editField", sessionId: s.id, nodeId: field(s, 0, 0, "proficiency1Active"), value: 3 }, "edited");
        expect(bytes(s)[0x6e]).toBe(3);
        call({ type: "editField", sessionId: s.id, nodeId: field(s, 0, 0, "soundSlots", 3), value: 42 }, "edited");
        expect(s.core!.doc.get(0, 0, "soundSlots")).toMatchObject({ values: expect.arrayContaining([42]) });
    });
    test("spellbook presets form one undo step and invalid presets leave history unchanged", () => {
        const s = open();
        spellbook(s, { op: "addLevel", spellType: 1, spellLevel: 0 });
        const once = bytes(s);
        expect(spellbook(s, { op: "addLevel", spellType: 1, spellLevel: 0 }).undoStep).toBe(false);
        expect(bytes(s)).toEqual(once);
        spellbook(s, { op: "addKnown", spellType: 1, spellLevel: 0, resref: "SPWI101" });
        const before = bytes(s);
        spellbook(s, { op: "memorize", ownerNodeId: entry(s, "Spell Memorization Info", 0), resref: "SPWI101" });
        expect(s.core!.doc.get(3, 0, "spell")).toEqual({ kind: "chars", bytes: [...Buffer.from("SPWI101")] });
        expect(s.core!.doc.get(3, 0, "memorizedFlags")).toEqual({ kind: "int", value: 1 });
        const after = bytes(s);
        call({ type: "undo", sessionId: s.id }, "structure");
        expect(bytes(s)).toEqual(before);
        call({ type: "redo", sessionId: s.id }, "structure");
        expect(bytes(s)).toEqual(after);
        const history = s.core!.doc.journal();
        const refused = spellbook(s, {
            op: "memorize",
            ownerNodeId: entry(s, "Spell Memorization Info", 0),
            resref: "TOO_LONG_FOR_RESREF",
        });
        expect(refused.undoStep).toBe(false);
        expect(refused.changeSet.diagnostics.length).toBeGreaterThan(0);
        expect(bytes(s)).toEqual(after);
        expect(s.core!.doc.journal()).toEqual(history);
    });
    test("item edits relink slots and list operations pass through the core", () => {
        const s = open();
        call(
            {
                type: "structureOp",
                sessionId: s.id,
                op: { op: "insert", entryId: entry(s, "Items", 0), position: "after" },
            },
            "structure",
        );
        expect(s.core!.doc.get(6, 9, "value")).toEqual({ kind: "int", value: 2 });
        call(
            { type: "structureOp", sessionId: s.id, op: { op: "duplicate", entryId: entry(s, "Effects", 0) } },
            "structure",
        );
        expect(s.core!.doc.layout().sections[4]).toMatchObject({ count: 2 });
        call(
            {
                type: "structureOp",
                sessionId: s.id,
                op: { op: "reorder", entryId: entry(s, "Effects", 0), direction: "down" },
            },
            "structure",
        );
        call(
            { type: "structureOp", sessionId: s.id, op: { op: "remove", entryId: entry(s, "Effects", 0) } },
            "structure",
        );
        expect(s.core!.doc.layout().sections[4]).toMatchObject({ count: 1 });
    });
    test("damaged counts keep readable edits saveable and can be normalized", () => {
        const s = open();
        spellbook(s, { op: "addLevel", spellType: 1, spellLevel: 0 });
        spellbook(s, { op: "memorize", ownerNodeId: entry(s, "Spell Memorization Info", 0), resref: "SPWI101" });
        const damaged = bytes(s);
        const view = new DataView(damaged.buffer, damaged.byteOffset, damaged.byteLength);
        view.setUint32(view.getUint32(0x2a8, true) + 12, 400, true);
        const d = open(damaged);
        expect(d.model.parseResult.errors?.length).toBeGreaterThan(0);
        const book = call({ type: "getSpellbook", sessionId: d.id }, "spellbook").view;
        expect(book.types.flatMap((type) => type.levels).find((level) => level.flagged)?.removeDisabled).toBe(false);
        call({ type: "editField", sessionId: d.id, nodeId: field(d, 0, 0, "goldCarried"), value: 7 }, "edited");
        expect(bytes(d).length).toBe(damaged.length);
        call({ type: "editField", sessionId: d.id, nodeId: field(d, 2, 0, "memorizedSpellCount"), value: 1 }, "edited");
        expect(d.core!.doc.validate().some((finding) => finding.code === "memorization-partition")).toBe(false);
    });
    test("duplicate memorization rows retain a safe remove repair", () => {
        const s = open();
        spellbook(s, { op: "addLevel", spellType: 1, spellLevel: 0 });
        call(
            {
                type: "structureOp",
                sessionId: s.id,
                op: { op: "duplicate", entryId: entry(s, "Spell Memorization Info", 0) },
            },
            "structure",
        );
        const view = call({ type: "getSpellbook", sessionId: s.id }, "spellbook").view;
        const flagged = view.types.flatMap((type) => type.levels).filter((level) => level.flagged);
        expect(flagged.length).toBeGreaterThan(0);
        expect(flagged.every((level) => level.removeDisabled === false)).toBe(true);
        call(
            {
                type: "structureOp",
                sessionId: s.id,
                op: { op: "remove", entryId: entry(s, "Spell Memorization Info", 0) },
            },
            "structure",
        );
        expect(
            call({ type: "getSpellbook", sessionId: s.id }, "spellbook")
                .view.types.flatMap((type) => type.levels)
                .some((level) => level.flagged),
        ).toBe(false);
    });
    test("truncated sections lock controls and refuse writes", () => {
        const damaged = fixture.slice(0, 730);
        const s = open(damaged);
        expect(s.model.parseResult.unreadableSections?.length).toBeGreaterThan(0);
        expect(projectSpellbook(s.model).structureDisabledReason).toBeDefined();
        const sections = Object.values(buildLayout("cre", s.model).layout?.sections ?? {});
        expect(sections.length).toBeGreaterThan(0);
        expect(sections.every((section) => !section.canAdd && !section.canModify)).toBe(true);
        call({ type: "editField", sessionId: s.id, nodeId: field(s, 0, 0, "goldCarried"), value: 7 }, "edited");
        expect(dispatch({ type: "serialize", sessionId: s.id }).type).toBe("error");
        call({ type: "undo", sessionId: s.id }, "structure");
        expect(s.core!.doc.bytes()).toEqual(damaged);
    });
});
