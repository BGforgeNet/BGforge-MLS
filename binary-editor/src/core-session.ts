/**
 * The requests that change or write a document the format core holds. Each goes to the core, then rebuilds the
 * model from the core's bytes, so every reader of the model (window, layout, relationship overlay) sees the
 * accepted values. A request the core refuses changes nothing and says why on the node it targeted.
 */
import { formatAdapterRegistry, type ParsedField } from "@bgforge/binary";
import type { Diagnostic as CoreDiagnostic, EffectRange, Op, Outcome } from "@bgforge/binary/core";
import { applyCoreSpellbook, memorizationRanges } from "./core-spellbook";
import type { SpellbookEditOp } from "./spellbook-ops";
import {
    coreDiagnostics,
    coreParseResult,
    effectAddDisabledReason,
    fieldAddress,
    sectionId,
    sectionOfGroup,
    snapshotDisabledReason,
    type CoreState,
} from "./core-doc";
import { editableFieldNode, fieldChangeSet } from "./edit";
import { assertNotLocked, buildModel, type FlatNode } from "./model";
import type { EditorSession } from "./session";
import {
    buildChangeSet,
    postOpSelection,
    resolveTarget,
    type ResolvedTarget,
    type StructureOpRequest,
} from "./structure-ops";
import type { Diagnostic, EditResult, NodeId, StructureResult } from "./types";

const encoder = new TextEncoder();

function messages(diagnostics: readonly CoreDiagnostic[]): string {
    return diagnostics.map((d) => d.message).join("; ");
}

/**
 * Rebuilds the model from the core's bytes. A field edit keeps the tree's shape, and with it the node ids, so it
 * keeps the expanded groups; a structure change starts collapsed, as the TypeScript path does.
 */
function rebuild(
    session: EditorSession,
    core: CoreState,
    keepExpanded: boolean,
    diagnostics: readonly CoreDiagnostic[] = [],
): void {
    const expanded = session.model.expanded;
    session.model = buildModel(coreParseResult(core, diagnostics));
    if (keepExpanded) session.model.expanded = expanded;
}

function syncDirty(session: EditorSession, core: CoreState): void {
    session.dirty = core.doc.journal().dirty;
}

function refusal(nodeId: NodeId, message: string): Diagnostic {
    return { nodeId, severity: "warning", message };
}

function nodeById(session: EditorSession, nodeId: NodeId): FlatNode | undefined {
    const index = session.model.byId.get(nodeId);
    return index === undefined ? undefined : session.model.nodes[index];
}

/** Sets a field node to `value` in the core; the messages say why it was refused, none when it was set. */
function setNode(session: EditorSession, core: CoreState, node: FlatNode, value: number | string): string[] {
    const at = fieldAddress(core, session.model, node);
    if (at === undefined) throw new Error(`"${node.name}" is not a field the format core addresses`);
    // A field node's source is a ParsedField by construction in `buildModel`.
    const field = node.source as ParsedField;
    const whole = typeof value === "number" && Number.isInteger(value);
    if (at.element !== undefined) {
        if (!whole) return [`"${node.name}" takes a whole number`];
        const current = core.doc.get(at.section, at.index, at.key);
        if (current.kind !== "ints") throw new Error(`"${node.name}" is not an element of an array field`);
        const values = [...current.values];
        values[at.element] = value;
        return outcomeMessages(core.doc.set(at.section, at.index, at.key, { kind: "ints", values }));
    }
    if (field.type === "string") {
        if (typeof value !== "string") return [`"${node.name}" takes text`];
        // UTF-8 keeps ASCII as is and any other character as bytes the core refuses as outside the field's charset.
        const bytes = [...encoder.encode(value)];
        return outcomeMessages(core.doc.set(at.section, at.index, at.key, { kind: "chars", bytes }));
    }
    if (!whole) return [`"${node.name}" takes a whole number`];
    return outcomeMessages(core.doc.set(at.section, at.index, at.key, { kind: "int", value }));
}

function outcomeMessages(outcome: Outcome<unknown>): string[] {
    return outcome.ok ? [] : outcome.diagnostics.map((d) => d.message);
}

/**
 * The field and each value the relationship overlay cascades from it, as one undo step. A refused set leaves its
 * node as it was and reports why on that node; when the field itself is refused, nothing changes at all.
 */
export function editCoreField(
    session: EditorSession,
    core: CoreState,
    nodeId: NodeId,
    value: number | string,
): EditResult {
    const node = editableFieldNode(session.model, nodeId);
    const refusals: Diagnostic[] = [];
    const cascaded: NodeId[] = [];
    let changed = false;
    core.doc.group(() => {
        const refused = setNode(session, core, node, value);
        refusals.push(...refused.map((m) => refusal(nodeId, m)));
        if (refused.length > 0) return;
        changed = true;
        const rel = session.relationshipModel;
        if (rel === undefined) return;
        // The overlay reads the edited value off the model, so it sees the core's accepted one.
        rebuild(session, core, true);
        const edited = nodeById(session, nodeId);
        for (const { nodeId: cid, value: cval } of edited ? rel.cascade(session.model, edited) : []) {
            const cnode = nodeById(session, cid);
            if (cnode?.kind !== "field") continue;
            const cascadeRefused = setNode(session, core, cnode, cval);
            refusals.push(...cascadeRefused.map((m) => refusal(cid, m)));
            if (cascadeRefused.length === 0) cascaded.push(cid);
        }
    });
    rebuild(session, core, true);
    syncDirty(session, core);
    core.refusals = refusals;
    const present = (ids: readonly NodeId[]) => ids.flatMap((id) => nodeById(session, id) ?? []);
    const [edited = node] = present([nodeId]);
    const changeSet = fieldChangeSet(session, edited, present(cascaded), refusals);
    return changed ? { changeSet } : { changeSet, undoStep: false };
}

/** The effect range holding flat effect `index`. */
function childRanges(core: CoreState): readonly EffectRange[] {
    return core.sections.includes("spellMemInfo") ? memorizationRanges(core.doc) : core.doc.layout().effectRanges;
}

/** The core op a structure-op request asks for, or why there is none. */
function coreOp(core: CoreState, req: StructureOpRequest, target: ResolvedTarget): Op | string {
    const { arrayPath, index } = target;
    const where = arrayPath.join(" / ");
    // A list section is a top-level group; an entry nested deeper (a slot group in a record) is no record.
    const [group, ...nested] = arrayPath;
    const section = group === undefined || nested.length > 0 ? undefined : sectionOfGroup(core, group);
    if (section === undefined || section === "header" || core.tree.scalarRecords?.has(section))
        return `${where} is not a list of records`;
    const id = sectionId(core, section);
    const creature = core.sections.includes("spellMemInfo");
    const childSection = creature ? "memorizedSpells" : "effects";
    const effects = sectionId(core, childSection);
    const entry = `${where} #${index + 1}`;
    const ownsEffects =
        section === (creature ? "spellMemInfo" : "abilities") &&
        "childSection" in req &&
        req.childSection === core.tree.groups[childSection];
    switch (req.op) {
        case "add":
            if (creature)
                return section === childSection
                    ? "A memorized spell needs an owning entry"
                    : { op: "add", section: id };
            // An effect added to the list, not to an ability, is one of the header's own.
            return section === "abilities"
                ? { op: "add", section: id }
                : { op: "addChild", ownerSection: sectionId(core, "header"), ownerIndex: 0, section: effects };
        case "insert": {
            const after = req.position === "after" ? 1 : 0;
            if (section === "abilities" || (creature && section !== childSection))
                return { op: "insert", section: id, at: index + after };
            // The new effect joins the owner of the effect it is placed beside.
            const range = childRanges(core).find((r) => index >= r.start && index < r.start + r.count);
            if (range === undefined) return `${entry} belongs to no owner`;
            const { ownerSection, ownerIndex, start } = range;
            return { op: "insertChild", ownerSection, ownerIndex, section: effects, at: index - start + after };
        }
        case "remove":
            return { op: "remove", section: id, index };
        case "duplicate":
            return { op: "duplicate", section: id, index };
        case "reorder": {
            const to = req.direction === "up" ? index - 1 : index + 1;
            return to < 0 ? `${entry} is already first` : { op: "reorder", section: id, index, to };
        }
        case "addChild":
            if (!ownsEffects) return `${entry} has no ${req.childSection} list`;
            return { op: "addChild", ownerSection: id, ownerIndex: index, section: effects };
        case "removeChild": {
            if (!ownsEffects) return `${entry} has no ${req.childSection} list`;
            const range = childRanges(core).find((r) => r.ownerSection === id && r.ownerIndex === index);
            if (range === undefined || req.childIndex < 0 || req.childIndex >= range.count) {
                return `${entry} has no effect #${req.childIndex + 1}`;
            }
            return { op: "remove", section: effects, index: range.start + req.childIndex };
        }
    }
}

export function coreStructureOp(session: EditorSession, core: CoreState, req: StructureOpRequest): StructureResult {
    const targetId = req.op === "add" ? req.sectionId : req.entryId;
    // As for a field edit: the host rejects a locked target itself, whatever the webview allowed.
    assertNotLocked(session.model, targetId);
    const target = resolveTarget(session, req);
    if (target === undefined) throw new Error(`Node ${targetId} is not a list section or an entry of one`);
    const op = coreOp(core, req, target);
    const addRefusal =
        session.parserId === "cre" ||
        (typeof op !== "string" && op.op === "addChild" && op.section === sectionId(core, "effects"))
            ? effectAddDisabledReason(session.model.parseResult)
            : undefined;
    const refused =
        addRefusal !== undefined ? [addRefusal] : typeof op === "string" ? [op] : outcomeMessages(core.doc.op(op));
    if (refused.length > 0) {
        core.refusals = refused.map((m) => refusal(targetId, m));
        const changeSet = buildChangeSet(session, session.dirty);
        return {
            changeSet: { ...changeSet, diagnostics: [...core.refusals, ...changeSet.diagnostics] },
            undoStep: false,
        };
    }
    core.refusals = [];
    rebuild(session, core, false);
    syncDirty(session, core);
    return { changeSet: buildChangeSet(session, session.dirty), selection: postOpSelection(session, req, target) };
}

/** A compound spellbook edit is prepared on a temporary core document and committed as one byte state. */
export function coreSpellbookEdit(session: EditorSession, core: CoreState, op: SpellbookEditOp): StructureResult {
    if (session.parserId !== "cre")
        throw new Error(`${session.parserId.toUpperCase()} files have no spellbook to edit`);
    const result = applyCoreSpellbook(session, core, op);
    if (!result.ok) {
        core.refusals = coreDiagnostics(core, session.model, result.diagnostics);
        const changeSet = buildChangeSet(session, session.dirty);
        return {
            changeSet: { ...changeSet, diagnostics: [...core.refusals, ...changeSet.diagnostics] },
            undoStep: false,
        };
    }
    if (!result.value) return { changeSet: buildChangeSet(session, session.dirty), undoStep: false };
    core.refusals = [];
    rebuild(session, core, false);
    syncDirty(session, core);
    return { changeSet: buildChangeSet(session, session.dirty) };
}

/** Undo or redo one journal step; with nothing to step to, the current state. */
export function stepCore(session: EditorSession, core: CoreState, step: "undo" | "redo"): StructureResult {
    const outcome = step === "undo" ? core.doc.undo() : core.doc.redo();
    // The core refuses a step only when there is none, and then says nothing; anything it says is a fault.
    if (!outcome.ok && outcome.diagnostics.length > 0) {
        throw new Error(`Could not ${step}: ${messages(outcome.diagnostics)}`);
    }
    if (outcome.ok) {
        core.refusals = [];
        rebuild(session, core, false);
    }
    syncDirty(session, core);
    return { changeSet: buildChangeSet(session, session.dirty) };
}

/** The document encoded for saving; throws with every error the core refused it for. */
export function writeCore(core: CoreState): Uint8Array {
    const written = core.doc.write();
    if (!written.ok) throw new Error(`The file cannot be saved: ${messages(written.diagnostics)}`);
    return written.value;
}

/** The core's findings, each on its node, after the last refusal and before the relationship constraints. */
export function validateCore(session: EditorSession, core: CoreState): Diagnostic[] {
    return [
        ...core.refusals,
        ...coreDiagnostics(core, session.model, core.doc.validate()),
        ...(session.relationshipModel ? session.relationshipModel.constraints(session.model) : []),
    ];
}

/** The canonical JSON snapshot; refused while a section is unreadable, which the snapshot would silently drop. */
export function snapshotCore(session: EditorSession, _core: CoreState): string {
    const reason = snapshotDisabledReason(session.model.parseResult);
    if (reason !== undefined) throw new Error(reason);
    const adapter = formatAdapterRegistry.get(session.parserId);
    if (!adapter) throw new Error(`No format adapter for ${session.parserId}`);
    return adapter.createJsonSnapshot(session.model.parseResult);
}

/** Replaces the document with a JSON snapshot's bytes, as one undo step. */
export function loadCoreJson(session: EditorSession, core: CoreState, json: string): void {
    const adapter = formatAdapterRegistry.get(session.parserId);
    if (!adapter) throw new Error(`No format adapter for ${session.parserId}`);
    // Throws on malformed or wrong-format JSON before the core is called, so a failed load changes nothing.
    const { bytes } = adapter.loadJsonSnapshot(json, session.parseOptions);
    if (bytes === undefined) throw new Error(`The ${session.parserId} snapshot loader returned no bytes`);
    const replaced = core.doc.replaceBytes(bytes);
    if (!replaced.ok) throw new Error(`The JSON snapshot did not load: ${messages(replaced.diagnostics)}`);
    core.refusals = [];
    rebuild(session, core, false, replaced.value.diagnostics);
    syncDirty(session, core);
}

/** Records the current state as the saved one: `dirty` is false until the document next moves off it. */
export function markCoreSaved(session: EditorSession, core: CoreState): void {
    core.doc.markSaved();
    syncDirty(session, core);
}
