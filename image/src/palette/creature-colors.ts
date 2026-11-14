/** Creature field names and CRE byte projection. Palette operations live in the IE core. */
export { applyCreatureCore as applyCreatureColors, parseGradientCore as parseGradientTable } from "../ie-core.ts";

export const CREATURE_RANGES = ["metal", "minor", "major", "skin", "leather", "armor", "hair"] as const;
export type CreatureRange = (typeof CREATURE_RANGES)[number];
export type CreatureColors = Record<CreatureRange, number>;
export function creatureColorsAt(byteAt: (index: number) => number): CreatureColors {
    return {
        metal: byteAt(0),
        minor: byteAt(1),
        major: byteAt(2),
        skin: byteAt(3),
        leather: byteAt(4),
        armor: byteAt(5),
        hair: byteAt(6),
    };
}
