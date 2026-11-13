/** Compound creature edits, prepared in the core before one journal commit. */
import type { CoreDoc, Diagnostic, EffectRange, Outcome } from "@bgforge/binary/core";
import { assertNotLocked } from "./model";
import { childGroups, findGroup } from "./relationship/model-helpers";
import type { CoreState } from "./core-doc";
import type { EditorSession } from "./session";
import type { SpellbookEditOp } from "./spellbook-ops";
import { projectSpellbook, type SpellbookView } from "./spellbook";

const KNOWN = 1;
const OWNERS = 2;
const MEMORIZED = 3;
const encoder = new TextEncoder();

/** Probe repair operations against the same rules that commit them. */
export function projectCoreSpellbook(session: EditorSession, core: CoreState): SpellbookView {
    const view = projectSpellbook(session.model);
    const group = findGroup(session.model, "Spell Memorization Info");
    const owners = group ? childGroups(session.model, group) : [];
    return {
        ...view,
        types: view.types.map((type) => ({
            ...type,
            levels: type.levels.map((level) => {
                if (!level.flagged || level.ownerNodeId === undefined) return level;
                const index = owners.findIndex((owner) => owner.id === level.ownerNodeId);
                if (view.structureDisabledReason || index === -1) return { ...level, removeDisabled: true };
                const opened = core.runtime.open(core.doc.bytes(), "cre");
                if (!opened.ok) return { ...level, removeDisabled: true };
                try {
                    return {
                        ...level,
                        removeDisabled: !opened.value.op({ op: "remove", section: OWNERS, index }).ok,
                    };
                } finally {
                    opened.value.free();
                }
            }),
        })),
    };
}

function number(doc: CoreDoc, section: number, index: number, field: string): number {
    const value = doc.get(section, index, field);
    if (value.kind !== "int") throw new Error(`Expected integer ${field}`);
    return value.value;
}

export function memorizationRanges(doc: CoreDoc): EffectRange[] {
    const owners = doc.layout().sections[OWNERS];
    return owners?.state !== "readable"
        ? []
        : Array.from({ length: owners.count }, (_, ownerIndex) => ({
              ownerSection: OWNERS,
              ownerIndex,
              start: number(doc, OWNERS, ownerIndex, "firstMemorizedSpellIndex"),
              count: number(doc, OWNERS, ownerIndex, "memorizedSpellCount"),
          }));
}

class RefusedError extends Error {
    readonly diagnostics: readonly Diagnostic[];
    constructor(diagnostics: readonly Diagnostic[]) {
        super(diagnostics.map((d) => d.message).join("; "));
        this.name = "RefusedError";
        this.diagnostics = diagnostics;
    }
}
function take<T>(result: Outcome<T>): T {
    if (!result.ok) throw new RefusedError(result.diagnostics);
    return result.value;
}
function fail(message: string): never {
    throw new RefusedError([{ code: "wrong-kind", severity: "error", message }]);
}

function mutate(doc: CoreDoc, op: SpellbookEditOp, ownerIndex: number): boolean {
    const setNumber = (section: number, index: number, field: string, value: number) =>
        take(doc.set(section, index, field, { kind: "int", value }));
    const setSpell = (section: number, index: number, text: string) =>
        take(doc.set(section, index, "spell", { kind: "chars", bytes: [...encoder.encode(text)] }));
    switch (op.op) {
        case "memorize": {
            if (ownerIndex < 0) return false;
            const count = number(doc, OWNERS, ownerIndex, "memorizedSpellCount");
            const base = number(doc, OWNERS, ownerIndex, "numMemorizable");
            const effective = number(doc, OWNERS, ownerIndex, "numMemorizableEffective");
            const index = take(doc.op({ op: "addChild", section: MEMORIZED, ownerSection: OWNERS, ownerIndex })).index;
            if (index === undefined) throw new Error("Memorization did not return its new record");
            setSpell(MEMORIZED, index, op.resref);
            setNumber(MEMORIZED, index, "memorizedFlags", 1);
            if (count + 1 > effective) {
                setNumber(OWNERS, ownerIndex, "numMemorizable", base + 1);
                setNumber(OWNERS, ownerIndex, "numMemorizableEffective", effective + 1);
            }
            return true;
        }
        case "addKnown": {
            const index = take(doc.op({ op: "add", section: KNOWN })).index;
            if (index === undefined) throw new Error("Known spell addition did not return its new record");
            setNumber(KNOWN, index, "spellType", op.spellType);
            setNumber(KNOWN, index, "spellLevel", op.spellLevel);
            setSpell(KNOWN, index, op.resref);
            return true;
        }
        case "addLevel": {
            if (
                memorizationRanges(doc).some(
                    ({ ownerIndex: i }) =>
                        number(doc, OWNERS, i, "spellType") === op.spellType &&
                        number(doc, OWNERS, i, "spellLevel") === op.spellLevel,
                )
            )
                return false;
            const index = take(doc.op({ op: "add", section: OWNERS })).index;
            if (index === undefined) throw new Error("Memorization addition did not return its new record");
            setNumber(OWNERS, index, "spellType", op.spellType);
            setNumber(OWNERS, index, "spellLevel", op.spellLevel);
            setNumber(OWNERS, index, "numMemorizable", 1);
            setNumber(OWNERS, index, "numMemorizableEffective", 1);
            return true;
        }
        case "removeOrphan":
            if (
                memorizationRanges(doc).some(
                    (r) => op.memorizedIndex >= r.start && op.memorizedIndex < r.start + r.count,
                )
            )
                fail("This memorized spell has an owner");
            take(doc.op({ op: "remove", section: MEMORIZED, index: op.memorizedIndex }));
            return true;
    }
}

export function applyCoreSpellbook(session: EditorSession, core: CoreState, op: SpellbookEditOp): Outcome<boolean> {
    if (session.parserId !== "cre")
        return {
            ok: false,
            diagnostics: [
                {
                    code: "wrong-kind",
                    severity: "error",
                    message: `${session.parserId.toUpperCase()} files have no spellbook to edit`,
                },
            ],
        };
    let ownerIndex = -1;
    if (op.op === "memorize") {
        assertNotLocked(session.model, op.ownerNodeId);
        const group = findGroup(session.model, "Spell Memorization Info");
        ownerIndex = group ? childGroups(session.model, group).findIndex((n) => n.id === op.ownerNodeId) : -1;
    }
    const opened = core.runtime.open(core.doc.bytes(), "cre");
    if (!opened.ok) return opened;
    const temporary = opened.value;
    try {
        if (!mutate(temporary, op, ownerIndex)) return { ok: true, value: false };
        take(core.doc.replaceBytes(temporary.bytes()));
        return { ok: true, value: true };
    } catch (error) {
        if (error instanceof RefusedError) return { ok: false, diagnostics: error.diagnostics };
        throw error;
    } finally {
        temporary.free();
    }
}
