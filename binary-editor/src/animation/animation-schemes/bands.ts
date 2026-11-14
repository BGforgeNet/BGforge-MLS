/**
 * An animation set's stances: what a viewer lists, and which cycles each one draws.
 *
 * A stance is a direction BAND - one action stored as consecutive cycles, one per facing. Where that
 * band lives varies by layout: an action-code animation gives each stance its own file, while a `G` file
 * packs several as consecutive bands. Both arrive here as (file, band index), so a viewer offers one
 * uniform list and never makes the reader think in files.
 *
 * Naming is deliberately split. A file whose suffix names its stance is labelled by `members.ts`; the
 * bands inside a multi-stance file are labelled by the block table the image editor already uses, so the
 * two surfaces name the same block identically. Where neither pins a name, the band is numbered - the
 * same posture that table takes, and for the same reason.
 */
import { type IeDirectionSlot, type IeScheme } from "../../image/model/ie-direction.ts";
import { type SequenceCode } from "../group-labels";
import { type NeutralActionRef } from "./actions";

const IE_BAND_STRIDE = 8;

/**
 * The block scheme a declared stride implies, where one covers it.
 *
 * An eight-cycle band is the eight-slot scheme whether or not the eastern slots are drawn, so its bands
 * keep the block table's own stance names. A sixteen-cycle band matches no scheme the table knows, which
 * is why those bands are numbered instead.
 */
export function schemeForStride(stride: number): IeScheme | undefined {
    return stride === IE_BAND_STRIDE ? "ie8" : undefined;
}

/**
 * How the facings on a band were arrived at.
 *
 * `declared` means the animation's own type settled the stride, or the parse recognised the scheme's
 * fingerprint outright. `inferred` means the facings were assigned from block structure alone, which is
 * all a lone file offers - a reading good enough to draw, and not good enough for a converter to write a
 * target's direction slots from without saying so.
 */
export type BandConfidence = "declared" | "inferred";

/** One file's cycles, already cut into direction bands. */
export interface FileBands {
    bands: readonly (readonly IeDirectionSlot[])[];
    /**
     * How many of each band's cycles hold art, one count per band; zero is a band the file does not draw.
     *
     * A packed file carries every band of its family's skeleton and draws the one its own name promises, so
     * without this a file of eleven bands lists eleven stances of which one draws anything - and everything
     * downstream, a conversion's loss report included, then speaks about ten that are not there. A count
     * rather than a flag because a band drawing ONE cycle is a neighbour's bleed, not a stance.
     */
    artCycles: readonly number[];
    /** The block scheme, where one was resolved - what the block table keys its names on. */
    scheme: IeScheme | undefined;
    confidence: BandConfidence;
}

/** One row of the viewer's stance list. */
export interface SetStance {
    /** What the sidebar shows. */
    label: string;
    /**
     * Which sequence of the band this row is, where the block table names one.
     *
     * A band the engine plays for several sequences is several rows over the same cycles, so the band index
     * alone no longer identifies a row - this is what separates them. Absent on a numbered band, which names
     * no sequence to be one of.
     */
    code?: SequenceCode;
    /**
     * Set where this stance is the band drawn back to front.
     *
     * Getting up is the dying band reversed, in every family that names it. Without this the row would be
     * the dying row under another name, which is a worse answer than not offering it at all.
     */
    reversed?: true;
    /** What the member this band belongs to depicts - see `SchemeMember.action`. */
    action: NeutralActionRef;
    /** The file this band's cycles live in - what "open this" means, and what the bands were read from. */
    resref: string;
    /**
     * Every file the stance draws, `resref` first.
     *
     * One file for almost everything; four for a quadrant animation, whose quarters compose into a single
     * picture. The parts share a cycle structure, so one band index addresses the same moment in each.
     */
    parts: readonly string[];
    /** Which band of that file, counting from zero. */
    band: number;
    /**
     * The band's cycles: which stored sequence draws each facing.
     *
     * Carried rather than counted because the rose needs the sequence indices to lay tiles out, and a
     * separate count would be a second statement of the same fact.
     */
    slots: readonly IeDirectionSlot[];
    /** How the facings were arrived at - see `BandConfidence`. */
    confidence: BandConfidence;
}

/**
 * Every stance a set's members offer, in member order.
 *
 * `bandsFor` bands one MEMBER - every file it draws, not only the first. Which facings a band stores is
 * read off content, so a member whose art is split across files has to be banded as the whole picture:
 * banding the first file alone reports the facings that file happens to hold. A member it cannot answer
 * for is dropped rather than listed, since a row that resolves to nothing is worse than no row. Bands
 * with no drawable facing go the same way.
 *
 * `section` is the animation's own declared type, passed on to the block table: several sections pack
 * different stances into the same token, scheme and block count, so without it those files take another
 * family's names.
 */
/**
 * An overlay file's bands: the member it overlays, cut to the blocks its own cycles reach.
 *
 * The geometry is the base's by construction - an overlay is drawn over it facing for facing - and the
 * overlay's own files cannot always supply it: the burrowing family's is one still per cycle, which
 * leaves the block reader nothing to cut on and came back three facings short of its base.
 *
 * A shorter overlay carries a PREFIX of the base's blocks, the same rule a shorter file of a family
 * takes, so a block whose cycles it does not have is dropped rather than left addressing past its end.
 * Measured across both installs: eight of the nine overlay members match their base's cycle count
 * exactly, and Volo's stores five of its base's six blocks.
 *
 * Matching the base's BANDS is not matching its drawn facings, and one overlay looks like a defect for
 * that reason: Volo's weapon twin holds a copy of the western art where its base's twin holds the eastern
 * facings, so that member draws five facings from an eight-slot band. It is what the install ships.
 */
export function bandsOverlaying(base: FileBands, cycleCount: number): readonly (readonly IeDirectionSlot[])[] {
    return base.bands.filter((slots) => slots.every((slot) => slot.seqIndex < cycleCount));
}
