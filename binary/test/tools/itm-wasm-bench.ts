// Decodes every ITM under a directory through the formats-ie wasm module in one Node process, for timing against the
// native decoder. Runs under plain `node` (type stripping), so its time carries no tsx start-up:
//   node binary/test/tools/itm-wasm-bench.ts <formats_ie_wasm.wasm> <dir>
import fs from "node:fs";
import path from "node:path";

interface ModuleExports {
    readonly memory: { readonly buffer: ArrayBuffer };
    alloc(n: number): number;
    dealloc(p: number, n: number): void;
    itm_decode_only(p: number, n: number): number;
}

/** The one member of Node's `WebAssembly` global this script calls; this package's tsconfig carries no wasm lib. */
interface WebAssemblyGlobal {
    instantiate(bytes: Uint8Array, imports: object): Promise<{ instance: { exports: object } }>;
}

const [wasmPath, dir] = process.argv.slice(2);
if (wasmPath === undefined || dir === undefined) throw new Error("usage: itm-wasm-bench.ts <module.wasm> <dir>");

// Typed by the member used (see WebAssemblyGlobal); Node always provides the global.
const webAssembly = (globalThis as unknown as { WebAssembly: WebAssemblyGlobal }).WebAssembly;
const { instance } = await webAssembly.instantiate(fs.readFileSync(wasmPath), {});
// The export shape is the C ABI in crates/formats-ie-wasm/src/lib.rs.
const exports = instance.exports as ModuleExports;
if (typeof exports.itm_decode_only !== "function") throw new Error("the module does not export itm_decode_only");

// Every file read before timing starts: the in-process figure is the copy into linear memory plus the decode.
const inputs = fs
    .readdirSync(dir, { recursive: true, encoding: "utf8" })
    .filter((rel) => rel.toLowerCase().endsWith(".itm"))
    .sort()
    .map((rel) => fs.readFileSync(path.join(dir, rel)));
const start = performance.now();
let decoded = 0;
for (const input of inputs) {
    const at = exports.alloc(input.length);
    new Uint8Array(exports.memory.buffer, at, input.length).set(input);
    decoded += exports.itm_decode_only(at, input.length);
    exports.dealloc(at, input.length);
}
const elapsed = performance.now() - start;
console.log(`${decoded} decoded, ${inputs.length - decoded} refused, inProcessMs=${elapsed.toFixed(1)}`);
