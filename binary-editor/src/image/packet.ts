/** Typed projections of the core's immutable frame packet. */
import type { Frame, Rgba } from "./model/animation.ts";

export function packetPalette(packet: Uint8Array): Rgba[] | undefined {
    const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
    const count = view.getUint32(8, true);
    const size = view.getUint32(20, true);
    if (!size) return undefined;
    const start = 32 + count * 40;
    const palette: Rgba[] = [];
    for (let i = 0; i < 256; i++)
        palette.push({
            r: view.getUint8(start + i * 4),
            g: view.getUint8(start + i * 4 + 1),
            b: view.getUint8(start + i * 4 + 2),
            a: view.getUint8(start + i * 4 + 3),
        });
    return palette;
}
export function packetFrames(packet: Uint8Array, allowUnreadable = false): Frame[] {
    const view = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
    const frames: Frame[] = [];
    const count = view.getUint32(8, true);
    for (let i = 0; i < count; i++) {
        const at = 32 + i * 40;
        if (!allowUnreadable && view.getUint32(at + 28, true) === 0)
            throw new Error(`Frame ${view.getUint32(at, true)} is unreadable`);
        const offset = view.getUint32(at + 32, true);
        const length = view.getUint32(at + 36, true);
        const pixels = packet.subarray(offset, offset + length);
        frames.push({
            width: view.getUint32(at + 4, true),
            height: view.getUint32(at + 8, true),
            offsetX: view.getInt32(at + 12, true),
            offsetY: view.getInt32(at + 16, true),
            pixels,
            rawEncoding: pixels,
        });
    }
    return frames;
}
