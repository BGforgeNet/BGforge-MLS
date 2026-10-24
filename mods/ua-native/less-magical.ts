/**
 * Component 6, "Less magical items": stores and area containers hold fewer enchanted items. Each row of
 * `less_magical/matches.2da` replaces an item with a weaker one, or removes it (`none`, or a replacement the game
 * lacks). Rows apply in order to each file, so an item a row replaced is replaced again by a later row naming it.
 */

import type { Area, Store } from "../../crates/core-node/ts/generated.ts";
import { type Component, modFile, tableRows } from "./lib.ts";

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** The item table indices an area's containers hold. */
function containerItems(area: Area): number[] {
    const held = new Set<number>();
    area.containers.forEach((_, c) => {
        const [first, count] = area.containerItems(c);
        for (let i = first; i < first + count; i++) held.add(i);
    });
    return [...held].sort((a, b) => a - b);
}

const lessMagical: Component = (game, vars, host) => {
    const rows = tableRows(modFile(vars, host, "less_magical/matches.2da")).map(([item = "", replacement = ""]) => ({
        item,
        replacement,
        remove: same(replacement, "none") || !game.exists(replacement, "itm"),
    }));
    const counts = { sto: 0, are: 0 };

    // Each file's item names are read once; a removal shifts the records after it, so names are kept by index.
    const patchStore = (store: Store) => {
        const names = store.items.map((sold) => sold.name);
        for (const { item, replacement, remove } of rows) {
            for (let i = names.length - 1; i >= 0; i--) {
                if (!same(names[i] ?? "", item)) continue;
                if (remove) {
                    store.removeItem(i);
                    names.splice(i, 1);
                } else {
                    const sold = store.items[i];
                    if (sold !== undefined) sold.name = replacement;
                    names[i] = replacement;
                }
            }
        }
    };
    const patchArea = (area: Area) => {
        let held = containerItems(area);
        let names = new Map(held.map((i) => [i, area.items[i]?.item ?? ""]));
        for (const { item, replacement, remove } of rows) {
            for (const i of held.toReversed()) {
                if (!same(names.get(i) ?? "", item)) continue;
                if (remove) {
                    area.removeItem(i);
                    // The containers are relinked: read their ranges and names again.
                    held = containerItems(area);
                    names = new Map(held.map((j) => [j, area.items[j]?.item ?? ""]));
                } else {
                    const record = area.items[i];
                    if (record !== undefined) record.item = replacement;
                    names.set(i, replacement);
                }
            }
        }
    };

    for (const resref of game.names("sto")) {
        const store = game.store(resref);
        try {
            patchStore(store);
            if (store.commit()) counts.sto++;
        } finally {
            store.close();
        }
    }
    for (const resref of game.names("are")) {
        const area = game.area(resref);
        try {
            patchArea(area);
            if (area.commit()) counts.are++;
        } finally {
            area.close();
        }
    }
    return { counts };
};
export default lessMagical;
