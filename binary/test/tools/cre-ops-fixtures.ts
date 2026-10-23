// Writes the CRE fixtures the Rust core's tests compare against: one hand-built creature (armor, a weapon in Weapon
// 1, a shield, a potion in the first inventory slot, one known spell, one effect) as the TypeScript writer lays it
// out, and what the TypeScript item removal produces from it. Run with
// `pnpm exec tsx binary/test/tools/cre-ops-fixtures.ts` after the CRE writer or its item ops change.
import fs from "node:fs";
import path from "node:path";
import { buildCreRemoveEntryBytes } from "../../src/cre/entity-ops";
import { creParser } from "../../src/cre/index";
import { CRE_GROUP_LABELS, CRE_ITEM_SLOT_COUNT } from "../../src/cre/types";

const OUT_DIR = path.resolve(import.meta.dirname, "../../../crates/formats-ie/tests/fixtures");
const HEADER_SIZE = 0x2d4;
const KNOWN_SPELL_SIZE = 0x0c;
const EFFECT_V1_SIZE = 0x30;
const ITEM_SIZE = 0x14;

/** Items in table order with the slot each fills: armor, weapon 1, shield, inventory 1. */
const ITEMS: readonly [string, number][] = [
    ["PLAT01", 1],
    ["SW1H01", 9],
    ["SHLD01", 2],
    ["POTN08", 21],
];

function input(): Uint8Array {
    const knownAt = HEADER_SIZE;
    const effectsAt = knownAt + KNOWN_SPELL_SIZE;
    const itemsAt = effectsAt + EFFECT_V1_SIZE;
    const slotsAt = itemsAt + ITEMS.length * ITEM_SIZE;
    const bytes = new Uint8Array(slotsAt + CRE_ITEM_SLOT_COUNT * 2);
    const view = new DataView(bytes.buffer);
    const ascii = (at: number, text: string) => bytes.set(new TextEncoder().encode(text), at);
    ascii(0, "CRE V1.0");
    view.setInt32(0x08, -1, true); // long name: no string
    view.setInt32(0x0c, -1, true); // short name
    view.setUint16(0x24, 20, true); // current hit points
    view.setUint16(0x26, 20, true); // maximum hit points
    view.setUint8(0x33, 0); // version 1 effects
    view.setUint32(0x2a0, knownAt, true);
    view.setUint32(0x2a4, 1, true);
    view.setUint32(0x2a8, effectsAt, true); // spell-memorization records: none
    view.setUint32(0x2b0, effectsAt, true); // memorized spells: none
    view.setUint32(0x2b8, slotsAt, true);
    view.setUint32(0x2bc, itemsAt, true);
    view.setUint32(0x2c0, ITEMS.length, true);
    view.setUint32(0x2c4, effectsAt, true);
    view.setUint32(0x2c8, 1, true);
    ascii(knownAt, "SPWI112");
    view.setUint16(effectsAt, 0, true); // opcode 0: AC bonus
    view.setUint32(effectsAt + 4, 2, true);
    ITEMS.forEach(([resref, _slot], i) => {
        ascii(itemsAt + i * ITEM_SIZE, resref);
        view.setUint16(itemsAt + i * ITEM_SIZE + 0x0a, 1, true); // quantity 1
    });
    for (let s = 0; s < CRE_ITEM_SLOT_COUNT; s++) view.setInt16(slotsAt + s * 2, -1, true);
    ITEMS.forEach(([_resref, slot], i) => view.setInt16(slotsAt + slot * 2, i, true));
    view.setInt16(slotsAt + 38 * 2, 0, true); // selected weapon: Weapon 1
    view.setInt16(slotsAt + 39 * 2, 0, true); // its first ability
    return bytes;
}

const parsed = creParser.parse(input());
if (parsed.errors?.length) throw new Error(`the fixture input does not parse: ${parsed.errors.join("; ")}`);

const outputs: Record<string, Uint8Array | undefined> = {
    "four-items.cre": creParser.serialize(parsed),
    "four-items.remove-item-1.cre": buildCreRemoveEntryBytes(parsed, [CRE_GROUP_LABELS.items], 1),
};

fs.mkdirSync(OUT_DIR, { recursive: true });
for (const [name, bytes] of Object.entries(outputs)) {
    if (bytes === undefined) throw new Error(`${name}: the item op refused the input`);
    fs.writeFileSync(path.join(OUT_DIR, name), bytes);
    console.log(path.join(OUT_DIR, name));
}
