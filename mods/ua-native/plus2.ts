/** Component 1, "+2": the Cloak and Ring of Protection +2 stay non-unique, their descriptions say so. */

import { type Component, describe } from "./lib.ts";

const plus2: Component = (game, vars, host) => {
    const changed = [describe(game, vars, host, "clck02", 105), describe(game, vars, host, "ring07", 106)];
    return { counts: { itm: changed.filter(Boolean).length } };
};
export default plus2;
