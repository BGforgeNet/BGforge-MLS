/**
 * The files one animation draws, for every layout but `character`.
 *
 * Decided against the archive rather than against a table, exactly as the character scheme decides its
 * actions: which cycles an animation ships varies per animation, and offering one the install lacks would
 * resolve to a name nothing can open.
 *
 * An action-code member carries the stance its suffix names, since the mapping from suffix to stance is a
 * documented property of the naming scheme rather than a guess. The suffix stays in the label beside it:
 * it is what the filename shows, and it is what a reader comparing this against an archive listing needs.
 * Codes the sources do not agree on keep the bare suffix - see `ACTION_CODES`.
 *
 * The cycle and quadrant layouts keep their bare `G1`/`G11` suffixes here, because such a file packs
 * SEVERAL stances as consecutive direction bands; naming those is the band layer's job, not the file's.
 */

import { type NeutralActionRef } from "./actions";

export interface SchemeMember {
    /** What identifies the FILE: the suffix, or the resref itself where the layout has no suffix. */
    label: string;
    /**
     * What a stance list calls this member where the member IS one stance.
     *
     * Differs from `label` only for the family that names a file after the stance it holds: there the label
     * leads with the code, which identifies the file in an archive listing, and the name is the stance
     * alone. Both come off one table at one site, so neither can drift from the other.
     */
    name: string;
    /**
     * What this member depicts, decoded from the code its name carries.
     *
     * Decided here rather than by a reader of the label, because this is the only layer that knows which
     * naming family produced the code - and `A4` means a ranged attack in one family and a two-handed
     * backslash in another.
     */
    action: NeutralActionRef;
    /** The file that identifies this member - the first one it draws. */
    resref: string;
    /**
     * Every file this member draws from, the one it is named for first.
     *
     * More than one where the picture is split (a quadrant animation ships four files holding one quarter
     * each) or where the facings are (an unmirrored scheme keeps its eastern ones in an `E` twin). Neither
     * is a set of alternatives: they are ONE member here and the caller composes them.
     */
    parts: readonly string[];
    /**
     * Which second set of files this member came from, where it came from one - absent for a base member.
     *
     * Carried beside the label rather than read back out of it: a consumer that names bands from a block
     * table discards the member's label, and the two runs are then indistinguishable (`bands.ts`).
     */
    layer?: string;
    /**
     * The base member this one is drawn over, by its resref - absent for a base member, and for a layer
     * member the base does not have a counterpart for.
     *
     * An overlay's band geometry is the base's, and its own files need not carry enough structure to say
     * so, which is why the relation is declared here rather than re-derived from the two labels.
     */
    overlays?: string;
    /**
     * The one band of a SHARED skeleton this file is named for - absent where the file's bands are its own.
     *
     * A family that splits one skeleton across several files ships each of them carrying its neighbours'
     * bands as well, holding the same cycles at the same frame counts. Every one of those bands draws, so
     * a stance list keyed on that alone offers the same clip once per file that happens to carry it. This
     * says which of them the file is FOR, and the surplus stays reachable through the file that owns it.
     */
    ownBand?: number;
}
