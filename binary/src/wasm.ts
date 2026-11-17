import moduleBase64 from "../wasm/module";

// Keep the encoded bytes out of declarations consumed by other packages.
const encodedModule: string = moduleBase64;

/** Portable core bytes encoded for bundlers that cannot load wasm assets directly. */
export default encodedModule;
