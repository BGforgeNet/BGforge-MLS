/** The synchronous parser API shares one instance per JS realm; each temporary document is freed by its caller. */
import moduleBase64 from "../../wasm/module";
import { instantiateCoreSync, type Core } from "./wasm";
// Node extension/server builds replace the flag and inject the installed-file loader.
// Library and browser builds retain their portable embedded module without a filesystem import.
declare const CORE_WASM_EXTERNAL: boolean;
declare function loadCoreBytes(): Uint8Array;
let core: Core | undefined;
export function defaultCore(): Core {
    core ??= instantiateCoreSync(
        // oxlint-disable-next-line unicorn/no-typeof-undefined -- The build-time name is absent in portable libraries.
        typeof CORE_WASM_EXTERNAL !== "undefined" && CORE_WASM_EXTERNAL
            ? loadCoreBytes()
            : Uint8Array.from(atob(moduleBase64), (c) => c.codePointAt(0)!),
    );
    return core;
}
