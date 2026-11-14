import type { PvrTexture } from "../pvrz/texture.ts";
/**
 * Supplies the raw bytes of a PVRZ page, or undefined when it cannot be found.
 *
 * The host resolves sibling files and game resources.
 */
export type PvrzResolver = (page: number) => Uint8Array | undefined;

/** The resource a data block's page number refers to: a zero-padded four-digit MOS name. */
export function pvrzResourceName(page: number): string {
    return `MOS${String(page).padStart(4, "0")}.PVRZ`;
}

/**
 * Decoded pages kept across `decodeBamV2` calls, keyed by the page's own byte array, so a caller that hands
 * back the same bytes for the same page skips its inflate and BC decode.
 *
 * Holds the latest page only: an install's v2 BAMs come in runs over one page, and over the shipped EE
 * installs a larger cache adds almost no hits while each entry holds a whole decoded page.
 */
export interface PvrzPageCache {
    decode(bytes: Uint8Array): PvrTexture;
}

export { createPvrzCoreCache as createPvrzPageCache, decodeBamV2Core as decodeBamV2 } from "../ie-v2-core.ts";
