import { defaultCore } from "@bgforge/binary/core";
import { packetPalette } from "../core.ts";
function falloutPalette() {
    const palette = packetPalette(defaultCore().imageDefaultPalette());
    if (!palette) throw new Error("Default Fallout palette is unavailable");
    return palette;
}
export const DEFAULT_FALLOUT_PALETTE = falloutPalette();
