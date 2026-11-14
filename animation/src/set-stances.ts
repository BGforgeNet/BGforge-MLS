/**
 * One animation set's stance list, resolved against the archive.
 *
 * Resource lookup stays in the host; native operations resolve member and stance semantics. The overlay
 * geometry helpers also serve the editor's document model.
 */
import { defaultCore } from "@bgforge/binary/core";
import { isBamV2, readBamV1Tables, readBamV2Structure } from "@bgforge/image";
import {
    type IeDirectionSlot,
    type IeScheme,
    ieBandsOfStride,
    interpretIeDirections,
} from "@bgforge/image/ie-direction";
import { type AnimationSet, armourLevels } from "./animation-index";
import { type FileBands, type SetStance, bandsOverlaying, schemeForStride } from "./animation-schemes/bands";
import { type SchemeMember } from "./animation-schemes/members";
import { type MergedTables, type PartTables, mergeParts } from "./animation-schemes/part-tables";
import { registerInventory, resolveMembers, wireSet } from "./core-members";
import type { GameHandle } from "./game-handle";
import { type SkippedResource, noteSkipped, resourceName } from "./skipped";

export interface StanceIo {
    exists(resref: string): boolean;
    read(resref: string): Uint8Array | undefined;
    readPage?(page: number): Uint8Array | undefined;
    /**
     * Where the readers built on this io record each member they passed over, and why. Absent on an io that
     * tracks nothing; `stanceIo` supplies one that fills as the members are read.
     */
    skipped?: SkippedResource[];
}

/** Reads a set's members out of an open game, treating an unreadable member as a missing one. */
export function stanceIo(
    game: Pick<GameHandle, "canRead" | "read"> & Partial<Pick<GameHandle, "list">>,
): StanceIo & { skipped: SkippedResource[] } {
    const skipped: SkippedResource[] = [];
    const read = (resref: string): Uint8Array | undefined => {
        if (!game.canRead(resref, "bam")) return undefined;
        try {
            return game.read(resref, "bam");
        } catch (error) {
            // One unreadable member is a missing row, not a dead page - the posture the index takes too.
            noteSkipped(skipped, resourceName(resref, "bam"), error);
            return undefined;
        }
    };
    const exists = (resref: string) => game.canRead(resref, "bam");
    if (game.list)
        registerInventory(
            exists,
            game
                .list()
                .filter((ref) => ref.ext?.toLowerCase() === "bam")
                .map((ref) => ref.resref.toUpperCase()),
        );
    return {
        exists,
        read,
        skipped,
        readPage: (page) => {
            const name = `MOS${String(page).padStart(4, "0")}`;
            return game.canRead(name, "pvrz") ? game.read(name, "pvrz") : undefined;
        },
    };
}

/**
 * A file whose cycles fit no direction scheme, as ONE band holding all of them.
 *
 * Every stance is a band, so a member no scheme reads contributes no row and its art is unreachable - and a
 * set whose only member reads that way could not be opened at all, refused with the message for an install
 * that ships nothing. The effect families are where this lands: a gib splatter stores ten unrelated
 * pictures, and no arrangement of facings divides them.
 *
 * The slots carry no facing, which is the reading rather than a gap in it. Cycles holding no art are left
 * out, the same way `partitionBlocks` drops them, so an empty file still yields no stance.
 */
function wholeFileBand(merged: MergedTables): FileBands {
    const slots: IeDirectionSlot[] = merged.sequences.flatMap((_, seqIndex) =>
        merged.holdsArt[seqIndex] === true ? [{ seqIndex, facing: "none" as const }] : [],
    );
    return { bands: [slots], artCycles: [slots.length], scheme: undefined, confidence: "inferred" };
}

/**
 * Cut a member's cycles into direction bands.
 *
 * A set that declares its stride is banded at it; the rest fall back to reading the block structure,
 * which is what a lone file offers and what the image editor has always done.
 */
function bandsOf(
    parts: readonly string[],
    io: StanceIo,
    stride: number | undefined,
    coarse: boolean,
    overlaying?: FileBands,
): FileBands | undefined {
    const tables: PartTables[] = [];
    for (const resref of parts) {
        const bytes = io.read(resref);
        if (bytes === undefined) continue;
        try {
            tables.push(memberTables(bytes));
        } catch (error) {
            // One unreadable part is a lost piece, not a dead row - the posture the index takes too.
            noteSkipped(io.skipped, resourceName(resref, "bam"), error);
        }
    }
    const merged = mergeParts(tables);
    if (merged === undefined) return undefined;
    /** How many of each band's cycles hold art - a band with none is the skeleton a packed file carries. */
    const artCycles = (bands: readonly (readonly IeDirectionSlot[])[]): number[] =>
        bands.map((slots) => slots.filter((slot) => merged.holdsArt[slot.seqIndex] === true).length);
    if (overlaying !== undefined) {
        // The geometry and the scheme are the base's; which of those bands DRAW stays this file's own,
        // since an overlay need not cover every stance the thing it is drawn over has.
        const bands = bandsOverlaying(overlaying, merged.sequences.length);
        return { bands, artCycles: artCycles(bands), scheme: overlaying.scheme, confidence: overlaying.confidence };
    }
    if (stride !== undefined) {
        const bands = ieBandsOfStride(merged.sequences, merged.frameCount, stride, coarse);
        // The stride came from the animation's own declared type, so the facings on them are declared too.
        // A stride the block table has a scheme for keeps its stance names; a wider one is numbered.
        return bands === undefined
            ? undefined
            : { bands, artCycles: artCycles(bands), scheme: schemeForStride(stride), confidence: "declared" };
    }
    const analysis = interpretIeDirections(merged.sequences, merged.frameCount);
    if (analysis === undefined) return wholeFileBand(merged);
    // `detected` is the interpreter's own strong fingerprint for the scheme it chose; without it the
    // facings are a reading of block structure, good enough to draw and not to write a target from.
    return {
        bands: analysis.groups,
        artCycles: artCycles(analysis.groups),
        scheme: analysis.scheme,
        // A merge across parts is itself the identification. The fingerprint the interpreter looks for is a
        // base file's PADDED eastern slots, and merging the twin fills exactly those - so a member that
        // pairs loses the mark while gaining the art it names, and its facings would come back as a bare
        // cycle list a converter into a mirroring target would silently drop the eastern frames of. Only
        // the unmirrored schemes divide a picture between files this way: a spatial split hands every
        // cycle to the same part, since its quarters draw the same moments.
        confidence: analysis.detected || merged.contributors > 1 ? "declared" : "inferred",
    };
}

/** Whether a member is the inventory paperdoll rather than something a rose can be drawn from. */
export function isPaperdoll(member: SchemeMember): boolean {
    return member.action.id === "paperdoll";
}

/**
 * The armour levels this set actually draws a body at, lowest first.
 *
 * The DECLARED count belongs to the animation family, not to the install: a classic archive ships no
 * plate-armoured thief, so offering the declared four hands the reader three empty rows. Both reference
 * implementations derive the count from the archive for the same reason.
 *
 * The paperdoll is excluded because it is keyed by its own prefix: a level whose only surviving file is an
 * inventory image draws no body, and counting it would offer a level nothing animates at.
 */
export function drawnArmourLevels(set: AnimationSet, exists: (resref: string) => boolean): number[] {
    return armourLevels(set).filter((level) => setMembers(set, level, exists).some((member) => !isPaperdoll(member)));
}

export function setMembers(set: AnimationSet, armour: number, exists: (resref: string) => boolean): SchemeMember[] {
    return resolveMembers(set, armour, exists).members;
}

export function setStances(set: AnimationSet, armour: number, io: StanceIo): SetStance[] {
    const members = setMembers(set, armour, io.exists);
    const tables: Record<string, PartTables> = {};
    for (const name of new Set(members.flatMap((member) => member.parts))) {
        const bytes = io.read(name);
        if (bytes === undefined) continue;
        try {
            tables[name] = memberTables(bytes);
        } catch (error) {
            noteSkipped(io.skipped, resourceName(name, "bam"), error);
        }
    }
    const input = { set: wireSet(set), armour, tables };
    return defaultCore().animationCall(new TextEncoder().encode(JSON.stringify(input)), {
        op: "stances",
        available: members.flatMap((member) => member.parts),
    });
}

export function memberTables(bytes: Uint8Array): PartTables {
    if (isBamV2(bytes)) {
        const structure = readBamV2Structure(bytes);
        return {
            sequences: structure.cycles.map((cycle) => ({
                frameRefs: Array.from({ length: cycle.frameCount }, (_, index) => cycle.frameStart + index),
                facing: "none",
            })),
            frameCount: structure.frames.length,
            frameAreas: structure.frames.map((frame) => frame.width * frame.height),
        };
    }
    const { sequences, frameCount, frameAreas } = readBamV1Tables(bytes);
    return { sequences, frameCount, frameAreas };
}

/**
 * The band width to read an overlay member at: the one the member it is drawn over is read at.
 *
 * For a surface that bands ONE member and so cannot see the base - the editor panel reinterprets whatever
 * member is open, and an overlay's own files need not carry the structure to cut on (`bandsOverlaying`).
 * Undefined where the member overlays nothing, or where the base's bands are not all one width: a stride
 * cannot express those, and inventing one would cut the overlay somewhere the base does not.
 *
 * A base read as ONE whole-file band (`wholeFileBand`) would lend its cycle count as a stride, which is not
 * one. Left unguarded: no overlay in the three measured installs sits over such a base, and a guard for a
 * pairing no install ships would be untested code on the path every real overlay takes.
 */
export function overlaidStride(
    set: AnimationSet,
    armour: number,
    io: StanceIo,
    member: SchemeMember,
): { stride: number; scheme?: IeScheme } | undefined {
    if (member.overlays === undefined) return undefined;
    const base = setMembers(set, armour, io.exists).find((row) => row.resref === member.overlays);
    if (base === undefined) return undefined;
    const bands = bandsOf(base.parts, io, set.bandStride, set.coarseBands === true);
    const stride = bands?.bands[0]?.length;
    if (bands === undefined || stride === undefined) return undefined;
    if (!bands.bands.every((slots) => slots.length === stride)) return undefined;
    return { stride, ...(bands.scheme === undefined ? {} : { scheme: bands.scheme }) };
}
