import type { DDialogData } from "@bgforge/shared/dialog-types";

/** The portable core's JSON boundary for unmodified TD buffers. */
export interface TDSourceCore {
    memory: { buffer: ArrayBufferLike };
    alloc(length: number): number;
    dealloc(pointer: number, length: number): void;
    out_ptr(): number;
    out_len(): number;
    transform_td_source(pointer: number, length: number): number;
}

/** One core instance can serve successive unsaved buffers without a filesystem. */
export function createTDSourceParser(core: TDSourceCore): (source: string) => DDialogData {
    const encoder = new TextEncoder();
    const decoder = new TextDecoder();
    return (source) => {
        const input = encoder.encode(JSON.stringify([source]));
        const pointer = core.alloc(input.length);
        try {
            new Uint8Array(core.memory.buffer, pointer, input.length).set(input);
            const status = core.transform_td_source(pointer, input.length);
            const output = decoder.decode(new Uint8Array(core.memory.buffer, core.out_ptr(), core.out_len()));
            if (status !== 0) throw new Error(`TD source parse transport: ${output}`);
            const results = JSON.parse(output) as DDialogData[];
            const result = results[0];
            if (!result || results.length !== 1 || !Array.isArray(result.blocks) || !Array.isArray(result.states)) {
                throw new Error("TD source parse transport returned an invalid model");
            }
            return result;
        } finally {
            core.dealloc(pointer, input.length);
        }
    };
}
