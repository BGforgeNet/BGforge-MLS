/** Host resource lookup for native member resolution. */
import { defaultCore } from "@bgforge/binary/core";
import type { AnimationSet } from "./animation-index";
import type { SchemeMember } from "./animation-schemes/members";

const inventories = new WeakMap<(name: string) => boolean, readonly string[]>();
export function registerInventory(exists: (name: string) => boolean, names: readonly string[]): void {
    inventories.set(exists, names);
}

export function wireSet(set: AnimationSet) {
    return { ...set, prefixByArmour: [...set.prefixByArmour] };
}

interface Resolution {
    members: SchemeMember[];
    preview: string | null;
    probes: string[];
}

export function resolveMembers(set: AnimationSet, armour: number, exists: (name: string) => boolean): Resolution {
    const bytes = new TextEncoder().encode(JSON.stringify(wireSet(set)));
    const inventory = inventories.get(exists);
    const available = new Set(inventory);
    const checked = new Set<string>();
    for (;;) {
        const result = defaultCore().animationCall<Resolution>(bytes, {
            op: "resolve-members",
            armour,
            available: [...available],
        });
        if (inventory !== undefined) return result;
        let changed = false;
        for (const name of result.probes) {
            if (checked.has(name)) continue;
            checked.add(name);
            if (exists(name)) {
                available.add(name);
                changed = true;
            }
        }
        if (!changed) return result;
    }
}
