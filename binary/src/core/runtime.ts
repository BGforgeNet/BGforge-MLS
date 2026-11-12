/** The synchronous parser API shares one instance per JS realm; each temporary document is freed by its caller. */
import moduleBase64 from "../../wasm/module";
import { instantiateCoreSync, type Core } from "./wasm";
let core: Core | undefined;
export function defaultCore(): Core {
    core ??= instantiateCoreSync(Uint8Array.from(atob(moduleBase64), (c) => c.codePointAt(0)!));
    return core;
}
