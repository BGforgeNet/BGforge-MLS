import type { TDSourceCore } from "./td-source";

/** Executes one JSON ABI call and releases its input allocation on every exit. */
export function invokeCore(
    core: TDSourceCore,
    input: unknown,
    operation: (pointer: number, length: number) => number,
    prefix: string,
    invalid: string,
): unknown {
    const data = new TextEncoder().encode(JSON.stringify([input]));
    const pointer = core.alloc(data.length);
    try {
        new Uint8Array(core.memory.buffer, pointer, data.length).set(data);
        const status = operation(pointer, data.length);
        const text = new TextDecoder().decode(new Uint8Array(core.memory.buffer, core.out_ptr(), core.out_len()));
        if (status !== 0) throw new Error(`${prefix}: ${text}`);
        const results: unknown = JSON.parse(text);
        if (!Array.isArray(results) || results.length !== 1) throw new Error(invalid);
        return results[0];
    } finally {
        core.dealloc(pointer, data.length);
    }
}
