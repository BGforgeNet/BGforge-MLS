/** Component 2, "Speed": the Boots of Speed stay non-unique, their description says so. */

import { type Component, describe } from "./lib.ts";

const speed: Component = (game, vars, host) => ({
    counts: { itm: describe(game, vars, host, "boot01", 103) ? 1 : 0 },
});
export default speed;
