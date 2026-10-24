/** Component 3, "Expanded": the strict list of unique items and the expanded one. */

import { installCore } from "./core.ts";
import type { Component } from "./lib.ts";

const expanded: Component = (game, vars, host) => installCore(game, vars, host, true);
export default expanded;
