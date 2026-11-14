/** Frozen PNG directory interchange through the shared byte core. */
import { defaultCore } from "@bgforge/binary/core";
import { type Animation, emptyPalette } from "../model/animation.ts";
import { encodeCore, openImage, packetFrames, packetPalette } from "../core.ts";
import { packArtifacts, unpackArtifacts } from "../core-artifacts.ts";
import { readManifest, writeManifest } from "./manifest.ts";

export function exportPngDirectory(anim: Animation): Map<string, Uint8Array> {
    return unpackArtifacts(encodeCore(anim, "directory", writeManifest(anim)));
}
export function importPngDirectory(files: Map<string, Uint8Array>): Animation {
    const doc = openImage(packArtifacts(files), "directory");
    try {
        const manifest = readManifest(doc.manifest);
        const packet = defaultCore().imageFrames(
            doc.handle,
            doc.frames.map((_, i) => i),
        );
        const frames = packetFrames(packet);
        for (const frame of frames) delete frame.rawEncoding;
        const sequences = doc.sequences.map((refs, i) => ({
            frameRefs: [...refs],
            facing: manifest.sequences[i]?.facing ?? "none",
        }));
        if (doc.model === "rgba")
            return { colorModel: "rgba", frames, sequences, meta: { ...manifest.meta, sourceFormat: "bamv2" } };
        return {
            frames,
            sequences,
            palette: packetPalette(packet) ?? emptyPalette(),
            meta: {
                ...manifest.meta,
                sourceFormat: manifest.meta.sourceFormat === "bamv2" ? "bam" : manifest.meta.sourceFormat,
            },
        };
    } finally {
        defaultCore().imageFree(doc.handle);
    }
}
