import { codecByteLength, codecNumericTypeName } from "./codec-meta";
import { compileFlagTable, flagArrayToInt, intToFlagArray, type FlagArray } from "./coded-projection";
import { fieldLabel, type FieldPresentation, type StructPresentation } from "./presentation";
import { stringifyKeys } from "../presentation-schema-types";
import {
    isArraySpec,
    isCharsSpec,
    type FieldSpec,
    type ScalarFieldSpec,
    type SpecData,
    type StructSpec,
} from "./types";
import type { ParsedField, ParsedGroup, ParsedFieldType } from "../types";

/**
 * Inverse of `walkStruct`: walk a `ParsedGroup` produced by the display
 * layer and rebuild the typed data object from it. Used by canonical
 * readers that previously routed each field through a hand-coded
 * `readFieldNumber(group, "Display Label")` lookup - instead the spec +
 * presentation declares the label/key mapping once, and this helper
 * uses it to extract the data.
 *
 * For scalar fields, prefers `rawValue` when present (enum/flags display
 * the resolved name in `value`; the number is in `rawValue`). For
 * pure-numeric fields, `value` holds the number directly. Array fields
 * are not handled here - callers walk the surrounding group structure
 * for those cases.
 *
 * Throws if a spec field's display label is missing from the group.
 */
export function walkGroup<S extends Record<string, FieldSpec>>(
    group: ParsedGroup,
    spec: S,
    presentation: StructPresentation<SpecData<S>>,
): SpecData<S> {
    const byName = new Map<string, ParsedField>();
    for (const entry of group.fields) {
        if ("fields" in entry) continue; // sub-groups skipped; scalars only
        byName.set(entry.name, entry);
    }
    const out: Record<string, unknown> = {};
    for (const key of Object.keys(spec)) {
        const fs = spec[key]!;
        if (isArraySpec(fs)) {
            throw new Error(
                `walkGroup: array field "${key}" is not supported; iterate the array group at the call site.`,
            );
        }
        if (isCharsSpec(fs)) {
            // Chars project as `string` in SpecData; walkGroup's numeric-only
            // contract doesn't cover them. Callers that need chars round-trip
            // through a typed-binary read instead.
            throw new Error(`walkGroup: chars field "${key}" is not supported; read the bytes through the codec.`);
        }
        const label = fieldLabel(presentation, key as keyof SpecData<S> & string);
        const found = byName.get(label);
        if (!found) {
            throw new Error(
                `walkGroup: field "${key}" expected display label "${label}" but no such field in "${group.name}".`,
            );
        }
        const numeric =
            typeof found.rawValue === "number"
                ? found.rawValue
                : typeof found.value === "number"
                  ? found.value
                  : undefined;
        if (typeof numeric !== "number") {
            throw new TypeError(
                `walkGroup: field "${key}" (label "${label}") in "${group.name}" had no numeric rawValue/value.`,
            );
        }
        // Flag fields project to a flat sorted `string[]` (named slugs +
        // `bit<N>` sentinels); enum fields project to `string | number`
        // (skipping when `enumOpaque` is set). Display tree carries the
        // int via `rawValue`, so the round-trip is int -> projected -> int
        // through `intToFlagArray` / `flagArrayToInt`.
        out[key] = fs.flags ? intToFlagArray(fs.flags, numeric, codecByteLength(fs.codec) * 8) : numeric;
    }
    return out as SpecData<S>;
}

/**
 * Inverse of `walkStruct`: rebuild a typed data object from a flat `ParsedGroup`
 * produced by the display layer. Extends `walkGroup`'s scalar-only contract to
 * also cover `charsSpec` fields - the display field's `value` is read back as a
 * string directly (mirroring how `walkStruct` emitted it: trailing spaces trimmed,
 * interior bytes preserved).
 *
 * Array fields are not handled; callers are responsible for iterating the
 * surrounding group structure for those cases, matching the contract of
 * `walkGroup`.
 *
 * Throws if any spec field's display label is absent from the group.
 */
export function structFromDisplay<S extends Record<string, FieldSpec>>(
    group: ParsedGroup,
    spec: S,
    presentation: StructPresentation<SpecData<S>>,
): SpecData<S> {
    const byName = new Map<string, ParsedField>();
    for (const entry of group.fields) {
        if ("fields" in entry) continue; // sub-groups skipped
        byName.set(entry.name, entry);
    }
    const out: Record<string, unknown> = {};
    for (const key of Object.keys(spec)) {
        const fs = spec[key]!;
        if (isArraySpec(fs)) {
            throw new Error(
                `structFromDisplay: array field "${key}" is not supported; iterate the array group at the call site.`,
            );
        }
        const label = fieldLabel(presentation, key as keyof SpecData<S> & string);
        const found = byName.get(label);
        if (!found) {
            throw new Error(
                `structFromDisplay: field "${key}" expected display label "${label}" but no such field in "${group.name}".`,
            );
        }
        if (isCharsSpec(fs)) {
            // walkStruct emits the string directly as `value` (trailing spaces
            // stripped). Read it back as-is; no re-padding needed because the
            // canonical doc shape for a charsSpec field is the stripped string.
            out[key] = typeof found.value === "string" ? found.value : String(found.value);
            continue;
        }
        // Scalar field: prefer rawValue (enum/flags fields encode the resolved
        // name in value and the original number in rawValue).
        const numeric =
            typeof found.rawValue === "number"
                ? found.rawValue
                : typeof found.value === "number"
                  ? found.value
                  : undefined;
        if (typeof numeric !== "number") {
            throw new TypeError(
                `structFromDisplay: field "${key}" (label "${label}") in "${group.name}" had no numeric rawValue/value.`,
            );
        }
        out[key] = fs.flags ? intToFlagArray(fs.flags, numeric, codecByteLength(fs.codec) * 8) : numeric;
    }
    return out as SpecData<S>;
}

interface SubGroupSpec {
    readonly name: string;
    readonly fields: readonly string[];
    readonly expanded?: boolean;
}

interface WalkOptions {
    readonly subGroups?: readonly SubGroupSpec[];
    readonly expanded?: boolean;
    /**
     * Prepended (with a separating space) to every emitted field's display
     * label. Use for per-iteration prefixes that the surrounding wrapper
     * group cannot supply - e.g. `"Entry 5"` for a script slot whose
     * sibling slots share the same field labels and need disambiguation
     * inside the wrapper group.
     */
    readonly labelPrefix?: string;
}

/**
 * Walk a `StructSpec` + `StructPresentation` and emit a `ParsedGroup` for the
 * binary-editor display tree. The replacement for hand-written `parseArmor` /
 * `parseWeapon` / etc. functions in `pro/index.ts`.
 *
 * Field ordering matches spec declaration order. Offsets are computed
 * cumulatively from `baseOffset` using each field's codec byte length.
 *
 * `subGroups` re-arranges the output: each sub-group's listed fields are
 * pulled out of the flat sequence and emitted as a single nested
 * `ParsedGroup` at the position of the sub-group's first listed field.
 * Non-grouped fields stay in declaration order around it.
 *
 * Field type, label, and value formatting derive from the spec + presentation:
 *   - `type`: `codecNumericTypeName(field.codec)` for scalars, `"enum"` /
 *     `"flags"` when the spec carries those tables, `"padding"` for arrays.
 *   - `name`: `presentation.label` ?? `humanize(fieldName)`.
 *   - `value`: raw number, with `unit: "%"` appended or `format: "hex32"`
 *     applied; enum/flags resolve through their lookup tables.
 */
/**
 * One field's spec-invariant share of a walk - everything derivable without a record in hand.
 *
 * One spec describes every record of its kind in a file (a MAP's objects run to thousands), so deriving
 * the key order, labels, packed-slot layout and fixed sizes per record repeated identical work once per
 * instance. The plan is built once per spec+presentation pair and read by every walk.
 */
interface WalkStep {
    readonly key: string;
    readonly fs: FieldSpec;
    readonly pres: FieldPresentation | undefined;
    readonly baseLabel: string;
    /** Display size where the spec fixes it; `undefined` for a `lengthFrom` array, whose size follows data. */
    readonly fixedSize: number | undefined;
    /** Cursor advance after this field; `undefined` means "the field's own size". Zero for a packed part
     * that is not the last of its slot, so the whole slot advances once. */
    readonly advance: number | undefined;
}

const planCache = new WeakMap<object, WeakMap<object, readonly WalkStep[]>>();

function buildWalkPlan<TSpec>(spec: StructSpec<TSpec>, presentation: StructPresentation<TSpec>): readonly WalkStep[] {
    const keys = Object.keys(spec) as (keyof TSpec & string)[];
    const steps: WalkStep[] = [];
    let i = 0;
    while (i < keys.length) {
        const key = keys[i]!;
        const fs = spec[key];
        const stepFor = (k: keyof TSpec & string, f: FieldSpec, fixedSize: number | undefined, advance?: number) => ({
            key: k,
            fs: f,
            pres: presentation[k],
            baseLabel: fieldLabel(presentation, k),
            fixedSize,
            advance,
        });

        // Packed-field parts share one wire slot: all consecutive parts with
        // the same `packedAs` value report the slot's offset+size and the
        // cursor advances by the slot size once for the whole group. Spec
        // authors are responsible for grouping packed parts contiguously
        // (the typed-binary derivation enforces this at module load).
        // Chars and array fields never participate in packing.
        if (!isArraySpec(fs) && !isCharsSpec(fs) && fs.packedAs !== undefined) {
            const slot = fs.packedAs;
            const slotSize = codecByteLength(fs.codec);
            let j = i;
            while (j < keys.length) {
                const k = keys[j]!;
                const f = spec[k];
                if (isArraySpec(f) || isCharsSpec(f) || f.packedAs !== slot) break;
                steps.push(stepFor(k, f, slotSize, 0));
                j++;
            }
            // The slot advances once, on its last part.
            const last = steps[steps.length - 1]!;
            steps[steps.length - 1] = { ...last, advance: slotSize };
            i = j;
            continue;
        }

        steps.push(stepFor(key, fs, fixedFieldSize(fs)));
        i++;
    }
    return steps;
}

function walkPlan<TSpec>(spec: StructSpec<TSpec>, presentation: StructPresentation<TSpec>): readonly WalkStep[] {
    let byPresentation = planCache.get(spec);
    if (byPresentation === undefined) {
        byPresentation = new WeakMap();
        planCache.set(spec, byPresentation);
    }
    let plan = byPresentation.get(presentation);
    if (plan === undefined) {
        plan = buildWalkPlan(spec, presentation);
        byPresentation.set(presentation, plan);
    }
    return plan;
}

export function walkStruct<TSpec, TData extends TSpec>(
    spec: StructSpec<TSpec>,
    presentation: StructPresentation<TSpec>,
    baseOffset: number,
    data: TData,
    groupName: string,
    options: WalkOptions = {},
): ParsedGroup {
    const keys = Object.keys(spec) as (keyof TSpec & string)[];
    const plan = walkPlan(spec, presentation);

    let cursor = baseOffset;
    const builtFields = new Map<keyof TSpec & string, ParsedField | ParsedGroup>();
    for (const step of plan) {
        const key = step.key as keyof TSpec & string;
        const size = step.fixedSize ?? fieldSize(step.fs, data, key);
        const label = options.labelPrefix ? `${options.labelPrefix} ${step.baseLabel}` : step.baseLabel;
        builtFields.set(key, fieldFor(label, step.fs, step.pres, cursor, size, data[key]));
        cursor += step.advance ?? size;
    }

    const grouped = new Set<string>();
    const groupAt = new Map<string, ParsedGroup>();
    for (const sg of options.subGroups ?? []) {
        const anchor = sg.fields[0];
        if (anchor === undefined) {
            throw new Error(`subGroup "${sg.name}" must list at least one field`);
        }
        const groupFields: (ParsedField | ParsedGroup)[] = sg.fields.map((f) => {
            const pf = builtFields.get(f as keyof TSpec & string);
            if (!pf) {
                throw new Error(`subGroups references unknown field: ${f}`);
            }
            grouped.add(f);
            return pf;
        });
        groupAt.set(anchor, {
            name: sg.name,
            fields: groupFields,
            expanded: sg.expanded ?? false,
        });
    }

    const out: (ParsedField | ParsedGroup)[] = [];
    for (const key of keys) {
        const groupHere = groupAt.get(key);
        if (groupHere) {
            out.push(groupHere);
            continue;
        }
        if (!grouped.has(key)) {
            out.push(builtFields.get(key)!);
        }
    }

    return { name: groupName, fields: out, expanded: options.expanded ?? true };
}

/** Compile a fixed record's presentation once when its format binding is registered. */
export function createStructDisplay<T>(spec: StructSpec<T>, presentation: StructPresentation<T>) {
    const plan = walkPlan(spec, presentation);
    for (const { fs } of plan) {
        if (isCharsSpec(fs) || isArraySpec(fs)) continue;
        if (fs.enum) stringifyKeys(fs.enum);
        if (fs.flags) {
            compileFlagTable(fs.flags);
            flagEntries(fs.flags);
            stringifyKeys(fs.flags);
        }
    }
    // Fixed record projections have no regrouping or label prefix. Emit their fields directly instead of
    // allocating the generic walk's key array, field map and subgroup maps for every effect in a creature.
    return (offset: number, data: T, name: string): ParsedGroup => {
        const fields: (ParsedField | ParsedGroup)[] = [];
        let cursor = offset;
        for (const step of plan) {
            const key = step.key as keyof T & string;
            const size = step.fixedSize ?? fieldSize(step.fs, data, key);
            fields.push(fieldFor(step.baseLabel, step.fs, step.pres, cursor, size, data[key]));
            cursor += step.advance ?? size;
        }
        return { name, fields, expanded: true };
    };
}

/**
 * A field's byte width where the spec alone fixes it. `undefined` for a `lengthFrom` array, whose width is
 * `data[key].length` and so belongs to the record rather than the spec.
 */
function fixedFieldSize(fs: FieldSpec): number | undefined {
    if (isArraySpec(fs)) {
        return typeof fs.count === "number" ? fs.count * codecByteLength(fs.element.codec) : undefined;
    }
    if (isCharsSpec(fs)) return fs.count;
    return codecByteLength(fs.codec);
}

function fieldSize<T>(fs: FieldSpec, data: T, key: keyof T & string): number {
    if (isArraySpec(fs)) {
        if (typeof fs.count === "number") {
            return fs.count * codecByteLength(fs.element.codec);
        }
        // lengthFrom: size from data[arrayKey].length × element bytes. The
        // count field's value is redundant here - array.length is the source
        // of truth (enforceDerivedFields keeps the count field in sync).
        const arr = data[key];
        if (!Array.isArray(arr)) {
            throw new TypeError(`lengthFrom array "${key}" expected an array in data, got ${typeof arr}.`);
        }
        return arr.length * codecByteLength(fs.element.codec);
    }
    if (isCharsSpec(fs)) {
        return fs.count;
    }
    return codecByteLength(fs.codec);
}

/**
 * A flags table as number/name pairs, parsed from its string keys once per table. Every flag field of
 * every record reads this, so rebuilding it per field allocated an array and re-parsed the keys per record.
 */
const flagEntriesCache = new WeakMap<object, readonly (readonly [number, string])[]>();

function flagEntries(flags: Readonly<Record<number, string>>): readonly (readonly [number, string])[] {
    let entries = flagEntriesCache.get(flags);
    if (entries === undefined) {
        entries = Object.entries(flags).map(([bit, displayName]) => [Number(bit), displayName] as const);
        flagEntriesCache.set(flags, entries);
    }
    return entries;
}

/**
 * Apply the spec's display-only `hidden` flag to a built display node. The field/group stays in the tree
 * (so the rebuilder reads it back by label and the byte round-trip is unaffected); the flag only tells the
 * editor view not to render it. Used for reserved/padding/magic fields (`unused*`, `unknown`, duplicated
 * signature/version) the user never edits.
 */
function withHidden<T extends ParsedField | ParsedGroup>(node: T, fs: FieldSpec): T {
    if (fs.hidden === true) node.hidden = true;
    return node;
}

function fieldFor(
    label: string,
    fs: FieldSpec,
    pres: FieldPresentation | undefined,
    offset: number,
    size: number,
    value: unknown,
): ParsedField | ParsedGroup {
    if (isCharsSpec(fs)) {
        // Chars fields preserve all wire bytes (including NULs) in the
        // canonical string for round-trip safety. Display strips trailing
        // NULs so a NUL-padded resref like `"EFF\0\0\0\0\0"` reads as
        // `"EFF"`. Interior NULs (rare, in unused/garbage fields) stay
        // verbatim so the display reflects the actual byte content.
        const raw = typeof value === "string" ? value : String(value);
        // Trim trailing NULs without a regex control-character literal (oxlint no-control-regex).
        let trimEnd = raw.length;
        while (trimEnd > 0 && raw.codePointAt(trimEnd - 1) === 0) trimEnd--;
        const trimmed = raw.slice(0, trimEnd);
        // Chars fields return from here rather than through `scalarFieldFor`, so the external-ref declaration
        // is attached on both paths - a resref's `ref` would otherwise never reach the display tree.
        const field: ParsedField = { name: label, value: trimmed, offset, size, type: "string" };
        if (fs.ref !== undefined) field.ref = fs.ref;
        return withHidden(field, fs);
    }

    if (isArraySpec(fs)) {
        if (fs.view === "slots" && fs.slotLabels && Array.isArray(value)) {
            // Per-slot semantic labels: emit the array as a sub-group whose
            // children carry the slot label and the element's full presentation
            // (codec type, plus enum/flags from `fs.element` if declared).
            const elementSize = codecByteLength(fs.element.codec);
            const slotLabels = fs.slotLabels;
            const slotElements = fs.slotElements;
            const slotRef = fs.slotRef;
            const children: ParsedField[] = value.map((elementValue, i) => {
                const slotLabel = slotLabels[i] ?? `Slot ${i}`;
                const elementSpec = slotElements?.[i] ?? fs.element;
                const child = scalarFieldFor(
                    slotLabel,
                    elementSpec,
                    offset + i * elementSize,
                    elementSize,
                    elementValue,
                );
                return slotRef === undefined ? child : { ...child, slotRef: { ref: slotRef, index: i } };
            });
            // Lay the slots on a single row (capped so a large slot array can't mint an absurdly wide grid;
            // only small scalar slot groups like Melee Animation actually render in the detail form).
            return withHidden(
                { name: label, fields: children, expanded: false, columns: Math.min(children.length, 4) },
                fs,
            );
        }
        // Trailing reserves and other byte-array fields are presented as a
        // single "(N values)" summary row rather than N unrolled scalars;
        // the canonical doc carries the full array if a downstream tool
        // needs it.
        const summary = Array.isArray(value) ? `(${value.length} values)` : value;
        return withHidden({ name: label, value: summary, offset, size, type: "padding" }, fs);
    }

    return withHidden(scalarFieldFor(label, fs, offset, size, value, pres), fs);
}

function scalarFieldFor(
    label: string,
    fs: ScalarFieldSpec,
    offset: number,
    size: number,
    value: unknown,
    pres?: FieldPresentation,
): ParsedField {
    const field = scalarFieldValue(label, fs, offset, size, value, pres);
    // One exit for the external-ref declaration. The body returns from three branches (enum / flags / plain)
    // and attaching it per-branch silently omits whichever branch a ref-carrying field happens to land in -
    // which is precisely what stranded every IDS-backed enum when only the plain branch carried it.
    return fs.ref === undefined ? field : { ...field, ref: fs.ref };
}

function scalarFieldValue(
    label: string,
    fs: ScalarFieldSpec,
    offset: number,
    size: number,
    value: unknown,
    pres?: FieldPresentation,
): ParsedField {
    if (fs.enum) {
        const resolved = fs.enum[value as number];
        return {
            name: label,
            value: resolved ?? `Unknown (${String(value)})`,
            offset,
            size,
            type: "enum",
            rawValue: value as number,
            enumOptions: stringifyKeys(fs.enum),
            ...(fs.enumOpen === true && { enumOpen: true }),
            // A packed/bitfield enum (e.g. a CRE kit dword) declares `format: "hex32"`; carry it so the value
            // prefix renders in hex ("0x00800000 Conjurer"). The enum NAME is still the display value - this
            // only tags how the numeric code is shown, never inferred from the value's magnitude.
            ...(pres?.format === "hex32" && { numericFormat: "hex32" as const }),
        };
    }

    if (fs.flags) {
        // Flag fields surface in canonical-doc as a flat `string[]`
        // projection, but slot-element data still flows through here as
        // raw `number` since the enclosing array's wire shape is
        // `number[]` (the per-slot flag annotation is a presentation
        // hint, not a structural change to the array element type).
        // Accept both shapes: projection -> repack via `flagArrayToInt`,
        // number -> use directly.
        const codecBitWidth = codecByteLength(fs.codec) * 8;
        const numeric = typeof value === "number" ? value : flagArrayToInt(fs.flags, value as FlagArray, codecBitWidth);
        const active: string[] = [];
        for (const [bit, displayName] of flagEntries(fs.flags)) {
            if ((numeric & bit) !== 0) active.push(displayName);
        }
        return {
            name: label,
            value: active.length > 0 ? active.join(", ") : "(none)",
            offset,
            size,
            type: "flags",
            rawValue: numeric,
            flagOptions: stringifyKeys(fs.flags),
            ...(fs.flagsRef ? { flagsRef: fs.flagsRef } : {}),
        };
    }

    const typeName: ParsedFieldType = codecNumericTypeName(fs.codec);
    let displayValue: unknown = value;
    let numericFormat: "hex32" | undefined;
    if (typeof value === "number") {
        // `hex32` is a true display concern (the stored number rendered in base 16). The codec keeps the value
        // signed (`i32` reads negative natively, preserved in `rawValue`); the hex display renders the unsigned
        // 32-bit pattern via `>>> 0`, so a sentinel like -1 shows `0xffffffff`, not the malformed `0x000000-1`
        // that `(-1).toString(16)` would pad to.
        if (pres?.format === "hex32") {
            displayValue = `0x${(value >>> 0).toString(16).padStart(8, "0")}`;
            numericFormat = "hex32";
        } else if (pres?.unit === "%") displayValue = `${value}%`;
    }
    return {
        name: label,
        value: displayValue,
        offset,
        size,
        type: typeName,
        rawValue: typeof value === "number" ? value : undefined,
        ...(numericFormat !== undefined && { numericFormat }),
    };
}
