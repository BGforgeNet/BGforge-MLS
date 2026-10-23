/**
 * A bulk item pass, the same rules as this WeiDU component:
 *
 *   COPY_EXISTING_REGEXP GLOB ~^.+\.itm$~ ~override~
 *     long swords (type 20) with enchantment below 3 get enchantment + 1;
 *     walking the effect range the header references and each ability's, every effect with opcode 0 and a
 *     positive parameter1 gets parameter1 + 1;
 *   BUT_ONLY_IF_IT_CHANGES
 *
 * The walk is per reference, as the tp2's loops are: an effect two ranges reach would be bumped twice and an
 * effect no range reaches never, so the report counts both for the caller to check.
 */

import type { Game, Item } from "../../crates/core-node/ts/generated.ts";
import type { ModReport } from "../run-mod.ts";

const LONG_SWORD = 20;
const AC_BONUS = 0;

/**
 * The tp2 reads both fields with `READ_LONG`, a signed 32-bit read, while the spec types them unsigned: compare the
 * signed value, or `0xfffffffe` reads as a large positive number and gets bumped where WeiDU leaves it.
 */
const signed32 = (value: number) => (value > 0x7fff_ffff ? value - 0x1_0000_0000 : value);

export default function main(game: Game, vars: ReadonlyMap<string, string>): ModReport {
    const counts = {
        items: 0,
        refused: 0,
        changed: 0,
        enchantmentBumps: 0,
        effectBumps: 0,
        doublyReferenced: 0,
        trailing: 0,
        outsideList: 0,
        negativeAcBonusEffects: 0,
        negativeAcBonusItems: 0,
    };
    const badIcon = vars.get("badIcon");
    for (const resref of game.itemNames()) {
        let item: Item;
        try {
            item = game.item(resref);
        } catch (error) {
            // WeiDU's pass skips files too short for the header; ours refuses those and anything that is not an ITM.
            counts.refused++;
            console.error(`bench2: ${resref}: ${error instanceof Error ? error.message : String(error)}`);
            continue;
        }
        try {
            counts.items++;
            if (badIcon !== undefined) item.inventoryIcon = badIcon;

            const enchantment = signed32(item.enchantment);
            if (item.type === LONG_SWORD && enchantment < 3) {
                item.enchantment = (enchantment + 1) >>> 0;
                counts.enchantmentBumps++;
            }

            const effects = item.effects;
            const visits = Array.from({ length: effects.length }, () => 0);
            let negativeAcBonus = 0;
            const walk = (index: number, count: number) => {
                for (let j = 0; j < count; j++) {
                    const effect = effects[index + j];
                    if (effect === undefined) {
                        counts.outsideList++;
                        continue;
                    }
                    visits[index + j]!++;
                    const parameter1 = signed32(effect.parameter1);
                    if (effect.opcode === AC_BONUS && parameter1 > 0) {
                        effect.parameter1 = parameter1 + 1;
                        counts.effectBumps++;
                    } else if (effect.opcode === AC_BONUS && parameter1 < 0) {
                        // An unsigned read would have bumped this one.
                        negativeAcBonus++;
                    }
                }
            };
            walk(item.featureBlocksIndex, item.featureBlocksCount);
            for (const ability of item.abilities) walk(ability.featureBlockIndex, ability.featureBlockCount);

            counts.doublyReferenced += visits.filter((n) => n > 1).length;
            counts.trailing += visits.filter((n) => n === 0).length;
            counts.negativeAcBonusEffects += negativeAcBonus;
            if (negativeAcBonus > 0) counts.negativeAcBonusItems++;

            if (item.commit()) counts.changed++;
        } finally {
            item.close();
        }
    }
    return { counts };
}
