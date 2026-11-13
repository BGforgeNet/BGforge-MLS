import { defaultCore } from "@bgforge/binary/core";
import { openImage, packetPalette } from "../core.ts";
function falloutPalette() {
    const doc = openImage(new Uint8Array(), "fallout-palette");
    try {
        const palette = packetPalette(defaultCore().imageFrames(doc.handle, []));
        if (!palette) throw new Error("Default Fallout palette is unavailable");
        return palette;
    } finally {
        defaultCore().imageFree(doc.handle);
    }
}
export const DEFAULT_FALLOUT_PALETTE = falloutPalette();
