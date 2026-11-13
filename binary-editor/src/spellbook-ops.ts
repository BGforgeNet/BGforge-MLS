/** Compound creature requests committed atomically by the core. */
import type { NodeId } from "./types";

export type SpellbookEditOp =
    | { op: "memorize"; ownerNodeId: NodeId; resref: string }
    | { op: "addKnown"; spellType: number; spellLevel: number; resref: string }
    | { op: "addLevel"; spellType: number; spellLevel: number }
    | { op: "removeOrphan"; memorizedIndex: number };
