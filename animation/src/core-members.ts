/** Host resource lookup for native member resolution. */
import { defaultCore } from "@bgforge/binary/core";
import type { AnimationSet } from "./animation-index";
import type { SchemeMember } from "./animation-schemes/members";

interface Inventory {
    names: () => readonly string[];
    /** Resource truth can change while the game stays open; only the native lookup names are cached. */
    probes: WeakMap<AnimationSet, Map<number, readonly string[]>>;
}
const inventories = new WeakMap<(name: string) => boolean, Inventory>();
export function registerInventory(exists: (name: string) => boolean, names: () => readonly string[]): void {
    inventories.set(exists, { names, probes: new WeakMap() });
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
            available: inventory.names().filter((name) => exists(name)),
        })
        .map((name) => name ?? undefined);
}

export function resolveMembers(set: AnimationSet, armour: number, exists: (name: string) => boolean): Resolution {
    const bytes = new TextEncoder().encode(JSON.stringify(wireSet(set)));
    const inventory = inventories.get(exists);
    const checked = new Set(inventory?.probes.get(set)?.get(armour));
    const available = new Set([...checked].filter((name) => exists(name)));
    for (;;) {
        const result = defaultCore().animationCall<Resolution>(bytes, {
            op: "resolve-members",
            armour,
            available: [...available],
        });
        let changed = false;
        for (const name of result.probes) {
            if (checked.has(name)) continue;
            checked.add(name);
            if (exists(name)) {
                available.add(name);
                changed = true;
            }
        }
        if (!changed) {
            if (inventory !== undefined) {
                let levels = inventory.probes.get(set);
                if (levels === undefined) {
                    levels = new Map();
                    inventory.probes.set(set, levels);
                }
                levels.set(armour, [...checked]);
            }
            return result;
        }
    }
}
