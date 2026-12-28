/**
 * Procedures the ENGINE calls by name, so nothing in the script needs to reference them. A name missing
 * here is a procedure that gets deleted out of a working script, and no differential against a Fallout 2
 * corpus can reveal the omission of a Fallout 1 name - so this follows the reference compiler's own
 * protected list rather than the engine dispatch table, which covers one game only.
 *
 * `no_p_proc` and `none_x_bad` are placeholders in the engine's table. They are kept as roots regardless:
 * a script defining one is doing something strange, and preserving it costs a few bytes where removing it
 * could break something nothing else records.
 */
export const ENGINE_ENTRY_POINTS: ReadonlySet<string> = new Set([
    "no_p_proc",
    "start",
    "spatial_p_proc",
    "description_p_proc",
    // Fallout 1 spells it this way, and a Fallout 1 script is still something this compiler accepts.
    "desc_p_proc",
    "pickup_p_proc",
    "drop_p_proc",
    "use_p_proc",
    "use_obj_on_p_proc",
    "use_skill_on_p_proc",
    "none_x_bad",
    "talk_p_proc",
    "critter_p_proc",
    "combat_p_proc",
    "damage_p_proc",
    "map_enter_p_proc",
    "map_exit_p_proc",
    "create_p_proc",
    "destroy_p_proc",
    "look_at_p_proc",
    "timed_event_p_proc",
    "map_update_p_proc",
    "push_p_proc",
    "is_dropping_p_proc",
    "combat_is_starting_p_proc",
    "combat_is_over_p_proc",
]);
