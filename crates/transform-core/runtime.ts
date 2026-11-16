import moduleBase64 from "../../binary/wasm/module";
import type { TransformCore } from "./transform";

declare const CORE_WASM_EXTERNAL: boolean;
declare function loadCoreBytes(): Uint8Array;
let core: TransformCore | undefined;

/** One portable transform instance per realm. Node bundles may load an installed wasm file. */
export function defaultTransformCore(): TransformCore {
    if (!core) {
        // The runtime supplies WebAssembly. A structural type also works without DOM library types.
        const api = (
            globalThis as unknown as {
                WebAssembly: {
                    Module: new (bytes: Uint8Array) => object;
                    Instance: new (module: object, imports: object) => { exports: object };
                };
            }
        ).WebAssembly;
        // oxlint-disable-next-line unicorn/no-typeof-undefined -- The flag is absent in portable libraries.
        const external = typeof CORE_WASM_EXTERNAL !== "undefined" && CORE_WASM_EXTERNAL;
        const bytes = external ? loadCoreBytes() : decode(moduleBase64);
        const instance = new api.Instance(new api.Module(bytes), {});
        // These exports belong to the pinned, built core module.
        core = instance.exports as TransformCore;
    }
    return core;
}

function decode(value: string): Uint8Array {
    const decoded = atob(value);
    const bytes = new Uint8Array(decoded.length);
    for (let i = 0; i < decoded.length; i++) bytes[i] = decoded.codePointAt(i)!;
    return bytes;
}
