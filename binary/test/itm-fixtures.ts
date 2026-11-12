/** Defaults obtained from the core, for synthetic ITM fixture construction. */
import { defaultCore } from "../src/core/runtime";
import { coreValue, itmCoreTree, itmDocument } from "../src/itm/core";
import type { ItmCanonicalDocument } from "../src/itm/canonical-schemas";

export function defaultItmAbility(): ItmCanonicalDocument["abilities"][number] {
    const doc = coreValue(defaultCore().create("itm"));
    try {
        coreValue(doc.op({ op: "add", section: 1 }));
        return itmDocument(itmCoreTree(doc)).abilities[0]!;
    } finally {
        doc.free();
    }
}
export function defaultItmEffect(): ItmCanonicalDocument["effects"][number] {
    const doc = coreValue(defaultCore().create("itm"));
    try {
        coreValue(doc.op({ op: "addChild", ownerSection: 0, ownerIndex: 0, section: 2 }));
        return itmDocument(itmCoreTree(doc)).effects[0]!;
    } finally {
        doc.free();
    }
}
