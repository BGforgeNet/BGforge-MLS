/** Host resource lookup for native member resolution. */
import { defaultCore } from "@bgforge/binary/core";
import type { AnimationSet } from "./animation-index";
import type { SchemeMember } from "./animation-schemes/members";

interface Inventory {
    names: ReadonlySet<string>;
    available: WeakMap<AnimationSet, Map<number, readonly string[]>>;
}
const inventories = new WeakMap<(name: string) => boolean, Inventory>();
export function registerInventory(exists: (name: string) => boolean, names: readonly string[]): void {
    inventories.set(exists, { names: new Set(names), available: new WeakMap() });
}

export function wireSet(set: AnimationSet) {
    return { ...set, prefixByArmour: [...set.prefixByArmour] };
}

interface Resolution {
    members: SchemeMember[];
    preview: string | null;
    probes: string[];
}

export function previewResrefs(
    sets: readonly AnimationSet[],
    exists: (name: string) => boolean,
): (string | undefined)[] {
    const inventory = inventories.get(exists);
    if (inventory === undefined)
        return sets.map(
            (set) =>
                resolveMembers(set, set.prefixByArmour.size === 0 ? 1 : Math.min(...set.prefixByArmour.keys()), exists)
                    .preview ?? undefined,
        );
    return defaultCore()
        .animationCall<(string | null)[]>(new TextEncoder().encode(JSON.stringify(sets.map((set) => wireSet(set)))), {
            op: "previews",
            available: [...inventory.names],
        })
        .map((name) => name ?? undefined);
}

export function resolveMembers(set: AnimationSet, armour: number, exists: (name: string) => boolean): Resolution {
    const bytes = new TextEncoder().encode(JSON.stringify(wireSet(set)));
    const inventory = inventories.get(exists);
    const cached = inventory?.available.get(set)?.get(armour);
    const available = new Set(cached);
    const checked = new Set<string>();
    for (;;) {
        const result = defaultCore().animationCall<Resolution>(bytes, {
            op: "resolve-members",
            armour,
            available: [...available],
        });
        if (cached !== undefined) return result;
        let changed = false;
        for (const name of result.probes) {
            if (checked.has(name)) continue;
            checked.add(name);
            if (inventory === undefined ? exists(name) : inventory.names.has(name)) {
                available.add(name);
                changed = true;
            }
        }
        if (!changed) {
            if (inventory !== undefined) {
                let levels = inventory.available.get(set);
                if (levels === undefined) {
                    levels = new Map();
                    inventory.available.set(set, levels);
                }
                levels.set(armour, [...available]);
            }
            return result;
        }
    }
}
