/** Defaults obtained from the core, for synthetic SPL fixture construction. */
import { defaultCore } from "../src/core/runtime";
import { coreValue, splCoreTree, splDocument } from "../src/spl/core";
import type { SplCanonicalDocument } from "../src/spl/canonical-schemas";

export function defaultSplAbility(): SplCanonicalDocument["abilities"][number] {
    const doc = coreValue(defaultCore().create("spl"));
    try {
        coreValue(doc.op({ op: "add", section: 1 }));
        return splDocument(splCoreTree(doc)).abilities[0]!;
    } finally {
        doc.free();
    }
}
export function defaultSplEffect(): SplCanonicalDocument["effects"][number] {
    const doc = coreValue(defaultCore().create("spl"));
    try {
        coreValue(doc.op({ op: "addChild", ownerSection: 0, ownerIndex: 0, section: 2 }));
        return splDocument(splCoreTree(doc)).effects[0]!;
    } finally {
        doc.free();
    }
}
