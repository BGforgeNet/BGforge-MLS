/** SPL uses the shared core corpus invariants. */
import type { Core } from "../../src/core/index";
import { createIeInvariants, formatTally as formatIeTally, type InvariantTally } from "./ie-parity-check";
export { CORE_MODULE, emptyTally, type InvariantTally } from "./ie-parity-check";
export const createSplInvariants = (core: Core) => createIeInvariants(core, "spl");
export const formatTally = (source: string, tally: InvariantTally) => formatIeTally("SPL", source, tally);
export type SplInvariants = ReturnType<typeof createSplInvariants>;
