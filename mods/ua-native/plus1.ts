/** Component 0, "+1": the Amulet of Protection +1 stays non-unique, its description says so. */

import { type Component, describe } from "./lib.ts";

const plus1: Component = (game, vars, host) => ({
    counts: { itm: describe(game, vars, host, "amul14", 104) ? 1 : 0 },
});
export default plus1;
