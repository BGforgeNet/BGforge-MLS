/** Eager compatibility entry over the owned IE core. */
export { parseBamCore as parseBamV1 } from "../ie-core.ts";
import type { Rgba, Sequence } from "../model/animation.ts";

export interface BamV1Tables {
    palette: Rgba[];
    sequences: Sequence[];
    frameCount: number;
    transparentIndex: number;
    frameEntryOffset: number;
    frameAreas: number[];
}
