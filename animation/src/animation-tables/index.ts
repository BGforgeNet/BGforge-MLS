/**
 * Which vendored table answers for an install.
 *
 * Keyed on the game, not the flavour: an expansion ships its base game's animations, so Throne of Bhaal and
 * BGT read the Baldur's Gate II table rather than one of their own. A flavour with no entry gets no table,
 * which is the state every classic install was in before any of this - listed, not drawable.
 */

import { defaultCore, type AnimationTableRow } from "@bgforge/binary/core";
import { type AnimationTable } from "./table";

const tables = new Map<string, AnimationTable | undefined>();
const sharedTables = new Map<string, AnimationTable>();
export function tableForFlavour(flavour: string): AnimationTable | undefined {
    if (tables.has(flavour)) return tables.get(flavour);
    const rows = defaultCore().animationCall<[number, AnimationTableRow][] | null>(new Uint8Array(), {
        op: "table",
        flavour,
    });
    const key = JSON.stringify(rows);
    let table = sharedTables.get(key);
    if (rows !== null && table === undefined) {
        table = new Map(
            rows.map(([id, row]) => [
                id,
                { ...row, ...(row.splitBams ? { splitBams: true as const } : { splitBams: undefined }) },
            ]),
        );
        sharedTables.set(key, table);
    }
    tables.set(flavour, table);
    return table;
}

export { type AnimationTable, type TableAnimation } from "./table";
