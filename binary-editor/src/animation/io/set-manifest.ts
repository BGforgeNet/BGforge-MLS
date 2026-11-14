/**
 * Versioned on-disk manifest for an exported animation SET directory.
 *
 * The per-animation manifest in `@bgforge/binary-editor/image` describes one file's frames and sequences; this one sits a
 * level above it and describes which files a set is made of. An exported set folder therefore holds this
 * plus one ordinary animation directory per member, so both readers stay unchanged and neither has to know
 * about the other's level.
 *
 * A FROZEN wire format, like its sibling: a new field on `AnimationSet` is a conscious mapping decision
 * here, not a silent addition to what a directory records.
 */

/** One exported member: the file it came from, and the folder its frames were written into. */
export interface SetManifestMember {
    resref: string;
    armour: number;
    /**
     * The folder holding this member's own animation directory, relative to the set folder.
     *
     * Carried rather than derived from the resref: an importer opens the folder this names, so a reader who
     * renames one fixes the manifest instead of the tool guessing at the mapping.
     */
    directory: string;
}

/** Where an exported set came from. Read by people, never keyed off on import. */
export interface SetManifestSource {
    id: number;
    title: string;
    /** The install the source was read from, absent where nothing named one. */
    flavour?: string;
}

export interface SetManifestV1 {
    manifestVersion: 1;
    kind: "bgforge-animation-set";
    source: SetManifestSource;
    members: SetManifestMember[];
}

import { defaultCore } from "@bgforge/binary/core";

export function readSetManifest(value: unknown): SetManifestV1 {
    return defaultCore().animationCall(new TextEncoder().encode(JSON.stringify(value) ?? "null"), {
        op: "set-manifest",
    });
}

export function writeSetManifest(input: { source: SetManifestSource; members: SetManifestMember[] }): SetManifestV1 {
    return readSetManifest({
        manifestVersion: 1,
        kind: "bgforge-animation-set",
        source: input.source,
        members: input.members,
    });
}
