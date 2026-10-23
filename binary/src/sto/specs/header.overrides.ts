/**
 * Hand-written augmentation of the auto-generated STO specs: the section offsets and counts are structure a store
 * edit maintains, and the resref targets IESDP records only in prose.
 */

import { stoCureSpec } from "./cure";
import { stoHeaderSpec } from "./header";
import { stoItemSpec } from "./item";

export const stoHeaderSpecAnnotated = {
    ...stoHeaderSpec,
    buyOffset: { ...stoHeaderSpec.buyOffset, role: "derivedOffset" as const },
    buyCount: { ...stoHeaderSpec.buyCount, role: "derivedCount" as const },
    itemsOffset: { ...stoHeaderSpec.itemsOffset, role: "derivedOffset" as const },
    itemsCount: { ...stoHeaderSpec.itemsCount, role: "derivedCount" as const },
    drinksOffset: { ...stoHeaderSpec.drinksOffset, role: "derivedOffset" as const },
    drinksCounts: { ...stoHeaderSpec.drinksCounts, role: "derivedCount" as const },
    curesOffset: { ...stoHeaderSpec.curesOffset, role: "derivedOffset" as const },
    curesCount: { ...stoHeaderSpec.curesCount, role: "derivedCount" as const },
};

export const stoItemSpecAnnotated = {
    ...stoItemSpec,
    name: { ...stoItemSpec.name, ref: { kind: "resource" as const, type: "ITM" } },
};

export const stoCureSpecAnnotated = {
    ...stoCureSpec,
    spellname: { ...stoCureSpec.spellname, ref: { kind: "resource" as const, type: "SPL" } },
};
