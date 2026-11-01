/** Component 4, "Strict": only the strict list of unique items. */

import { installCore } from "./core.ts";
import type { Component } from "./lib.ts";

const strict: Component = (game, vars, host) => installCore(game, vars, host, false);
export default strict;
