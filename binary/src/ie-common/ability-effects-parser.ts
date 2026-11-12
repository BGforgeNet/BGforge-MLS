/**
 * Shared display-tree projection for ITM and SPL, plus the TypeScript SPL parser factory.
 *
 * ITM v1 and SPL v1 decode identically: a fixed header, a variable-length
 * abilities array (extended headers, `abilitySize` each) at
 * `header.extendedHeadersOffset`, then a flat effects array (feature blocks,
 * `EFFECT_SIZE` each) filling the rest of the file from
 * `header.featureBlocksOffset`. Only the header/ability layouts and the format
 * identity differ; the effects layout is shared via `ie-common/specs/effect`.
 * SPL binds its schemas/specs/sizes to the parser factory. ITM uses only the tree projection;
 * the Rust core discovers its sections.
 */

import { group, iePreambleError, readerAt } from "./parse-helpers";
import { walkStruct } from "../spec/walk-display";
import { effectPresentation, effectSpecAnnotated } from "./specs/effect.overrides";
import { ABILITIES_SECTION, EFFECTS_SECTION } from "./structure-ops";
import { EFFECT_SIZE } from "./types";
import { toTypedBinarySchema, type SpecCodec } from "../spec/derive-typed-binary";
import type { SpecData, StructSpec } from "../spec/types";
import { fieldLabel, type StructPresentation } from "../spec/presentation";
import type { BinaryParser, ParseOptions, ParseResult } from "../types";
import type { IeFormatId } from "./canonical-reader";

type EffectData = SpecData<typeof effectSpecAnnotated>;

/** The header fields every ability+effects format addresses its arrays through. */
interface IeAbilityEffectsHeader {
    readonly extendedHeadersOffset: number;
    readonly extendedHeadersCount: number;
    readonly featureBlocksOffset: number;
}

/** Wire codec + display spec + presentation for one walkable struct. */
export interface IeStructCodec<Data> {
    readonly schema: SpecCodec<Data>;
    readonly spec: StructSpec<Data>;
    readonly presentation: StructPresentation<Data>;
}

/** The part of the parser config the display tree is built from: the format's identity and its record codecs. */
export interface IeAbilityEffectsTreeConfig<HeaderData, AbilityData> {
    readonly formatId: IeFormatId;
    readonly formatName: string;
    /** Short label for error messages and display-group names ("ITM" / "SPL"). */
    readonly label: string;
    readonly abilitySize: number;
    readonly header: IeStructCodec<HeaderData>;
    readonly ability: IeStructCodec<AbilityData>;
    /** Layout variant id stamped on the parse result so the declarative layout selects this format's layout. */
    readonly variantId?: string;
}

export interface IeAbilityEffectsParserConfig<
    HeaderData extends IeAbilityEffectsHeader,
    AbilityData,
> extends IeAbilityEffectsTreeConfig<HeaderData, AbilityData> {
    /** File extension this parser handles (without dot). */
    readonly extension: string;
    readonly headerSize: number;
    readonly signature: readonly number[];
    readonly versionV1: readonly number[];
    readonly serialize: (result: ParseResult) => Uint8Array;
}

/** Where one section's records lie in the file: the first record's offset and how many there are. */
export interface IeRecordRun {
    readonly offset: number;
    readonly count: number;
}

/** A section of an ability+effects file, by its topology name. */
export type IeAbilityEffectsSection = "header" | "abilities" | "effects";

/**
 * The display tree of an ability+effects file, built over records located by the caller: this module's parser,
 * or a reader that locates them itself. Also maps each display label back to the spec key it was built from, so
 * a caller addressing fields by key can find the node of one, and the other way round.
 */
export interface IeAbilityEffectsTree {
    /** The display group of each section. */
    readonly groups: Readonly<Record<IeAbilityEffectsSection, string>>;
    /**
     * The tree and the typed document over the records at `abilities` and `effects`; the header is always at 0.
     * An undefined run is a section the caller could not read: an empty group, and an empty list in the document.
     */
    build(data: Uint8Array, abilities: IeRecordRun | undefined, effects: IeRecordRun | undefined): ParseResult;
    /** The spec key behind the field a record of `section` displays as `label`; undefined when none does. */
    fieldKey(section: IeAbilityEffectsSection, label: string): string | undefined;
    /** The display label of `section`'s field `key`; undefined for a key its spec does not declare. */
    fieldLabel(section: IeAbilityEffectsSection, key: string): string | undefined;
}

// Shared effects wire codec. `toTypedBinarySchema` caches by spec reference, so
// this is the same instance each format's `schemas.ts` derives from
// `effectSpecAnnotated`; building it here keeps the factory self-contained.
const effectSchema = toTypedBinarySchema(effectSpecAnnotated);
// The shared feature-block/EFF-v1 presentation (`effectPresentation`) is imported so ITM, SPL, and CRE-v0
// effects render identically; `humanize(fieldName)` supplies labels for fields it does not override. The
// per-format header/ability presentations are passed in by each caller.

/** Label <-> key of every field a struct's spec declares, through the one labelling rule the walk uses. */
function labelTable<T>(
    spec: StructSpec<T>,
    presentation: StructPresentation<T>,
): { readonly byLabel: ReadonlyMap<string, string>; readonly byKey: ReadonlyMap<string, string> } {
    const byLabel = new Map<string, string>();
    const byKey = new Map<string, string>();
    for (const key of Object.keys(spec) as (keyof T & string)[]) {
        const label = fieldLabel(presentation, key);
        byLabel.set(label, key);
        byKey.set(key, label);
    }
    return { byLabel, byKey };
}

export function createIeAbilityEffectsTree<HeaderData, AbilityData>(
    config: IeAbilityEffectsTreeConfig<HeaderData, AbilityData>,
): IeAbilityEffectsTree {
    const { formatId, formatName, label, abilitySize, header: headerCodec, ability: abilityCodec, variantId } = config;
    const groups = { header: `${label} Header`, abilities: ABILITIES_SECTION, effects: EFFECTS_SECTION } as const;
    const labels: Readonly<Record<IeAbilityEffectsSection, ReturnType<typeof labelTable>>> = {
        header: labelTable(headerCodec.spec, headerCodec.presentation),
        abilities: labelTable(abilityCodec.spec, abilityCodec.presentation),
        effects: labelTable(effectSpecAnnotated, effectPresentation),
    };

    const build = (data: Uint8Array, abilityRun: IeRecordRun | undefined, effectRun: IeRecordRun | undefined) => {
        const header = headerCodec.schema.read(readerAt(data, 0));
        // An unread section is an empty run; its offset is then never read.
        const { offset: abilitiesOffset, count: abilityCount } = abilityRun ?? { offset: 0, count: 0 };
        const { offset: effectsOffset, count: effectCount } = effectRun ?? { offset: 0, count: 0 };
        const abilities: AbilityData[] = [];
        for (let i = 0; i < abilityCount; i++) {
            abilities.push(abilityCodec.schema.read(readerAt(data, abilitiesOffset + i * abilitySize)));
        }
        const effects: EffectData[] = [];
        for (let i = 0; i < effectCount; i++) {
            effects.push(effectSchema.read(readerAt(data, effectsOffset + i * EFFECT_SIZE)));
        }

        const headerGroup = walkStruct(headerCodec.spec, headerCodec.presentation, 0, header, groups.header);
        const abilitiesGroup = group(
            groups.abilities,
            abilities.map((ability, i) =>
                walkStruct(
                    abilityCodec.spec,
                    abilityCodec.presentation,
                    abilitiesOffset + i * abilitySize,
                    ability,
                    `Ability ${i + 1}`,
                ),
            ),
        );
        const effectsGroup = group(
            groups.effects,
            effects.map((effect, i) =>
                walkStruct(
                    effectSpecAnnotated,
                    effectPresentation,
                    effectsOffset + i * EFFECT_SIZE,
                    effect,
                    `Effect ${i + 1}`,
                ),
            ),
        );

        const result: ParseResult = {
            format: formatId,
            formatName,
            ...(variantId !== undefined && { variantId }),
            root: group(`${label} File`, [headerGroup, abilitiesGroup, effectsGroup]),
            // cast: the constructed { header, abilities, effects } is structurally each
            // format's canonical document, but in this generic factory HeaderData/AbilityData
            // are opaque so TS can't match it to the closed BinaryCanonicalDocument union.
            // Each caller binds the concrete schemas, and the same per-format zod schema
            // validates this exact shape on read-back.
            document: { header, abilities, effects } as unknown as ParseResult["document"],
        };
        return result;
    };

    return {
        groups,
        build,
        fieldKey: (section, fieldLabelText) => labels[section].byLabel.get(fieldLabelText),
        fieldLabel: (section, key) => labels[section].byKey.get(key),
    };
}

export function createIeAbilityEffectsParser<HeaderData extends IeAbilityEffectsHeader, AbilityData>(
    config: IeAbilityEffectsParserConfig<HeaderData, AbilityData>,
): BinaryParser {
    const {
        formatId,
        formatName,
        label,
        extension,
        headerSize,
        abilitySize,
        signature,
        versionV1,
        header: headerCodec,
        serialize,
    } = config;
    const tree = createIeAbilityEffectsTree(config);

    const fail = (message: string): ParseResult => ({
        format: formatId,
        formatName,
        root: group(`${label} File`, []),
        errors: [message],
    });

    const parse = (data: Uint8Array, _options?: ParseOptions): ParseResult => {
        if (data.byteLength < headerSize) {
            return fail(`File too small: ${data.byteLength} bytes, need at least ${headerSize} for header`);
        }

        const preambleError = iePreambleError(data, label, signature, versionV1);
        if (preambleError !== undefined) return fail(preambleError);

        const header: HeaderData = headerCodec.schema.read(readerAt(data, 0));

        // Abilities live at header.extendedHeadersOffset, count given by header.
        // The product `abilityCount * abilitySize` cannot overflow JS safe
        // integers: the codec types abilityCount as uint32 (<= 4 294 967 295) and
        // abilitySize is a small fixed constant, so the maximum product is well
        // below 2^48 - inside double-precision exactness - and the bounds check
        // below stays meaningful even for adversarial inputs.
        const abilitiesOffset = header.extendedHeadersOffset;
        const abilityCount = header.extendedHeadersCount;
        const abilitiesEnd = abilitiesOffset + abilityCount * abilitySize;
        if (abilitiesEnd > data.byteLength) {
            return fail(
                `Abilities extend past EOF: offset 0x${abilitiesOffset.toString(16)} + ${abilityCount}*0x${abilitySize.toString(16)} = 0x${abilitiesEnd.toString(16)} > size 0x${data.byteLength.toString(16)}`,
            );
        }
        // Effects: total count is determined by file size minus the offset, since
        // the header only carries the *equipping* effect range. Per-ability ranges
        // index into the same flat array.
        const effectsOffset = header.featureBlocksOffset;
        const effectsBytes = data.byteLength - effectsOffset;
        if (effectsBytes < 0 || effectsBytes % EFFECT_SIZE !== 0) {
            return fail(
                `Effects region misaligned: ${effectsBytes} bytes past offset 0x${effectsOffset.toString(16)} is not a multiple of 0x${EFFECT_SIZE.toString(16)}`,
            );
        }
        const effectCount = effectsBytes / EFFECT_SIZE;

        return tree.build(
            data,
            { offset: abilitiesOffset, count: abilityCount },
            { offset: effectsOffset, count: effectCount },
        );
    };

    return {
        id: formatId,
        name: formatName,
        extensions: [extension],
        // Intrinsic to this factory rather than per-format config: it builds only Infinity Engine formats.
        family: "infinity-engine",
        parse,
        serialize,
    };
}
