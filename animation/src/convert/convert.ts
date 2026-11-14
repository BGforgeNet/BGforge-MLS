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
import {
    type IndexedAnimation,
    type LossKind,
    type LossReport,
    type UnevenRotations,
    composeParts,
    isRgbaAnimation,
    splitIeBamBlocks,
} from "@bgforge/image";
import {
    type ActionScheme,
    encodeActionCodes,
    nameMember,
    namesArmour,
    namesOneFilePerAction,
} from "../animation-schemes/actions";
import { characterFileLayout } from "../animation-schemes/character";
import { type NeutralAction, type NeutralSet, type NeutralVariant } from "../neutral/model";
import { type BamContainer, type MemberWrite, serializeAsFrm, serializeMember } from "../neutral/write";
import { type BandLayout, buildTargetFile, seatInBandLayout, targetSlots } from "./build-file";
import { conversionNotes } from "./notes";
import { planConversion } from "./plan";
import { type ConversionTarget } from "./target";
import { convertSetCore } from "../core-set";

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

/** The bands of one source file, in the order the file stores them, keyed by the file they live in. */
function filesOf(variant: NeutralVariant): Map<string, NeutralAction[]> {
    const groups = new Map<string, NeutralAction[]>();
    for (const action of variant.actions) {
        const [resref] = action.resrefs;
        /* v8 ignore next -- an action exists because a file it draws was read */
        if (resref === undefined) continue;
        groups.set(resref, [...(groups.get(resref) ?? []), action]);
    }
    return groups;
}

/**
 * The source animation a file group draws.
 *
 * One file is itself; a member drawn from several - a sprite cut into quarters or tiles - is the picture
 * they draw TOGETHER, so it is assembled here. Every target this offers writes a member as one file, so
 * writing one quarter as the whole would be a wrong animation rather than a lossy one.
 *
 * Splitting a composed picture back into a target's OWN tiles is deliberately not built: no target offered
 * writes tiles, so it would be a writer with nothing to write for.
 *
 * Undefined where the parts cannot be assembled - their cycle tables disagree, or a true-colour member's
 * frames live in PVRZ pages the reader never had. The caller refuses rather than writing part of a picture.
 */
function composedSource(
    variant: NeutralVariant,
    resrefs: readonly string[],
    report: LossReport,
): IndexedAnimation | undefined {
    const parts: IndexedAnimation[] = [];
    for (const resref of resrefs) {
        const animation = variant.files.get(resref);
        if (animation === undefined || isRgbaAnimation(animation)) return undefined;
        parts.push(animation);
    }
    const [first] = parts;
    if (parts.length === 1) return first;
    const composed = composeParts(parts);
    if (composed !== undefined) {
        report.add("parts-composed", `${resrefs.join(" + ")} are assembled into one file`);
    }
    return composed;
}

/**
 * The code this action takes in the target, and what that did to the detail its own name carried.
 *
 * `taken` is what the set has already used: a scheme that names three attacks gives each source attack one
 * of them, rather than three files landing on the same name and two of them disappearing.
 */
/**
 * Whether an action can fill a target that files art by compass rotation.
 *
 * Declared facings can, which is the ordinary case. So can an action that is ONE cycle: a creature stored
 * as a single picture has no facings to misstate, and every rotation of it is that picture - which is what
 * the source engine draws from any angle. The summoned magic-eaters are forty frames and one slot.
 *
 * Several ordered cycles are neither: they are a list of something the source did not call directions, and
 * seating them by position would invent the mapping this refuses to guess.
 */
function seatsRotations(action: NeutralAction): boolean {
    if (action.cycles.kind === "directional") return true;
    return action.cycles.sequenceIndices.length === 1;
}

/**
 * Whether two actions are the same animation: the same frames, played the same way.
 *
 * Same drawing files and same band is not enough on its own - a get-up shares the dying band and runs it
 * backwards, which is a different animation and takes a file of its own.
 */
function sameAnimation(one: NeutralAction, other: NeutralAction): boolean {
    return (
        one.band === other.band &&
        one.reversed === other.reversed &&
        one.resrefs.length === other.resrefs.length &&
        one.resrefs.every((resref, at) => resref === other.resrefs[at])
    );
}

/**
 * The already-written action this one is drawn from the same frames as.
 *
 * A source names more sequences than it has clips: an IE creature holds one pose to stand, to square up
 * and while conjuring, and many families draw dying and sleeping from one band. Each is its own action -
 * the source engine plays it for each - but there is one animation between them, so writing them
 * separately puts identical art in several of the target's files under names it picks off a list. What
 * that costs is not disk: the second name is the target's OTHER member of a pair, so a sleep lands on the
 * fall the engine plays for half its deaths. Sharing the file states what the source actually had.
 *
 * Keyed on the animation rather than on the codes, because the two engines disagree about which
 * distinctions exist at all - the target may have no name for the second action, and that is not a loss
 * when its frames are already written.
 */
function sharesFileWith(action: NeutralAction, written: Iterable<NeutralAction>): NeutralAction | undefined {
    for (const already of written) {
        if (sameAnimation(already, action)) return already;
    }
    return undefined;
}

/**
 * Every target code an action with art of its own could take.
 *
 * Two of a source's names can want ONE of the target's while only one of them has a clip behind it: a
 * creature holds its standing pose while conjuring and casts from a file of its own, so both are spells
 * where the target names a single spell-shaped animation. Taken in file order the standing pose claims it
 * and the cast is dropped - the worst of the three outcomes, since the target then gets a critter that
 * stands still to use things AND loses the animation it should have used. So a duplicate yields any code
 * in this set; its own frames reach the output either way, through the file it shares.
 *
 * Deliberately over-inclusive: an original that ends up taking an earlier candidate still reserves its
 * later ones here. That costs a duplicate a name it could have had, which writes one file fewer and loses
 * nothing, where guessing the assignment ahead of itself could lose a clip.
 */
function codesWantedByOriginals(actions: readonly NeutralAction[], scheme: ActionScheme): ReadonlySet<string> {
    const originals: NeutralAction[] = [];
    const wanted = new Set<string>();
    for (const action of actions) {
        if (originals.some((other) => sameAnimation(other, action))) continue;
        originals.push(action);
        for (const candidate of encodeActionCodes(scheme, action.action)) wanted.add(candidate.code);
    }
    return wanted;
}

function codeFor(
    action: NeutralAction,
    scheme: ActionScheme,
    taken: ReadonlyMap<string, NeutralAction>,
): { code: string; detail: string } | undefined {
    for (const candidate of encodeActionCodes(scheme, action.action)) {
        if (!taken.has(candidate.code)) return { code: candidate.code, detail: candidate.detail };
    }
    return undefined;
}

/**
 * The band skeleton the target's naming family gives one file.
 *
 * Only the character family has one: its files all carry the same eleven bands (eight for a cast file) and
 * draw the one their own code names. Everywhere else a file is the band it holds.
 */
function fileLayout(scheme: ActionScheme, code: string): BandLayout {
    return scheme === "character" ? characterFileLayout(code) : { bands: 1, at: 0 };
}

/**
 * One member of the set, ready to be written under whichever of the target's names it is given.
 *
 * The name is deliberately not part of it. The same member is written twice where the target names two
 * files for something the source drew once, and a scheme whose files carry a band skeleton seats the art at
 * the band its own code names - so the layout follows the CODE, and the second file is built rather than
 * copied from the first's bytes.
 */
interface MemberJob {
    /** The picture this member draws, its parts already assembled. */
    source: IndexedAnimation;
    /** The bands of it this file holds: one, unless the target's own file packs several. */
    actions: readonly NeutralAction[];
    /** The armour level the name carries, where the scheme names one. */
    armour: number | undefined;
    /** What the reader calls this member, and the file it was read from - for the refusals. */
    label: string;
    resref: string;
}

/** Report a fact about the SET once, however many levels or members restate it. */
type StateOnce = (kind: LossKind, key: string, detail: string) => void;

/**
 * The files one member becomes under one name, or why it cannot be written.
 *
 * Both callers that write a member come through here - the action that claimed the name, and the pass that
 * fills the target's other names for the same thing - so a filled name is laid out, split and serialized
 * exactly as the one that was claimed.
 */
function memberFiles(
    job: MemberJob,
    code: string,
    target: ConversionTarget,
    options: ConversionOptions,
    slots: number,
    stateOnce: StateOnce,
): { files: MemberWrite[] } | { refused: string } {
    const laid = buildTargetFile(job.source, job.actions, target);
    /* v8 ignore next -- the target's file layout was checked before the loop */
    if (laid === undefined) return { refused: `${target.label} has no layout here.` };
    const built = seatInBandLayout(laid, fileLayout(options.scheme, code), slots);
    if (built === undefined) {
        return {
            refused: `${job.label} (${job.resref}) is not the one direction band the target's ${code} file seats.`,
        };
    }
    const name = nameMember(options.scheme, options.prefix, job.armour, code);
    if (target.files === "frm-rotations") {
        const frm = serializeAsFrm(built, name, options.unevenRotations);
        for (const item of frm.report.items) stateOnce(item.kind, item.detail, item.detail);
        if (frm.quantized) {
            stateOnce(
                "colours-quantized",
                "palette",
                "colours the game's own palette does not hold were moved to their nearest match",
            );
        }
        return { files: [{ resref: name, extension: "FRM", bytes: frm.bytes }] };
    }
    // One file, for a target that stores no companion - and for a member with no facings to put in one. A
    // paperdoll is one cycle and never a direction, so a pairing target has nothing to split it on; refusing
    // there refused the whole set over a still image.
    const directional = job.actions.some((action) => action.cycles.kind === "directional");
    if (!target.pairEast || !directional) {
        return { files: [{ resref: name, extension: "BAM", bytes: serializeMember(built, name, options.container) }] };
    }
    // Split on the blocks this just laid out, not on a re-reading of them: a file with real art in every slot
    // is not the base-file shape a reader detects, so a detecting split would refuse the very file it was
    // handed to cut. On the target's OWN block division, not the eight-point default: the wide family bands
    // at sixteen and keeps ten in the base, which the default would cut at five.
    const split = splitIeBamBlocks(
        built,
        target.stride === undefined || target.baseSlots === undefined
            ? undefined
            : { stride: target.stride, baseSlots: target.baseSlots },
    );
    if (split === undefined) {
        return { refused: `${job.resref} does not fit the eight-slot blocks the target's paired files take.` };
    }
    return {
        files: [
            { resref: name, extension: "BAM", bytes: serializeMember(split.base, name, options.container) },
            { resref: `${name}E`, extension: "BAM", bytes: serializeMember(split.east, `${name}E`, options.container) },
        ],
    };
}

export function convertSetTs(set: NeutralSet, target: ConversionTarget, options: ConversionOptions): ConversionResult {
    const plan = planConversion(set, target);
    if (plan.outcome === "refused") return plan;
    // Asked once, for the set: every file below is laid out in the same blocks, so a target whose file
    // layout this does not model refuses the conversion rather than a file at a time.
    const slots = targetSlots(target);
    if (slots.length === 0) {
        return { outcome: "refused", reason: `This does not know how ${target.label} lays its files out.` };
    }
    if (set.variants.length > 1 && !namesArmour(options.scheme)) {
        return {
            outcome: "refused",
            reason:
                `This set has ${set.variants.length} armour levels and the target's names carry none, ` +
                `so every level would write the same files over the one before it.`,
        };
    }

    const report = plan.report;
    const writes: MemberWrite[] = [];
    /** Actions the target has no name for - kept apart from the report so a refusal can name them once. */
    const unmapped: NeutralAction[] = [];
    /** Members left out for a reason of their own, for the same refusal to name the right cause. */
    const undirectional: NeutralAction[] = [];
    const unassemblable: string[] = [];
    /**
     * Facts already stated, so a set with armour levels states each once.
     *
     * Every level draws the same actions, so reporting per level repeats the whole list as many times as
     * the set has levels - a four-level character set produced a hundred and forty lines carrying about
     * thirty facts, which is a report nobody reads to the end. The fact is about the SET either way: the
     * levels differ in their art, never in which actions the target can name or what its palette holds.
     */
    const stated = new Set<string>();
    const stateOnce = (kind: LossKind, key: string, detail: string) => {
        if (stated.has(`${kind}|${key}`)) return;
        stated.add(`${kind}|${key}`);
        report.add(kind, detail);
    };
    for (const variant of set.variants) {
        // Per armour level, because the level is part of the name wherever a scheme has levels at all: a
        // set-wide tally would find level 2's walk code taken by level 1 and report it as unmappable.
        // Keyed to the action that claimed each code, so a later one drawing the same animation can share
        // its file rather than take the target's other name for the same thing (`sharesFileWith`).
        const taken = new Map<string, NeutralAction>();
        const wanted = codesWantedByOriginals(variant.actions, options.scheme);
        /** What was written, so the pass below can write it again under the target's other names for the
         *  same thing. Per level, because a name carries the level. */
        const placed: { job: MemberJob; action: NeutralAction; code: string }[] = [];
        for (const [resref, packed] of filesOf(variant)) {
            // Assembled once for the whole group: every band of a file draws the same parts, so composing
            // per band would report the same assembly once per band of it.
            const [first] = packed;
            /* v8 ignore next -- a group exists because an action put it there */
            if (first === undefined) continue;
            const source = composedSource(variant, first.resrefs, report);
            // One member, not the set. A shipped file whose parts disagree about their cycles costs the
            // member it draws and nothing else: refusing here threw away every other member of sets that
            // ship one such file, which on a shipped install is a whole creature lost to one bad pair.
            if (source === undefined) {
                unassemblable.push(resref);
                stateOnce(
                    "parts-unassemblable",
                    resref,
                    `${resref} is drawn from files this cannot assemble into one picture, so it is left out`,
                );
                continue;
            }
            // What ONE target file holds. A scheme that names a file per action takes a source file's
            // bands apart - a packed monster `G1` is the walk, the stances and the death, and the target
            // has a name for each; a scheme that packs takes the file as it stands.
            //
            // Unless the group already IS one of the target's files: a cast file holds four conjure and
            // release pairs under one name, so filing its bands separately would report seven eighths of it
            // lost to a file that had room for all of it.
            const whole = codeFor(first, options.scheme, taken);
            const fills = whole !== undefined && fileLayout(options.scheme, whole.code).bands === packed.length;
            const units = namesOneFilePerAction(options.scheme) && !fills ? packed.map((action) => [action]) : [packed];
            for (const actions of units) {
                const [member] = actions;
                /* v8 ignore next -- a unit exists because an action put it there */
                if (member === undefined) continue;
                const shared = sharesFileWith(member, taken.values());
                const named = codeFor(member, options.scheme, taken);
                // A duplicate shares when the target has no name left for it, and yields when the name it
                // would take is one an action with art of its own could use. It writes its own file only
                // where the name costs nobody anything: a target naming a file per action wants both names
                // written from one clip, because its engine finds a file by name and the second lookup
                // would otherwise come back empty.
                if (shared !== undefined && (named === undefined || wanted.has(named.code))) {
                    stateOnce(
                        "action-shares-target-file",
                        member.label,
                        `${member.label} is drawn from the same frames as ${shared.label}, so it shares that file`,
                    );
                    continue;
                }
                if (named === undefined) {
                    unmapped.push(member);
                    stateOnce("action-unmapped", member.label, `${member.label} has no counterpart in the target`);
                    continue;
                }
                // A target that files art by compass direction needs facings to seat it by, and a band whose
                // facings were INFERRED rather than declared has none to give: writing it would state a
                // direction the source never carried. Skipped without claiming the name, so a set that mixes
                // declared bands with inferred ones still writes the declared ones under their own codes.
                if (target.files === "frm-rotations" && !actions.some((one) => seatsRotations(one))) {
                    undirectional.push(member);
                    stateOnce(
                        "directions-undeclared",
                        member.label,
                        `${member.label} has no declared facings, so nothing can seat the target's rotations`,
                    );
                    continue;
                }
                taken.set(named.code, member);
                if (named.detail !== "kept") {
                    stateOnce(
                        "action-code-detail",
                        named.code,
                        `${member.label} becomes ${named.code}, which ${named.detail === "assumed" ? "names a weapon or grip the source did not" : "carries no grip or weapon of its own"}`,
                    );
                }
                const job: MemberJob = {
                    source,
                    actions,
                    armour: variant.armour,
                    label: member.label,
                    resref,
                };
                const written = memberFiles(job, named.code, target, options, slots.length, stateOnce);
                if ("refused" in written) return { outcome: "refused", reason: written.refused };
                writes.push(...written.files);
                placed.push({ job, action: member, code: named.code });
            }
        }

        // The target's OTHER names for what this level already wrote.
        //
        // A vocabulary names two files where the source drew one clip: two hit reactions, front and behind;
        // two falls, backwards and forwards; two ways of standing up. An engine that loads art by name finds
        // nothing under the second, so the clip that filled the first is written there too - it is what the
        // source drew for that event, and the alternative is a name the engine asks for and does not get.
        //
        // After every action has been placed, never as each one is written: a set that really does draw both
        // wants its own two clips in them, and filling as we went would take the second name before the
        // action that drew it was reached.
        //
        // Only codes the action itself could have taken. `encodeActionCodes` already refuses one whose name
        // states a grip or a weapon the source contradicts, so reading that same list is what keeps a fill
        // from filing a one-handed slash under the two-handed name.
        for (const { job, action, code } of placed) {
            for (const candidate of encodeActionCodes(options.scheme, action.action)) {
                if (candidate.code === code || taken.has(candidate.code)) continue;
                taken.set(candidate.code, action);
                const filled = memberFiles(job, candidate.code, target, options, slots.length, stateOnce);
                /* v8 ignore next -- the name that was claimed built, and a sibling name seats the same way */
                if ("refused" in filled) return { outcome: "refused", reason: filled.refused };
                writes.push(...filled.files);
                stateOnce(
                    "action-name-filled",
                    candidate.code,
                    `${candidate.code} is another of the target's names for ${action.label}, ` +
                        "and is written from the same frames",
                );
            }
        }
    }

    // Nothing named is nothing converted. Reported as a lossy conversion the caller gets a list of what
    // was lost and an empty output, with nothing to say which of the two it is looking at - and a source
    // whose actions carry no meaning (a cycle-numbered set) lands here for every meaning-carrying target.
    //
    // The actions are named ONCE, and only the naming failures: built from the report's own lines it
    // repeated a clause per action and carried in whatever else the plan had recorded, so a set of a dozen
    // bands produced a paragraph with one fact in it. Which sentence depends on WHY there is no name -
    // "nobody has said what this is" is a different problem for the reader than "the target has no such
    // file", and only the first is unfixable from here.
    if (writes.length === 0) {
        // The causes that left members out are checked before the naming one: a set whose facings are all
        // inferred has actions the target CAN name, and reporting those as unnameable sends the reader
        // looking for a naming gap that is not there.
        if (undirectional.length > 0) {
            const names = undirectional.map((action) => action.label).join(", ");
            return {
                outcome: "refused",
                reason:
                    "This set's facings are inferred rather than declared, so none of its members can fill " +
                    `the target's rotations: ${names}.`,
            };
        }
        if (unassemblable.length > 0) {
            return {
                outcome: "refused",
                reason: `Every member of this set is drawn from files this cannot assemble: ${unassemblable.join(", ")}.`,
            };
        }
        if (unmapped.length === 0) return { outcome: "refused", reason: "This set has no member to convert." };
        const names = unmapped.map((action) => action.label).join(", ");
        const unstated = unmapped.every((action) => action.action.id === "unpinned");
        return {
            outcome: "refused",
            reason: unstated
                ? `Nothing states what this set's actions depict, so the target can name none of them: ${names}.`
                : `The target has no counterpart for any of this set's actions: ${names}.`,
        };
    }

    // Recomputed rather than taken from the plan: the naming step above adds losses of its own, and a
    // conversion that lost an action is not the lossless one the plan described before it ran.
    const outcome = report.lossless ? "lossless" : "lossy";
    const notes = options.notes === false ? undefined : conversionNotes(set, target, { outcome, report }, options);
    return { outcome, report, writes, notes };
}
