/** SPL display and snapshot projection over records located by the core. */
import { createIeAbilityEffectsTree } from "../ie-common/ability-effects-parser";
import { splAbilitySchema, splHeaderSchema } from "./schemas";
import { splHeaderSpecAnnotated } from "./specs/header.overrides";
import { splAbilityPresentation, splAbilitySpecAnnotated } from "./specs/ability.overrides";
import { SPL_ABILITY_SIZE } from "./types";

export const splTree = createIeAbilityEffectsTree({
    formatId: "spl",
    formatName: "Infinity Engine SPL v1",
    label: "SPL",
    abilitySize: SPL_ABILITY_SIZE,
    header: { schema: splHeaderSchema, spec: splHeaderSpecAnnotated, presentation: {} },
    ability: { schema: splAbilitySchema, spec: splAbilitySpecAnnotated, presentation: splAbilityPresentation },
    variantId: "spell",
});
