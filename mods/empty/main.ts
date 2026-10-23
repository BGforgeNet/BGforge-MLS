/**
 * Stages nothing: run through `run-mod.ts`, it measures what every mod pays before its own work (the TypeScript
 * loader, the addon load, opening the install).
 */

import type { ModReport } from "../run-mod.ts";

export default function main(): ModReport {
    return { counts: {} };
}
