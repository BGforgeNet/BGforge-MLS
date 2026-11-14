/** Host inflation and core-owned BAMC framing. */
import { ieBytes } from "../ie-core.ts";

export function isBamc(bytes: Uint8Array): boolean {
    return bytes[0] === 0x42 && bytes[1] === 0x41 && bytes[2] === 0x4d && bytes[3] === 0x43;
}
export function decodeBamc(bytes: Uint8Array): Uint8Array {
    return new Uint8Array(ieBytes(bytes, "bamc-inner"));
}
export function encodeBamc(bytes: Uint8Array): Uint8Array {
    return ieBytes(bytes, "bamc-wrapper");
}
