/** Layer names used by editor pickers. */
const LAYER_LABELS: Readonly<Record<string, string>> = {
    monster_layered_spell: "weapon overlay",
    monster_ankheg: "second piece",
};
/** What a picker calls this family's second layer, or undefined for a family that has none. */
export function layerLabel(section: string | undefined): string | undefined {
    return section === undefined ? undefined : LAYER_LABELS[section];
}
