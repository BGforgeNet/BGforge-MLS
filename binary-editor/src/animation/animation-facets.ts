/** Character facet vocabulary for editor labels. */

export type Race = "human" | "elf" | "dwarf" | "halfling" | "gnome" | "halforc";
export type Gender = "male" | "female";
export type CharClass = "cleric" | "fighter" | "mage" | "thief" | "monk";

export interface CharacterFacets {
    race: Race;
    gender: Gender;
    charClass: CharClass;
}
