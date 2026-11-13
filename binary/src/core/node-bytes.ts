/** Injected only into Node bundles, which share the installed module file. */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

declare const CORE_WASM_FILE: string;

export function loadCoreBytes(): Uint8Array {
    return readFileSync(resolve(__dirname, CORE_WASM_FILE));
}
