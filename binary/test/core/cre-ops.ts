/** Test requests run through the same creature operations as editor documents. */
import { creDocument, creFromDocument, parseCre } from "../../src/cre/core";
import { defaultCore } from "../../src/core/runtime";
import type { CoreDoc, Op } from "../../src/core/index";
import { coreValue } from "../../src/ie-common/core-values";
import { CRE_GROUP_LABELS } from "../../src/cre/types";
import type { ParseResult } from "../../src/types";

const sections: readonly string[] = [
    CRE_GROUP_LABELS.header,
    CRE_GROUP_LABELS.knownSpells,
    CRE_GROUP_LABELS.spellMemInfo,
    CRE_GROUP_LABELS.memorizedSpells,
    CRE_GROUP_LABELS.effects,
    CRE_GROUP_LABELS.items,
];
function apply(result: ParseResult, path: readonly string[], make: (doc: CoreDoc, section: number) => Op | undefined) {
    const section = path.length === 1 ? sections.indexOf(path[0]!) : -1;
    if (section < 1) return undefined;
    const doc = creFromDocument(creDocument(result));
    try {
        const op = make(doc, section);
        if (!op || !doc.op(op).ok) return undefined;
        return coreValue(doc.write());
    } finally {
        doc.free();
    }
}
export const buildCreAddEntryBytes = (r: ParseResult, p: readonly string[]) =>
    apply(r, p, (_, section) => ({ op: "add", section }));
export const buildCreRemoveEntryBytes = (r: ParseResult, p: readonly string[], index: number) =>
    apply(r, p, (_, section) => (index < 0 ? undefined : { op: "remove", section, index }));
export const buildCreDuplicateEntryBytes = (r: ParseResult, p: readonly string[], index: number) =>
    apply(r, p, (_, section) => (index < 0 ? undefined : { op: "duplicate", section, index }));
export const buildCreMoveEntryBytes = (r: ParseResult, p: readonly string[], index: number, direction: "up" | "down") =>
    apply(r, p, (_, section) => {
        const to = index + (direction === "up" ? -1 : 1);
        return index < 0 || to < 0 ? undefined : { op: "reorder", section, index, to };
    });
export const buildCreInsertEntryBytes = (
    r: ParseResult,
    p: readonly string[],
    index: number,
    position: "before" | "after",
) =>
    apply(r, p, (doc, section) => {
        const run = doc.layout().sections[section];
        if (run?.state !== "readable" || index < 0 || index >= run.count) return undefined;
        const at = index + (position === "after" ? 1 : 0);
        if (section !== 3) return { op: "insert", section, at };
        const owners = creDocument(r).spellMemInfo;
        const ownerIndex = owners.findIndex(
            (owner) =>
                index >= owner.firstMemorizedSpellIndex &&
                index < owner.firstMemorizedSpellIndex + owner.memorizedSpellCount,
        );
        return ownerIndex !== -1
            ? {
                  op: "insertChild",
                  section,
                  ownerSection: 2,
                  ownerIndex,
                  at: at - owners[ownerIndex]!.firstMemorizedSpellIndex,
              }
            : undefined;
    });
export const buildCreMemorizeBytes = (r: ParseResult, ownerIndex: number) =>
    apply(r, [CRE_GROUP_LABELS.memorizedSpells], (_, section) =>
        ownerIndex < 0 || !Number.isInteger(ownerIndex)
            ? undefined
            : { op: "addChild", section, ownerSection: 2, ownerIndex },
    );

export const defaultCreKnownSpell = () => ({ spell: "", spellLevel: 0, spellType: 0 });
export const defaultCreSpellMemInfo = () => ({
    spellLevel: 0,
    numMemorizable: 0,
    numMemorizableEffective: 0,
    spellType: 0,
    firstMemorizedSpellIndex: 0,
    memorizedSpellCount: 0,
});
export const defaultCreMemorizedSpell = () => ({ spell: "", memorizedFlags: [] as string[] });
export const defaultCreItem = () => ({
    item: "",
    expirationTime: 0,
    quantity1: 0,
    quantity2: 0,
    quantity3: 0,
    itemFlags: [] as string[],
});
export function defaultCreEffectV1() {
    const doc = coreValue(defaultCore().create("cre"));
    try {
        coreValue(doc.op({ op: "add", section: 4 }));
        const data = creDocument(parseCre(coreValue(doc.write())));
        if (data.effects.kind !== "v1") throw new Error("Default creature must use v1 effects");
        return data.effects.records[0]!;
    } finally {
        doc.free();
    }
}
