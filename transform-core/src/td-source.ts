import type { DDialogData } from "@bgforge/shared/dialog-types";
import { invokeCore } from "./abi";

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
export function createTDSourceParser(core: TDSourceCore, browser = false): (source: string) => DDialogData {
    return (source) => {
        const invalid = browser ? "Invalid TD source model" : "TD source parse transport returned an invalid model";
        const result = invokeCore(
            core,
            source,
            (pointer, length) => core.transform_td_source(pointer, length),
            browser ? "Transform transport" : "TD source parse transport",
            browser ? "Invalid transform response" : invalid,
        );
        if (
            typeof result !== "object" ||
            result === null ||
            !("blocks" in result) ||
            !Array.isArray(result.blocks) ||
            !("states" in result) ||
            !Array.isArray(result.states)
        ) {
            throw new Error(invalid);
        }
        // The core owns the dialog schema; the envelope and model arrays were checked above.
        return result as DDialogData;
    };
}
