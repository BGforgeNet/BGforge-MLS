import { formatAdapterRegistry, loadBinaryJsonSnapshot, type ParseOptions } from "@bgforge/binary";
import { closeSession, openSession, sessionStore, type EditorSession } from "./session";
import { buildModel, setExpanded } from "./model";
import { buildLayout } from "./layout";
import { DEFAULT_WINDOW, getChildren, getWindow } from "./window";
import { editField } from "./edit";
import { buildChangeSet, structureOp, undo as doUndo, redo as doRedo, type StructureOpRequest } from "./structure-ops";
import type { SpellbookEditOp } from "./spellbook-ops";
import { serializeSession } from "./serialize";
import { validate } from "./validate";
import { projectSpellbook, type SpellbookView } from "./spellbook";
import { projectCoreSpellbook } from "./core-spellbook";
import { projectEffectTree, type EffectTreeView } from "./effect-tree";
import { isCoreTrap, snapshotDisabledReason } from "./core-doc";
import {
    coreStructureOp,
    coreSpellbookEdit,
    editCoreField,
    loadCoreJson,
    markCoreSaved,
    snapshotCore,
    stepCore,
    validateCore,
} from "./core-session";
import type { EditResult, NodeId, OpenResult, Row, SessionId, StructureResult } from "./types";

export type Request =
    | {
          type: "open";
          uri: string;
          bytes: Uint8Array;
          options?: ParseOptions;
          /** IE engine key of the game this record came from, where the host knows one. */ engine?: string;
      }
    | { type: "close"; sessionId: SessionId }
    | { type: "getWindow"; sessionId: SessionId; start: number; end: number }
    | { type: "expand"; sessionId: SessionId; nodeId: string; expanded: boolean }
    | { type: "editField"; sessionId: SessionId; nodeId: string; value: number | string }
    | { type: "structureOp"; sessionId: SessionId; op: StructureOpRequest }
    | { type: "spellbookEdit"; sessionId: SessionId; op: SpellbookEditOp }
    | { type: "undo"; sessionId: SessionId }
    | { type: "redo"; sessionId: SessionId }
    | { type: "serialize"; sessionId: SessionId }
    | { type: "validate"; sessionId: SessionId }
    | { type: "snapshot"; sessionId: SessionId }
    /**
     * Re-project the session's fields with no edit behind it.
     *
     * For a change OUTSIDE the model that alters what its numbers mean: a game opening gives every strref,
     * IDS slot and gradient a name it did not have. Answers with the same changeSet a structure op does, so
     * the host has one refresh path rather than a second one that can drift.
     */
    | { type: "reproject"; sessionId: SessionId }
    | { type: "getChildren"; sessionId: SessionId; nodeId: NodeId | null; start: number; end: number }
    | { type: "getSpellbook"; sessionId: SessionId }
    | { type: "getEffectTree"; sessionId: SessionId }
    | { type: "loadJson"; sessionId: SessionId; json: string }
    /** The host wrote the session's bytes to the file: the current state is the saved one. */
    | { type: "markSaved"; sessionId: SessionId };

export type Response =
    | { type: "opened"; result: OpenResult }
    | { type: "closed" }
    | { type: "window"; rows: Row[]; dirty: boolean }
    | { type: "edited"; result: EditResult }
    | { type: "structure"; result: StructureResult }
    | { type: "serialized"; bytes: Uint8Array }
    | { type: "diagnostics"; diagnostics: ReturnType<typeof validate> }
    | { type: "snapshot"; json: string }
    | { type: "children"; parentId: NodeId | null; rows: Row[]; total: number }
    | { type: "spellbook"; view: SpellbookView }
    | { type: "effectTree"; view: EffectTreeView }
    | { type: "saved" }
    | { type: "error"; message: string };

function need(sessionId: SessionId): EditorSession {
    const s = sessionStore.get(sessionId);
    if (!s) throw new Error(`Unknown session ${sessionId}`);
    return s;
}

function reopenResult(s: EditorSession): OpenResult {
    const pr = s.model.parseResult;
    return {
        sessionId: s.id,
        format: s.parserId,
        formatName: pr.formatName ?? s.parserId,
        layout: buildLayout(s.parserId, s.model, s.relationshipModel),
        warnings: pr.warnings ?? [],
        errors: pr.errors ?? [],
        rootWindow: getWindow(s.model, 0, DEFAULT_WINDOW, s.relationshipModel, s.composeSummary),
        ...(s.core && { snapshotDisabledReason: snapshotDisabledReason(pr) }),
    };
}

export function dispatch(req: Request): Response {
    try {
        switch (req.type) {
            case "open":
                // A parse/extension failure is carried inside the OpenResult (empty sessionId plus
                // errors[] and any known format/formatName), not raised as an {type:"error"} response,
                // so the editor shell can show the failure with format context instead of a bare message.
                return { type: "opened", result: openSession(req.uri, req.bytes, req.options, req.engine) };
            case "close":
                closeSession(req.sessionId);
                return { type: "closed" };
            case "getWindow": {
                const s = need(req.sessionId);
                return {
                    type: "window",
                    rows: getWindow(s.model, req.start, req.end, s.relationshipModel, s.composeSummary),
                    dirty: s.dirty,
                };
            }
            case "getChildren": {
                const s = need(req.sessionId);
                const { rows, total } = getChildren(
                    s.model,
                    req.nodeId,
                    req.start,
                    req.end,
                    s.relationshipModel,
                    s.composeSummary,
                );
                return { type: "children", parentId: req.nodeId, rows, total };
            }
            case "getSpellbook": {
                const s = need(req.sessionId);
                return {
                    type: "spellbook",
                    view: s.core ? projectCoreSpellbook(s, s.core) : projectSpellbook(s.model),
                };
            }
            case "getEffectTree": {
                const s = need(req.sessionId);
                return { type: "effectTree", view: projectEffectTree(s.model) };
            }
            case "expand": {
                const s = need(req.sessionId);
                setExpanded(s.model, req.nodeId, req.expanded);
                return {
                    type: "window",
                    rows: getWindow(s.model, 0, DEFAULT_WINDOW, s.relationshipModel, s.composeSummary),
                    dirty: s.dirty,
                };
            }
            case "editField": {
                const s = need(req.sessionId);
                const result = s.core
                    ? editCoreField(s, s.core, req.nodeId, req.value)
                    : editField(s, req.nodeId, req.value);
                return { type: "edited", result };
            }
            case "reproject": {
                const s = need(req.sessionId);
                // The session's own dirtiness travels with it: re-projecting reads the model, it does not
                // touch it, so a clean document must not come back looking edited.
                return { type: "structure", result: { changeSet: buildChangeSet(s, s.dirty) } };
            }
            case "structureOp": {
                const s = need(req.sessionId);
                return {
                    type: "structure",
                    result: s.core ? coreStructureOp(s, s.core, req.op) : structureOp(s, req.op),
                };
            }
            case "spellbookEdit": {
                const s = need(req.sessionId);
                if (!s.core) throw new Error("Spellbook edits require a creature core document");
                return {
                    type: "structure",
                    result: coreSpellbookEdit(s, s.core, req.op),
                };
            }
            case "undo": {
                const s = need(req.sessionId);
                return { type: "structure", result: s.core ? stepCore(s, s.core, "undo") : doUndo(s) };
            }
            case "redo": {
                const s = need(req.sessionId);
                return { type: "structure", result: s.core ? stepCore(s, s.core, "redo") : doRedo(s) };
            }
            case "serialize":
                return { type: "serialized", bytes: serializeSession(need(req.sessionId)) };
            case "validate": {
                const s = need(req.sessionId);
                return { type: "diagnostics", diagnostics: s.core ? validateCore(s, s.core) : validate(s) };
            }
            case "markSaved": {
                const s = need(req.sessionId);
                // A TypeScript session keeps no saved point: its `dirty` follows its undo stack.
                if (s.core) markCoreSaved(s, s.core);
                return { type: "saved" };
            }
            case "snapshot": {
                const s = need(req.sessionId);
                if (s.core) return { type: "snapshot", json: snapshotCore(s, s.core) };
                const adapter = formatAdapterRegistry.get(s.parserId);
                if (!adapter) throw new Error(`No format adapter for ${s.parserId}`);
                return { type: "snapshot", json: adapter.createJsonSnapshot(s.model.parseResult) };
            }
            case "loadJson": {
                const s = need(req.sessionId);
                if (s.core) {
                    loadCoreJson(s, s.core, req.json);
                    return { type: "opened", result: reopenResult(s) };
                }
                // loadBinaryJsonSnapshot throws on malformed/wrong-format input; the throw
                // happens before any state mutation, so a failed load leaves the session unchanged.
                const { parseResult } = loadBinaryJsonSnapshot(req.json, s.parseOptions);
                s.undo.push({ label: "Load JSON", before: s.model.parseResult });
                s.redo = [];
                s.model = buildModel(parseResult);
                s.dirty = true;
                return { type: "opened", result: reopenResult(s) };
            }
            default: {
                // Exhaustiveness guard: every member of the Request union is handled above.
                // This branch is unreachable at runtime; it exists only to satisfy tsc's
                // control-flow analysis when strict mode cannot prove the switch is total.
                const exhaustive: never = req;
                throw new Error(`Unknown request type: ${(exhaustive as Request).type}`);
            }
        }
    } catch (error) {
        // A trap lost the core instance and every document in it; the host must see it as that, not as one
        // failed request, so it propagates.
        if (isCoreTrap(error)) throw error;
        return { type: "error", message: error instanceof Error ? error.message : String(error) };
    }
}
