import type { DDialogData } from "@bgforge/shared/dialog-types";
import type { TransformKind, TransformRequest, TransformResult } from "./protocol";

interface TransformCore {
    memory: WebAssembly.Memory;
    alloc(length: number): number;
    dealloc(pointer: number, length: number): void;
    out_ptr(): number;
    out_len(): number;
    transform_td(pointer: number, length: number): number;
    transform_tbaf(pointer: number, length: number): number;
    transform_td_source(pointer: number, length: number): number;
}

export async function createTransformCore(bytes: ArrayBuffer) {
    const { instance } = await WebAssembly.instantiate(bytes, {});
    const exports = instance.exports;
    if (
        !(exports.memory instanceof WebAssembly.Memory) ||
        ["alloc", "dealloc", "out_ptr", "out_len", "transform_td", "transform_tbaf", "transform_td_source"].some(
            (name) => typeof exports[name] !== "function",
        )
    )
        throw new Error("The wasm module does not expose the transform core");
    // WebAssembly exports erase function signatures. The checked exports implement the core's JSON ABI.
    const core = exports as unknown as TransformCore;
    const encoder = new TextEncoder();
    const decoder = new TextDecoder();
    function invoke(operation: "transform_td" | "transform_tbaf" | "transform_td_source", input: unknown): unknown {
        const data = encoder.encode(JSON.stringify([input]));
        const pointer = core.alloc(data.length);
        try {
            new Uint8Array(core.memory.buffer, pointer, data.length).set(data);
            const status = core[operation](pointer, data.length);
            const text = decoder.decode(new Uint8Array(core.memory.buffer, core.out_ptr(), core.out_len()));
            if (status !== 0) throw new Error(`Transform transport: ${text}`);
            const results: unknown = JSON.parse(text);
            if (!Array.isArray(results) || results.length !== 1) throw new Error("Invalid transform response");
            return results[0];
        } finally {
            core.dealloc(pointer, data.length);
        }
    }
    return {
        transform(kind: TransformKind, request: TransformRequest): TransformResult {
            const result = invoke(kind === "td" ? "transform_td" : "transform_tbaf", request);
            if (
                typeof result !== "object" ||
                result === null ||
                !("status" in result) ||
                !["pending", "success", "refused"].includes(String(result.status))
            ) {
                throw new Error("Invalid transform result");
            }
            // The built core owns this result shape; the envelope and discriminant were checked above.
            return result as TransformResult;
        },
        parseTD(source: string): DDialogData {
            const model = invoke("transform_td_source", source);
            if (
                typeof model !== "object" ||
                model === null ||
                !("states" in model) ||
                !Array.isArray(model.states) ||
                !("blocks" in model) ||
                !Array.isArray(model.blocks)
            )
                throw new Error("Invalid TD source model");
            // The core returns the shared source-dialog schema after the envelope checks above.
            return model as DDialogData;
        },
    };
}
