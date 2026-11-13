/** Creature assertions use the same core handlers as the protocol. */
import { editField as editLegacy } from "../src/edit";
import { structureOp as structureLegacy, undo as undoLegacy, redo as redoLegacy } from "../src/structure-ops";
import type { SpellbookEditOp } from "../src/spellbook-ops";
import type { EditorSession } from "../src/session";
import { editCoreField, coreStructureOp, coreSpellbookEdit, stepCore } from "../src/core-session";
export { invalidateCachedDocument } from "../src/edit";

export function editField(...[session, nodeId, value]: Parameters<typeof editLegacy>) {
    return session.parserId === "cre" && session.core
        ? editCoreField(session, session.core, nodeId, value)
        : editLegacy(session, nodeId, value);
}
export function structureOp(...[session, op]: Parameters<typeof structureLegacy>) {
    return session.parserId === "cre" && session.core
        ? coreStructureOp(session, session.core, op)
        : structureLegacy(session, op);
}
export function undo(...[session]: Parameters<typeof undoLegacy>) {
    return session.parserId === "cre" && session.core ? stepCore(session, session.core, "undo") : undoLegacy(session);
}
export function redo(...[session]: Parameters<typeof redoLegacy>) {
    return session.parserId === "cre" && session.core ? stepCore(session, session.core, "redo") : redoLegacy(session);
}
export function spellbookEdit(session: EditorSession, op: SpellbookEditOp) {
    if (!session.core) throw new Error("Expected creature core document");
    return coreSpellbookEdit(session, session.core, op);
}
