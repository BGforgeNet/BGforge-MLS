/**
 * Writing an animation's own INI declaration - the inverse of `animation-ini.ts`.
 *
 * A converted set is art plus a declaration: the art alone lands with nothing telling the engine how to
 * read it. This writes the declaration, which the install reads as `<id>.ini` in hex from its override
 * folder.
 *
 * Only the keys a caller names are written. An install's own INIs declare a handful each and leave the
 * rest out, and every reader of them - this project's parser included - treats an absent key as "not
 * declared" rather than as a default, so emitting a full set of keys would be stating things about the
 * animation that nothing has established.
 */

import { defaultCore } from "@bgforge/binary/core";

/** What a caller can declare. Each is optional and absent from the output when it is not given. */
export interface AnimationIniDeclaration {
    /** The drawing section, which names the family: `character`, `monster`, `monster_icewind`. */
    section: string;
    /** `[general] animation_type` - the install's own family number, written and read in HEX. */
    animationType?: number;
    /** `resref` - the prefix the body's files draw under. */
    resref: string;
    /** `resref_paperdoll` - the prefix the inventory image draws under, where it differs. */
    resrefPaperdoll?: string;
    /** `armor_max_code` - how many armour levels this animation has. */
    armorMax?: number;
    /** `resref_armor_base` - the fourth letter of the prefix at the lower armour levels. */
    armorBase?: string;
    /** `resref_armor_specific` - the fourth letter at the highest level, where it differs. */
    armorSpecific?: string;
    /**
     * `split_bams` - which FILE SCHEME the animation uses, and nothing about facings.
     *
     * The documentation gives it one meaning for every type that carries it: 0 packs the animation into
     * `G1` and `G2`, 1 spreads it over subfiles. It says nothing about the east, which is fixed by the
     * type - except in the one family below, which declares it.
     */
    splitBams?: boolean;
    /**
     * `mirror` - whether the engine computes the eastern facings, for the one family that declares it.
     *
     * Every other type fixes this, so a declaration of it there would be read by nothing. The burrowing
     * family states two geometries and this is what chooses between them: clear, and the east is read from
     * `*E` companions; set, and the engine flips a western cycle for it.
     */
    mirror?: boolean;
    /** `false_color` - whether the engine applies replacement colours to this animation. */
    falseColor?: boolean;
    /** `quadrants` - how many files each frame is split across, for the families that split. */
    quadrants?: number;
    /** `[general] new_palette` - a replacement colour table this animation draws under. */
    newPalette?: string;
}

export function writeAnimationIni(declaration: AnimationIniDeclaration): string {
    return defaultCore().animationCall(new Uint8Array(), { op: "ini-write", declaration });
}
