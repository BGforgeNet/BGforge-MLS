import { decodeBcCore } from "../ie-v2-core.ts";
export function decodeBc1(blocks: Uint8Array, width: number, height: number): Uint8Array {
    return decodeBcCore(blocks, width, height, "bc1");
}
export function decodeBc3(blocks: Uint8Array, width: number, height: number): Uint8Array {
    return decodeBcCore(blocks, width, height, "bc3");
}
export { encodeBc3Core as encodeBc3 } from "../ie-v2-core.ts";
