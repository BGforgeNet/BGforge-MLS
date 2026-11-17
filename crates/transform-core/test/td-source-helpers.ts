import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import type { DDialogData } from "@bgforge/shared/dialog-types";
import { SPAWN_TIMEOUT_MS } from "@bgforge/shared/spawn-timeout";
import { REPO_ROOT } from "../../../transpilers/test/repo-root";
import type { PrepareRequest } from "../../../transpilers/test/oracle/differential";
import { createTDSourceParser, type TDSourceCore } from "@bgforge/transform-core";

export function nativeSourceModels(sources: readonly string[]): DDialogData[] {
    const child = spawnSync(path.join(REPO_ROOT, "target/debug/examples/td_source"), {
        input: JSON.stringify(sources),
        encoding: "utf8",
        maxBuffer: 32 * 1024 * 1024,
        timeout: SPAWN_TIMEOUT_MS,
    });
    if (child.error) throw child.error;
    if (child.status !== 0) throw new Error(`TD source transport exited ${child.status}: ${child.stderr}`);
    return JSON.parse(child.stdout) as DDialogData[];
}

let wasmParser: ((source: string) => DDialogData) | undefined;
interface TDCore extends TDSourceCore {
    transform_td(pointer: number, length: number): number;
}
let wasmCore: TDCore | undefined;
function core(): TDCore {
    if (!wasmCore) {
        // Node supplies WebAssembly; the comparison project uses no DOM library types.
        const api = (
            globalThis as unknown as {
                WebAssembly: {
                    Module: new (bytes: Uint8Array) => object;
                    Instance: new (module: object, imports: object) => { exports: object };
                };
            }
        ).WebAssembly;
        const module = new api.Module(fs.readFileSync(path.join(REPO_ROOT, "binary/wasm/formats-ie.wasm")));
        const instance = new api.Instance(module, {});
        wasmCore = instance.exports as TDCore;
    }
    return wasmCore;
}
export function wasmSourceModel(source: string): DDialogData {
    wasmParser ??= createTDSourceParser(core());
    return wasmParser(source);
}

export function wasmTDOutputs(inputs: readonly PrepareRequest[]): string[] {
    const wasm = core();
    const bytes = new TextEncoder().encode(JSON.stringify(inputs));
    const pointer = wasm.alloc(bytes.length);
    try {
        new Uint8Array(wasm.memory.buffer, pointer, bytes.length).set(bytes);
        const status = wasm.transform_td(pointer, bytes.length);
        const output = new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, wasm.out_ptr(), wasm.out_len()));
        if (status !== 0) throw new Error(output);
        const results = JSON.parse(output) as { status: string; artifacts?: { bytes: number[] }[] }[];
        return results.map((result) => {
            if (result.status !== "success" || !result.artifacts?.[0]) throw new Error(JSON.stringify(result));
            return new TextDecoder().decode(Uint8Array.from(result.artifacts[0].bytes));
        });
    } finally {
        wasm.dealloc(pointer, bytes.length);
    }
}

const nativeCache = new Map<string, DDialogData>();
function nativeSourceModel(source: string): DDialogData {
    let model = nativeCache.get(source);
    if (!model) {
        model = nativeSourceModels([source])[0];
        if (!model) throw new Error("Missing TD source result");
        nativeCache.set(source, model);
    }
    return structuredClone(model);
}
export const coreSourceParsers = [
    ["native", nativeSourceModel],
    ["wasm", wasmSourceModel],
] as const;
