/** ITM's display and snapshot projection over records located by the core. */
import { createIeAbilityEffectsTree } from "../ie-common/ability-effects-parser";
import { itmAbilitySchema, itmHeaderSchema } from "./schemas";
import { itmHeaderSpecAnnotated } from "./specs/header.overrides";
import { itmAbilityPresentation, itmAbilitySpecAnnotated } from "./specs/ability.overrides";
import { ITM_ABILITY_SIZE } from "./types";

/** Header labels use the spec's default labels; abilities add display overrides without changing wire data. */
export const itmTree = createIeAbilityEffectsTree({
    formatId: "itm",
    formatName: "Infinity Engine ITM v1",
    label: "ITM",
    abilitySize: ITM_ABILITY_SIZE,
    header: { schema: itmHeaderSchema, spec: itmHeaderSpecAnnotated, presentation: {} },
    ability: { schema: itmAbilitySchema, spec: itmAbilitySpecAnnotated, presentation: itmAbilityPresentation },
    variantId: "item",
});
