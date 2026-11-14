/** Whole-set semantic requests. Resource bytes are packed once; hosts retain lookup and cache policy. */
export interface AnimationResourceSpan {
    readonly resref: string;
    readonly extension: "ids" | "ini";
    readonly start: number;
    readonly length: number;
    readonly readable?: boolean;
}
export interface AnimationTableRow {
    readonly prefixes: readonly string[];
    readonly section: string;
    readonly base?: string;
    readonly paperdoll?: string;
    readonly overlays?: readonly string[];
    readonly splitBams?: boolean;
}
export interface AnimationIniDeclaration {
    readonly section: string;
    readonly animationType?: number;
    readonly resref: string;
    readonly resrefPaperdoll?: string;
    readonly armorMax?: number;
    readonly armorBase?: string;
    readonly armorSpecific?: string;
    readonly splitBams?: boolean;
    readonly mirror?: boolean;
    readonly falseColor?: boolean;
    readonly quadrants?: number;
    readonly newPalette?: string;
}
export type AnimationOperation =
    | { readonly op: "compose-member" }
    | { readonly op: "neutral-read"; readonly flavour: string }
    | { readonly op: "neutral-write"; readonly pages: Readonly<Record<string, number>> }
    | {
          readonly op: "convert-set";
          readonly target: AnimationTarget;
          readonly naming: { readonly scheme: AnimationActionScheme; readonly prefix: string };
      }
    | { readonly op: "ini-read" }
    | { readonly op: "ini-write"; readonly declaration: AnimationIniDeclaration }
    | { readonly op: "table"; readonly flavour: string }
    | { readonly op: "members"; readonly available: readonly string[] }
    | { readonly op: "resolve-members"; readonly armour: number; readonly available: readonly string[] }
    | { readonly op: "previews"; readonly available: readonly string[] }
    | { readonly op: "member-tables-v2" }
    | { readonly op: "set-manifest" }
    | { readonly op: "stances"; readonly available: readonly string[] }
    | {
          readonly op: "groups";
          readonly names: readonly string[];
          readonly count: number;
          readonly scheme?: "ie8" | "ie9" | "ie16" | "ie1";
          readonly section?: string;
      }
    | { readonly op: "block-sequences" | "block-label" | "merge-parts" }
    | { readonly op: "interpret"; readonly frameCount: number }
    | {
          readonly op: "bands-of-stride";
          readonly frameCount: number;
          readonly stride: number;
          readonly coarse?: boolean;
      }
    | { readonly op: "action-decode"; readonly scheme: AnimationActionScheme; readonly code: string }
    | { readonly op: "action-encode"; readonly target: AnimationActionScheme; readonly action: AnimationActionRef }
    | {
          readonly op: "index";
          readonly resources: readonly AnimationResourceSpan[];
          readonly table?: readonly (readonly [number, AnimationTableRow])[];
      };

export type AnimationActionScheme = "character" | "action-codes" | "cycle-numbers" | "fallout-critter";
export interface AnimationTarget {
    readonly label: string;
    readonly stored: readonly string[];
    readonly shown: readonly string[];
    readonly files: "ie-blocks" | "frm-rotations";
    readonly stride?: number;
    readonly pairEast?: boolean;
    readonly baseSlots?: number;
    readonly fixedPalette: boolean;
    readonly weaponsInArt: boolean;
    readonly declaration: "infinity-ids" | "fallout-art-list" | "unmodelled";
}
export interface AnimationActionRef {
    readonly scheme: AnimationActionScheme;
    readonly id:
        | "walk"
        | "stand"
        | "ready"
        | "attack"
        | "shoot"
        | "spell"
        | "get-hit"
        | "die"
        | "twitch"
        | "get-up"
        | "sleep"
        | "paperdoll"
        | "unpinned";
    readonly code: string;
    readonly detail?: string;
}
