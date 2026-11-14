/**
 * The character scheme: which file a set draws for a given armour level and action.
 *
 * A name is `<prefix><armour><action>`, and the prefix is the one the set declares FOR THAT LEVEL - the
 * fourth letter is an armour-family letter, so one set draws `CDMB1..3` and `CDMC4`. The inventory image is
 * the exception twice over: it takes the set's paperdoll prefix rather than its body one, so an aliasing set
 * keeps its own.
 *
 * Deliberately no cycle here. Which stored cycle is which facing is a property of the frames, not of the
 * name - `binary-editor/src/image/model/ie-direction.ts` detects it from the parsed animation, and a table here would be a
 * second derivation of a fact that module already owns.
 */
import { type IeGroup, ieBlocks } from "../group-labels";

/** The character family bands at nine cycles - the sixteen-point scheme's stored western arc. */
const CHARACTER_SCHEME = "ie9";

export type Action =
    /** `A1`..`A9` - grip and weapon vary by number. */
    | { kind: "attack"; detail: number }
    /** `CA`. */
    | { kind: "cast" }
    /** `G1`, then `G11`..`G19`. */
    | { kind: "misc"; detail: number }
    /** `SA` bow, `SS` sling, `SX` crossbow. */
    | { kind: "shoot"; weapon: "bow" | "sling" | "crossbow" }
    /** `INV` - the inventory paperdoll, drawn from its own prefix. */
    | { kind: "paperdoll" };

const SHOT: Record<"bow" | "sling" | "crossbow", string> = { bow: "A", sling: "S", crossbow: "X" };

/**
 * The trailing characters that name an action within one armour level.
 *
 * Exported because the same characters are what says WHAT the action depicts: the naming tables decode
 * `A5` into a thrust, and a caller that re-derived the code from a label would be reading prose.
 */
export function characterActionCode(action: Action): string {
    switch (action.kind) {
        case "attack":
            return `A${action.detail}`;
        case "cast":
            return "CA";
        case "misc":
            return `G${action.detail}`;
        case "shoot":
            return `S${SHOT[action.weapon]}`;
        case "paperdoll":
            return "INV";
    }
}

/**
 * Where each misc file's art sits in the eleven-band skeleton they all carry.
 *
 * Measured per file across a classic and an Enhanced install: every `G` file holds the same eleven bands and
 * draws the one its digit names, so the digit is a position in that list rather than a sequence code. The
 * hit-and-death files draw a second band as well - the engine continues one into the next - and a converted
 * source has only the one action, so each is written at its own band alone.
 */
const MISC_BAND: Readonly<Record<string, number>> = {
    G11: 0,
    G1: 1,
    G12: 2,
    G13: 3,
    G14: 4,
    G15: 5,
    G16: 6,
    G17: 7,
    G18: 8,
    G19: 9,
};

/** Bands in a misc file, and in a cast file - the four conjure and release pairs. */
const MISC_BANDS = 11;

/**
 * What a misc file depicts, from the block its art sits in.
 *
 * Read from the block table rather than restated here: the same eleven blocks are what a picker lists for a
 * packed file, so a second set of words for them would be two names for one thing. Undefined for a code the
 * family's open space carries and the table does not name.
 */
export function characterMiscBlock(detail: number): IeGroup | undefined {
    const at = MISC_BAND[`G${detail}`];
    return at === undefined ? undefined : ieBlocks("g1", CHARACTER_SCHEME, MISC_BANDS)?.[at];
}
