import { defaultCore } from "@bgforge/binary/core";
import { packetPalette } from "../core.ts";
function falloutPalette() {
    return packetPalette(defaultCore().imageDefaultPalette())!;
}
export const DEFAULT_FALLOUT_PALETTE = falloutPalette();
