// Writes the ITM structure-op fixtures the Rust core's tests compare against: one hand-built input with two
// abilities and four effects, and what the TypeScript structure ops produce from it. Run with
// `pnpm exec tsx binary/test/tools/itm-ops-fixtures.ts` after a structure op changes.
import fs from "node:fs";
import path from "node:path";
import {
    ABILITIES_SECTION,
    EFFECTS_SECTION,
    buildItmAddEffectBytes,
    buildItmAddEffectToAbilityBytes,
    buildItmDuplicateAbilityBytes,
    buildItmDuplicateEffectBytes,
    buildItmInsertEffectBytes,
    buildItmRemoveAbilityBytes,
    buildItmRemoveEffectBytes,
    buildItmReorderAbilityBytes,
    buildItmReorderEffectBytes,
} from "../../src/itm/entity-ops";
import { itmParser } from "../../src/itm/index";

const OUT_DIR = path.resolve(import.meta.dirname, "../../../crates/formats-ie/tests/fixtures");
const HEADER_SIZE = 0x72;
const ABILITY_SIZE = 0x38;
const EFFECT_SIZE = 0x30;

/** Equipping effects [0, 1), ability 0 effects [1, 3), ability 1 effects [3, 4); each record told apart by value. */
function input(): Uint8Array {
    const abilities: [number, number][] = [
        [1, 2],
        [3, 1],
    ];
    const effectsAt = HEADER_SIZE + abilities.length * ABILITY_SIZE;
    const bytes = new Uint8Array(effectsAt + 4 * EFFECT_SIZE);
    const view = new DataView(bytes.buffer);
    bytes.set(new TextEncoder().encode("ITM V1  "), 0);
    view.setUint32(0x34, 1234, true); // price
    view.setUint32(0x64, HEADER_SIZE, true);
    view.setUint16(0x68, abilities.length, true);
    view.setUint32(0x6a, effectsAt, true);
    view.setUint16(0x6e, 0, true); // equipping effects index
    view.setUint16(0x70, 1, true); // equipping effects count
    abilities.forEach(([index, count], i) => {
        const at = HEADER_SIZE + i * ABILITY_SIZE;
        view.setUint8(at, 1); // attack type: melee
        view.setUint16(at + 0x0e, 5 + i, true); // range
        view.setUint16(at + 0x1e, count, true);
        view.setUint16(at + 0x20, index, true);
    });
    for (let i = 0; i < 4; i++) {
        view.setUint16(effectsAt + i * EFFECT_SIZE, i + 1, true); // opcode
        view.setUint32(effectsAt + i * EFFECT_SIZE + 0x04, 100 + i, true); // parameter 1
    }
    return bytes;
}

const source = input();
const parsed = itmParser.parse(source);
if (parsed.errors?.length) throw new Error(`the fixture input does not parse: ${parsed.errors.join("; ")}`);

const outputs: Record<string, Uint8Array | undefined> = {
    "two-abilities.itm": source,
    "two-abilities.remove-ability-0.itm": buildItmRemoveAbilityBytes(parsed, [ABILITIES_SECTION], 0),
    "two-abilities.remove-effect-0.itm": buildItmRemoveEffectBytes(parsed, [EFFECTS_SECTION], 0),
    "two-abilities.remove-effect-2.itm": buildItmRemoveEffectBytes(parsed, [EFFECTS_SECTION], 2),
    "two-abilities.add-effect-equipping.itm": buildItmAddEffectBytes(parsed, [EFFECTS_SECTION]),
    "two-abilities.add-effect-ability-1.itm": buildItmAddEffectToAbilityBytes(parsed, [ABILITIES_SECTION], 1),
    "two-abilities.duplicate-ability-0.itm": buildItmDuplicateAbilityBytes(parsed, [ABILITIES_SECTION], 0),
    "two-abilities.reorder-ability-0-down.itm": buildItmReorderAbilityBytes(parsed, [ABILITIES_SECTION], 0, "down"),
    "two-abilities.duplicate-effect-0.itm": buildItmDuplicateEffectBytes(parsed, [EFFECTS_SECTION], 0),
    "two-abilities.reorder-effect-2-up.itm": buildItmReorderEffectBytes(parsed, [EFFECTS_SECTION], 2, "up"),
    "two-abilities.insert-effect-before-2.itm": buildItmInsertEffectBytes(parsed, [EFFECTS_SECTION], 2, "before"),
};

fs.mkdirSync(OUT_DIR, { recursive: true });
for (const [name, bytes] of Object.entries(outputs)) {
    if (bytes === undefined) throw new Error(`${name}: the structure op refused the input`);
    fs.writeFileSync(path.join(OUT_DIR, name), bytes);
    console.log(path.join(OUT_DIR, name));
}
