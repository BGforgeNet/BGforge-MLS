/**
 * IDS lookup tables: the game's own mapping from a numeric identifier to a symbolic name.
 *
 * Read from the installed game rather than vendored, because the mapping is per-install: BG1's SOUNDOFF.IDS and
 * BG2's SNDSLOT.IDS disagree on most sound slots, and mods extend these tables.
 */

import { defaultCore } from "../core/runtime";

/** Related installed-table views share one core decode and its encoding warning count. */
export function readIdsViews(bytes: Uint8Array): {
    last: Map<number, string>;
    all: Map<number, string[]>;
    nonAscii: number;
} {
    const decoded = defaultCore().textRead(bytes, { format: "ids", profile: "archive" });
    const all = new Map<number, string[]>();
    const last = new Map<number, string>();
    for (let i = 0; i < decoded.values.length; i++) {
        // The boundary's value/name arrays have the same length.
        const value = decoded.values[i]!;
        const name = decoded.names[i]!;
        last.set(value, name);
        const previous = all.get(value);
        if (previous) previous.push(name);
        else all.set(value, [name]);
    }
    return { last, all, nonAscii: decoded.source.nonAscii };
}

/**
 * Every row of an IDS resource, keyed by value, in file order.
 *
 * Real tables name one value more than once - BG2:ToB's ACTION.IDS does it 32 times, where id 8 is both
 * `Dialogue` and `Dialog` and id 160 is `ApplySpell(O:Target,I:Spell*Spell)` beside
 * `ApplySpellRES(S:RES*,O:Target)`. Those two are not spellings of one thing: they take different argument
 * types, and only the stored record says which was meant, so a caller that has the record picks. `parseIds`
 * keeps one row per value and cannot serve that.
 */
export function parseIdsAll(bytes: Uint8Array): Map<number, string[]> {
    const table = new Map<number, string[]>();
    const decoded = defaultCore().textRead(bytes, { format: "ids", profile: "archive" });
    for (let i = 0; i < decoded.values.length; i++) {
        // The boundary's value/name arrays have the same length.
        const value = decoded.values[i]!;
        const name = decoded.names[i]!;
        const rows = table.get(value);
        if (rows === undefined) table.set(value, [name]);
        else rows.push(name);
    }
    return table;
}

/**
 * Parse an IDS resource into value -> identifier. Malformed rows are skipped rather than failing the table.
 *
 * Where a value is named twice the LAST row wins, and that is deliberate rather than incidental. Switching to
 * the first row was considered and rejected: it changes the name of 8 values across the tables the specs
 * declare - CLASS 202 reads `LONG_BOW` for an item and `MAGE_ALL` for a creature, KIT 16384 `TRUECLASS` or
 * `MAGESCHOOL_GENERALIST` - and nothing in the format ranks the rows, so neither order is more correct than the
 * other and flipping it would silently relabel shipped fields. A caller that must choose between rows that
 * genuinely differ reads `parseIdsAll` and decides from the record it holds.
 */
export function parseIds(bytes: Uint8Array): Map<number, string> {
    const decoded = defaultCore().textRead(bytes, { format: "ids", profile: "archive" });
    const result = new Map<number, string>();
    // The boundary's value/name arrays have the same length.
    for (let i = 0; i < decoded.values.length; i++) result.set(decoded.values[i]!, decoded.names[i]!);
    return result;
}
