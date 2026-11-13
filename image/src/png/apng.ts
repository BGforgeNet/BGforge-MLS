/** APNG byte output uses the shared core; inputs retain indexed samples or RGBA pixels. */
import { type Rgba } from "../model/animation.ts";
import { apngCore } from "../core.ts";
export interface ApngFrame {
    width: number;
    height: number;
    pixels: Uint8Array;
}
export function encodeApng(frames: ApngFrame[], palette: Rgba[], transparentIndex: number, fps: number): Uint8Array {
    return apngCore(frames, palette, transparentIndex, fps);
}
export function encodeTruecolourApng(frames: ApngFrame[], fps: number): Uint8Array {
    return apngCore(frames, undefined, 0, fps);
}
