/**
 * Convert a whole set into a target's own scheme: plan, rebuild, name, serialize, and say what it cost.
 *
 * Nothing here decides anything the layers below have not already decided. The planner says whether the
 * conversion goes ahead and what it loses, the file builder lays a source file out in the target's blocks,
 * and the naming tables say what the target calls each action. This is the order they run in, plus the two
 * decisions that only exist for a whole set: which target code each action takes when several want the same
 * one, and whether a member's eastern half goes into a companion file.
 *
 * Refusals are for what CANNOT be represented, and nothing is written for one - a half-written set in a
 * game's override folder is worse than no set, because the engine will happily draw it.
 */
import { type LossReport, type UnevenRotations } from "../../image/index.ts";
import { type ActionScheme } from "../animation-schemes/actions";
import { convertSetCore } from "../core-set";
import { type NeutralSet } from "../neutral/model";
import { type BamContainer, type MemberWrite } from "../neutral/write";
import { type ConversionTarget } from "./target";

export function convertSet(set: NeutralSet, target: ConversionTarget, options: ConversionOptions): ConversionResult {
    return convertSetCore(set, target, options);
}

export interface ConversionOptions {
    /** The stem the target's filenames take - the caller's choice, like the id. */
    prefix: string;
    /** Which naming family the output is written in. Independent of the target's direction profile: both
     *  the character and the two-letter families ship eight-point mirrored animations. */
    scheme: ActionScheme;
    /** The animation id the converted set is to be declared under - stated in the notes, not written. */
    targetId: number;
    /** Whether to write the companion notes file. On unless asked otherwise. */
    notes?: boolean;
    /**
     * The BAM container every written member takes, or absent to keep each member's own.
     *
     * A conversion writes a whole set at once, so "the source's own" is per FILE and a set read out of an
     * install can genuinely mix the two. Naming one makes the output uniform; naming none is the older
     * behaviour and still the default. Nothing for a target that writes FRMs, which have no BAM container.
     */
    container?: BamContainer;
    /**
     * How rotations of differing length are made equal, for a Fallout target.
     *
     * Only that target asks: an FRM's six rotations share one frame count and an Infinity Engine source
     * routinely differs by a frame or two between facings, so every directional conversion resolves it.
     * See `UnevenRotations` for the three answers.
     */
    unevenRotations?: UnevenRotations;
}

export type ConversionResult =
    | { outcome: "refused"; reason: string }
    | {
          outcome: "lossless" | "lossy";
          report: LossReport;
          writes: MemberWrite[];
          /** The companion notes, or undefined where the caller asked for none. */
          notes: string | undefined;
      };
