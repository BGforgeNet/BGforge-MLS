import { createTDSourceParser, type TDSourceCore } from "./td-source";
import { invokeCore } from "./abi";
import type { TransformKind, TransformRequest, TransformResult } from "./types";

export interface TransformCore extends TDSourceCore {
    transform_td(pointer: number, length: number): number;
    transform_tbaf(pointer: number, length: number): number;
}

function wasmApi() {
    // The runtime supplies WebAssembly; this structural view also supports DOM-less Node hosts.
    const api = (
        globalThis as unknown as {
            WebAssembly: {
                Module: new (bytes: Uint8Array) => object;
                Instance: new (module: object, imports: object) => { exports: Record<string, unknown> };
                Memory: new (descriptor: { initial: number }) => { buffer: ArrayBufferLike };
                instantiate(
                    bytes: ArrayBuffer,
                    imports: object,
                ): Promise<{ instance: { exports: Record<string, unknown> } }>;
            };
        }
    ).WebAssembly;
    return api;
}

function validateCore(exports: Record<string, unknown>, api: ReturnType<typeof wasmApi>): TransformCore {
    if (
        !(exports.memory instanceof api.Memory) ||
        ["alloc", "dealloc", "out_ptr", "out_len", "transform_td", "transform_tbaf", "transform_td_source"].some(
            (name) => typeof exports[name] !== "function",
        )
    )
        throw new Error("The wasm module does not expose the transform core");
    // WebAssembly exports erase function signatures. The checked exports implement the core's JSON ABI.
    return exports as unknown as TransformCore;
}

export function loadTransformCore(bytes: Uint8Array): TransformCore {
    const api = wasmApi();
    return validateCore(new api.Instance(new api.Module(bytes), {}).exports, api);
}

export function callTransform(
    core: TransformCore,
    kind: TransformKind,
    request: TransformRequest,
    browser = false,
): TransformResult {
    const result = invokeCore(
        core,
        request,
        (pointer, length) =>
            kind === "td" ? core.transform_td(pointer, length) : core.transform_tbaf(pointer, length),
        "Transform transport",
        browser ? "Invalid transform response" : "Transform transport returned no result",
    );
    if (!result && !browser) throw new Error("Transform transport returned no result");
    if (
        typeof result !== "object" ||
        result === null ||
        !("status" in result) ||
        !["pending", "success", "refused"].includes(String(result.status))
    )
        throw new Error("Invalid transform result");
    // The pinned core owns the result schema; the envelope and discriminant were checked above.
    return result as TransformResult;
}

export async function createTransformCore(bytes: ArrayBuffer) {
    const api = wasmApi();
    const { instance } = await api.instantiate(bytes, {});
    const core = validateCore(instance.exports, api);
    return {
        transform(kind: TransformKind, request: TransformRequest): TransformResult {
            return callTransform(core, kind, request, true);
        },
        parseTD: createTDSourceParser(core, true),
    };
}
