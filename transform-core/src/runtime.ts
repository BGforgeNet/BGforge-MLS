import moduleBase64 from "@bgforge/binary/wasm";
import { loadTransformCore, type TransformCore } from "./core";

declare const CORE_WASM_EXTERNAL: boolean;
declare function loadCoreBytes(): Uint8Array;
let core: TransformCore | undefined;

/** One portable transform instance per realm. Node bundles may load an installed wasm file. */
export function defaultTransformCore(): TransformCore {
    if (!core) {
        // oxlint-disable-next-line unicorn/no-typeof-undefined -- The flag is absent in portable libraries.
        const external = typeof CORE_WASM_EXTERNAL !== "undefined" && CORE_WASM_EXTERNAL;
        const bytes = external ? loadCoreBytes() : decode(moduleBase64);
        core = loadTransformCore(bytes);
    }
    return core;
}

function decode(value: string): Uint8Array {
    const decoded = atob(value);
    const bytes = new Uint8Array(decoded.length);
    for (let i = 0; i < decoded.length; i++) bytes[i] = decoded.codePointAt(i)!;
    return bytes;
}
