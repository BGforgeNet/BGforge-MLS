// Loads the formats-ie wasm module in Node, decodes one ITM through it, and checks the JSON equals what the native
// `fgbin itm decode` prints for the same file. Usage:
//   pnpm exec tsx binary/test/tools/wasm-itm-smoke.ts <formats_ie_wasm.wasm> <file.itm> <fgbin>
import { execFileSync } from "node:child_process";
import fs from "node:fs";

interface ModuleExports {
    readonly memory: { readonly buffer: ArrayBuffer };
    alloc(n: number): number;
    dealloc(p: number, n: number): void;
    out_ptr(): number;
    out_len(): number;
    itm_decode(p: number, n: number): number;
}

/** The one member of Node's `WebAssembly` global this script calls. */
interface WebAssemblyGlobal {
    instantiate(bytes: Uint8Array, imports: object): Promise<{ instance: { exports: object } }>;
}

const [wasmPath, itmPath, fgbin] = process.argv.slice(2);
if (wasmPath === undefined || itmPath === undefined || fgbin === undefined) {
    throw new Error("usage: wasm-itm-smoke.ts <module.wasm> <file.itm> <fgbin>");
}

// This package's tsconfig carries no WebAssembly lib (nothing else in it runs wasm), so the global is typed here by
// the member used; Node always provides it.
const webAssembly = (globalThis as unknown as { WebAssembly: WebAssemblyGlobal }).WebAssembly;
const wasm = fs.readFileSync(wasmPath);
const { instance } = await webAssembly.instantiate(wasm, {});
// The module's export shape is the C ABI in crates/formats-ie-wasm/src/lib.rs; the checks below fail loudly if an
// export is missing.
const exports = instance.exports as ModuleExports;
for (const name of ["memory", "alloc", "dealloc", "out_ptr", "out_len", "itm_decode"] as const) {
    if (!(name in exports)) throw new Error(`the module does not export ${name}`);
}

const input = fs.readFileSync(itmPath);
const at = exports.alloc(input.length);
new Uint8Array(exports.memory.buffer, at, input.length).set(input);
const status = exports.itm_decode(at, input.length);
exports.dealloc(at, input.length);
const text = new TextDecoder().decode(new Uint8Array(exports.memory.buffer, exports.out_ptr(), exports.out_len()));
if (status !== 1) throw new Error(`the module refused ${itmPath}: ${text}`);

const native = execFileSync(fgbin, ["itm", "decode", itmPath], { encoding: "utf8", timeout: 30_000 }).trimEnd();
if (text !== native) {
    const diff = [...text].findIndex((c, i) => c !== native[i]);
    throw new Error(
        `wasm and native JSON differ at character ${diff}: ${text.slice(diff, diff + 60)} | ${native.slice(diff, diff + 60)}`,
    );
}
console.log(`identical JSON (${text.length} characters); module ${wasm.length} bytes`);
