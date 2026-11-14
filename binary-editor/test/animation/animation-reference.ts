/** Optional independent bundle for comparisons against a fixed implementation. */
import { createRequire } from "node:module";
import type * as Animation from "../../src/animation/index";
import type { buildAnimationIndex } from "../../src/animation/animation-index";
import type { tableForFlavour } from "../../src/animation/animation-tables/index";
import type { parseAnimationIni } from "../../src/animation/animation-ini";
import type { writeNeutralSet } from "../../src/animation/neutral/write";

type Reference = Pick<
    typeof Animation,
    "writeAnimationIni" | "readNeutralSet" | "convertSet" | "setMembers" | "setStances"
> & {
    buildAnimationIndex: typeof buildAnimationIndex;
    tableForFlavour: typeof tableForFlavour;
    parseAnimationIni: typeof parseAnimationIni;
    writeNeutralSet: typeof writeNeutralSet;
};
const filename = process.env.BGFORGE_ANIMATION_REFERENCE;
export const hasReference = filename !== undefined;
let loaded: Reference | undefined;

export function reference(): Reference {
    if (!filename) throw new Error("An independent animation reference bundle is required");
    // The independently bundled facade supplies these typed projections, without runtime imports.
    loaded ??= createRequire(import.meta.url)(filename) as Reference;
    return loaded;
}
