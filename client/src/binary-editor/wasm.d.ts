/** A wasm module a bundle entry imports: esbuild's binary loader (`--loader:.wasm=binary`) inlines it as bytes. */
declare module "*.wasm" {
    const bytes: Uint8Array;
    export default bytes;
}
