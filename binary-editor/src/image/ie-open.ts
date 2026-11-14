/** Open IE source tables with bounded host inflation for compressed BAM data. */
import { defaultCore, type CoreSource, type ImageMetadata } from "@bgforge/binary/core";
import { inflateSync } from "node:zlib";
import { MAX_INFLATED_BYTES } from "./limits.ts";

export function inflateBamHost(bytes: Uint8Array): Uint8Array {
    defaultCore().imageEncode(bytes.subarray(0, 12), {
        model: "indexed",
        frames: [],
        palette: null,
        format: "bamc-header",
    });
    return inflateSync(bytes.subarray(12), { maxOutputLength: MAX_INFLATED_BYTES });
}
export function openIeImage(bytes: Uint8Array | CoreSource, format: "bam" | "bmp"): ImageMetadata {
    let inner: Uint8Array | undefined;
    if (format === "bam" && bytes instanceof Uint8Array && bytes[3] === 0x43) {
        try {
            inner = inflateBamHost(bytes);
        } catch {
            // The core reports malformed wrappers and streams on the opened document.
        }
    }
    const result = inner
        ? defaultCore().imageOpenInflated(bytes, inner)
        : defaultCore().imageOpen(
              bytes,
              format,
              format === "bam" && !(bytes instanceof Uint8Array)
                  ? (source) => {
                        let inflated: Uint8Array | undefined;
                        if (source[3] === 0x43) {
                            try {
                                inflated = inflateSync(source.subarray(12), { maxOutputLength: MAX_INFLATED_BYTES });
                            } catch {
                                /* The core validates damaged streams. */
                            }
                        }
                        return inflated;
                    }
                  : undefined,
          );
    if (!result.ok) throw new Error(result.diagnostics.map((d) => d.message).join("; "));
    return result.value;
}
export function openBamMetadata(bytes: Uint8Array | CoreSource): ImageMetadata {
    return openIeImage(bytes, "bam");
}
