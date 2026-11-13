/**
 * Exports a binary format's wire spec as JSON for the Rust core under `crates/`, whose build script turns it into
 * static field tables. The TypeScript spec stays the one authoring home; the JSON is its generated projection, and
 * `test/spec-export.test.ts` fails when the committed file differs from a fresh export. The resource-type table the
 * archive index reads goes out the same way.
 *
 * What the export carries per field: its name, the byte offset and size computed from declaration order and codec
 * widths, the codec by name, and the declaration keys that are data (role, derivedFrom, domain, enum and flag
 * tables, refs). Display-only keys stay out, so a tooltip or label edit does not change the hash the core embeds.
 * Every key is classified below; an unclassified one, or any function value, fails the export instead of being
 * dropped by `JSON.stringify`.
 */

import { createHash } from "node:crypto";
import path from "node:path";
import { resourceTypeEntries } from "../../src/archive/resource-type";
import { areContainerSpec } from "../../src/are/specs/container";
import { areHeaderSpec } from "../../src/are/specs/header";
import { areItemSpec } from "../../src/are/specs/item";
import { stoDrinkSpec } from "../../src/sto/specs/drink";
import {
    stoCureSpecAnnotated,
    stoHeaderSpecAnnotated,
    stoItemSpecAnnotated,
} from "../../src/sto/specs/header.overrides";
import { creHeaderSpecAnnotated } from "../../src/cre/specs/header.overrides";
import { creItemSpecAnnotated } from "../../src/cre/specs/item.overrides";
import { creKnownSpellSpecAnnotated } from "../../src/cre/specs/known-spell.overrides";
import { creMemorizedSpellSpecAnnotated } from "../../src/cre/specs/memorized-spell.overrides";
import { creSpellMemInfoSpecAnnotated } from "../../src/cre/specs/spell-mem-info.overrides";
import {
    CRE_ITEM_REF_SLOT_COUNT,
    CRE_ITEM_SLOT_COUNT,
    CRE_ITEM_SLOT_LABELS,
    CRE_SIGNATURE,
    CRE_VERSION_V1,
} from "../../src/cre/types";
import { effBodySpecAnnotated } from "../../src/eff/specs/body.overrides";
import { effHeaderSpec } from "../../src/eff/specs/header";
import { EFF_SIGNATURE, EFF_VERSION_V2 } from "../../src/eff/types";
import { effectSpecAnnotated } from "../../src/ie-common/specs/effect.overrides";
import { itmAbilitySpecAnnotated } from "../../src/itm/specs/ability.overrides";
import { itmHeaderSpecAnnotated } from "../../src/itm/specs/header.overrides";
import { ITM_SIGNATURE, ITM_VERSION_V1 } from "../../src/itm/types";
import { splAbilitySpecAnnotated } from "../../src/spl/specs/ability.overrides";
import { splHeaderSpecAnnotated } from "../../src/spl/specs/header.overrides";
import { SPL_SIGNATURE, SPL_VERSION_V1 } from "../../src/spl/types";
import { codecByteLength, codecNumericTypeName } from "../../src/spec/codec-meta";
import type { FieldSpec, ScalarFieldSpec } from "../../src/spec/types";

export const ITM_EXPORT_PATH = path.resolve(import.meta.dirname, "../../../crates/formats-ie/spec/itm.json");
export const SPL_EXPORT_PATH = path.resolve(import.meta.dirname, "../../../crates/formats-ie/spec/spl.json");
export const EFF_EXPORT_PATH = path.resolve(import.meta.dirname, "../../../crates/formats-ie/spec/eff.json");
export const CRE_EXPORT_PATH = path.resolve(import.meta.dirname, "../../../crates/formats-ie/spec/cre.json");
export const ARE_EXPORT_PATH = path.resolve(import.meta.dirname, "../../../crates/formats-ie/spec/are.json");
export const STO_EXPORT_PATH = path.resolve(import.meta.dirname, "../../../crates/formats-ie/spec/sto.json");
export const RESOURCE_TYPES_EXPORT_PATH = path.resolve(
    import.meta.dirname,
    "../../../crates/archive-ie/spec/resource-types.json",
);

type JsonValue = string | number | boolean | null | readonly JsonValue[] | { readonly [key: string]: JsonValue };

interface ScalarExport {
    readonly codec: ReturnType<typeof codecNumericTypeName>;
    readonly [key: string]: JsonValue;
}

interface FieldExport {
    readonly name: string;
    readonly offset: number;
    readonly size: number;
    readonly [key: string]: JsonValue;
}

interface StructExport {
    readonly size: number;
    readonly fields: readonly FieldExport[];
}

export interface FormatExport {
    readonly format: string;
    readonly signature: string;
    readonly version: string;
    readonly structs: Readonly<Record<string, StructExport>>;
}

/**
 * Keys copied into the export, and keys left out as display-only. The structural keys (`kind`, `codec`, `count`,
 * `element`, `slotElements`) are exported by the code that reads them: `codec` is an object, exported by name.
 */
const SCALAR_DATA_KEYS = new Set(["role", "derivedFrom", "domain", "enum", "enumOpen", "flags", "flagsRef", "ref"]);
const SCALAR_DISPLAY_KEYS = new Set(["description", "docUrl", "hidden"]);
const ARRAY_DATA_KEYS = new Set(["slotRef", "addable", "removable"]);
const ARRAY_DISPLAY_KEYS = new Set(["view", "slotLabels", "hidden"]);
const CHARS_DATA_KEYS = new Set(["ref"]);
const CHARS_DISPLAY_KEYS = new Set(["hidden"]);
const STRUCTURAL_KEYS = new Set(["kind", "codec", "count", "element", "slotElements"]);

/** Deep-copies a declaration value, refusing anything `JSON.stringify` would drop or distort. */
function plainData(value: unknown, at: string): JsonValue {
    if (value === null || typeof value === "string" || typeof value === "boolean") return value;
    if (typeof value === "number") {
        if (!Number.isFinite(value)) throw new Error(`${at}: non-finite number ${value} cannot be exported`);
        return value;
    }
    if (Array.isArray(value)) return value.map((item, i) => plainData(item, `${at}[${i}]`));
    if (typeof value === "object") {
        const out: Record<string, JsonValue> = {};
        for (const [key, item] of Object.entries(value)) out[key] = plainData(item, `${at}.${key}`);
        return out;
    }
    throw new Error(`${at}: a ${typeof value} value is not data and cannot be exported`);
}

function unclassified(at: string, key: string): Error {
    return new Error(`${at}: declaration key "${key}" is not classified by the spec export (data or display-only)`);
}

function exportScalar(spec: ScalarFieldSpec, at: string): ScalarExport {
    const out: Record<string, JsonValue> = {};
    for (const [key, value] of Object.entries(spec)) {
        if (STRUCTURAL_KEYS.has(key) || SCALAR_DISPLAY_KEYS.has(key)) continue;
        if (!SCALAR_DATA_KEYS.has(key)) throw unclassified(at, key);
        out[key] = plainData(value, `${at}.${key}`);
    }
    return { codec: codecNumericTypeName(spec.codec), ...out };
}

function exportField(name: string, spec: FieldSpec, offset: number, at: string): FieldExport {
    if (spec.kind === "chars") {
        const out: Record<string, JsonValue> = {};
        for (const [key, value] of Object.entries(spec)) {
            if (STRUCTURAL_KEYS.has(key) || CHARS_DISPLAY_KEYS.has(key)) continue;
            if (!CHARS_DATA_KEYS.has(key)) throw unclassified(at, key);
            out[key] = plainData(value, `${at}.${key}`);
        }
        return { name, offset, size: spec.count, kind: "chars", count: spec.count, ...out };
    }
    if (spec.kind === "array") {
        // A count read from another field or computed by a function makes the struct variable-sized: no fixed
        // offsets follow it, and the core needs the count source as a named field or a topology entry instead.
        if (typeof spec.count !== "number") {
            throw new TypeError(
                `${at}: only fixed array counts can be exported, got ${Object.keys(spec.count).join(", ")}`,
            );
        }
        const count = spec.count;
        const elementBytes = codecByteLength(spec.element.codec);
        const out: Record<string, JsonValue> = {};
        for (const [key, value] of Object.entries(spec)) {
            if (STRUCTURAL_KEYS.has(key) || ARRAY_DISPLAY_KEYS.has(key)) continue;
            if (!ARRAY_DATA_KEYS.has(key)) throw unclassified(at, key);
            out[key] = plainData(value, `${at}.${key}`);
        }
        if (spec.slotElements) {
            out["slotElements"] = spec.slotElements.map((slot, i) => {
                if (codecByteLength(slot.codec) !== elementBytes) {
                    throw new Error(`${at}.slotElements[${i}]: wire width differs from the shared element's`);
                }
                return exportScalar(slot, `${at}.slotElements[${i}]`);
            });
        }
        return {
            name,
            offset,
            size: count * elementBytes,
            kind: "array",
            count,
            element: exportScalar(spec.element, `${at}.element`),
            ...out,
        };
    }
    return { name, offset, size: codecByteLength(spec.codec), kind: "scalar", ...exportScalar(spec, at) };
}

/** The wire slot a scalar part is packed into, or undefined for a field that owns its bytes. */
function packedSlot(field: FieldSpec): string | undefined {
    return field.kind === undefined ? field.packedAs : undefined;
}

/**
 * One wire field for a run of consecutive parts packed into one slot (`packedAs`): the slot's offset, width and
 * codec once, and each part's name, bit range and data keys under `parts`.
 */
function exportPacked(
    slot: string,
    parts: readonly [string, ScalarFieldSpec][],
    offset: number,
    at: string,
): FieldExport {
    const [first] = parts;
    if (first === undefined) throw new Error(`${at}: a packed slot with no parts`);
    const codec = codecNumericTypeName(first[1].codec);
    const exportedParts = parts.map(([name, part]) => {
        if (codecNumericTypeName(part.codec) !== codec) throw new Error(`${at}.${name}: codec differs from its slot's`);
        if (part.bitRange === undefined) throw new Error(`${at}.${name}: a packed part needs a bitRange`);
        const { packedAs: _slot, bitRange, ...rest } = part;
        const { codec: _codec, ...data } = exportScalar(rest, `${at}.${name}`);
        return { name, bitRange: plainData(bitRange, `${at}.${name}.bitRange`), ...data };
    });
    return { name: slot, offset, size: codecByteLength(first[1].codec), kind: "scalar", codec, parts: exportedParts };
}

/**
 * Lays a struct's fields out in declaration order, each starting where the previous one ends; parts packed into
 * one slot (`packedAs`, consecutive by the spec's own rule) take that slot's bytes once.
 */
export function exportStruct(structName: string, spec: Readonly<Record<string, FieldSpec>>): StructExport {
    const fields: FieldExport[] = [];
    let offset = 0;
    const entries = Object.entries(spec);
    for (let i = 0; i < entries.length;) {
        const [name, field] = entries[i]!;
        const slot = packedSlot(field);
        let exported: FieldExport;
        if (slot === undefined) {
            exported = exportField(name, field, offset, `${structName}.${name}`);
            i++;
        } else {
            const parts: [string, ScalarFieldSpec][] = [];
            for (; i < entries.length; i++) {
                const [partName, part] = entries[i]!;
                if (part.kind !== undefined || part.packedAs !== slot) break;
                parts.push([partName, part]);
            }
            exported = exportPacked(slot, parts, offset, `${structName}.${slot}`);
        }
        fields.push(exported);
        offset += exported.size;
    }
    return { size: offset, fields };
}

/**
 * Serializes an export with its content hash: the sha256 of the JSON text without the hash, which sits alone on
 * the second line so a reader recovers the hashed text by deleting exactly that line.
 */
export function renderExport(body: FormatExport | ResourceTypesExport): string {
    const text = `${JSON.stringify(body, null, 4)}\n`;
    const hash = createHash("sha256").update(text).digest("hex");
    return text.replace(/^\{\n/, `{\n    "hash": "${hash}",\n`);
}

const ascii = (bytes: readonly number[]) => String.fromCodePoint(...bytes);

export function itmExport(): FormatExport {
    return {
        format: "itm",
        signature: ascii(ITM_SIGNATURE),
        version: ascii(ITM_VERSION_V1),
        structs: {
            header: exportStruct("header", itmHeaderSpecAnnotated),
            ability: exportStruct("ability", itmAbilitySpecAnnotated),
            effect: exportStruct("effect", effectSpecAnnotated),
        },
    };
}

export function effExport(): FormatExport {
    return {
        format: "eff",
        signature: String.fromCodePoint(...EFF_SIGNATURE),
        version: String.fromCodePoint(...EFF_VERSION_V2),
        structs: {
            header: exportStruct("header", effHeaderSpec),
            body: exportStruct("body", effBodySpecAnnotated),
        },
    };
}

export function splExport(): FormatExport {
    return {
        format: "spl",
        signature: ascii(SPL_SIGNATURE),
        version: ascii(SPL_VERSION_V1),
        structs: {
            header: exportStruct("header", splHeaderSpecAnnotated),
            ability: exportStruct("ability", splAbilitySpecAnnotated),
            effect: exportStruct("effect", effectSpecAnnotated),
        },
    };
}

export interface CreExport extends FormatExport {
    /** The item-slot block: `count` 16-bit entries, the first `refCount` holding item-table indices. */
    readonly itemSlots: { readonly count: number; readonly refCount: number; readonly labels: readonly string[] };
}

export function creExport(): CreExport {
    return {
        format: "cre",
        signature: ascii(CRE_SIGNATURE),
        version: ascii(CRE_VERSION_V1),
        structs: {
            header: exportStruct("header", creHeaderSpecAnnotated),
            knownSpell: exportStruct("knownSpell", creKnownSpellSpecAnnotated),
            spellMemInfo: exportStruct("spellMemInfo", creSpellMemInfoSpecAnnotated),
            memorizedSpell: exportStruct("memorizedSpell", creMemorizedSpellSpecAnnotated),
            effectV1: exportStruct("effectV1", effectSpecAnnotated),
            effectV2: exportStruct("effectV2", effBodySpecAnnotated),
            item: exportStruct("item", creItemSpecAnnotated),
        },
        itemSlots: { count: CRE_ITEM_SLOT_COUNT, refCount: CRE_ITEM_REF_SLOT_COUNT, labels: [...CRE_ITEM_SLOT_LABELS] },
    };
}

export function areExport(): FormatExport {
    return {
        format: "are",
        signature: "AREA",
        version: "V1.0",
        structs: {
            header: exportStruct("header", areHeaderSpec),
            container: exportStruct("container", areContainerSpec),
            item: exportStruct("item", areItemSpec),
        },
    };
}

export function stoExport(): FormatExport {
    return {
        format: "sto",
        signature: "STOR",
        version: "V1.0",
        structs: {
            header: exportStruct("header", stoHeaderSpecAnnotated),
            item: exportStruct("item", stoItemSpecAnnotated),
            drink: exportStruct("drink", stoDrinkSpec),
            cure: exportStruct("cure", stoCureSpecAnnotated),
        },
    };
}

export interface ResourceTypesExport {
    readonly format: "resource-types";
    readonly types: readonly { readonly code: number; readonly ext: string }[];
}

/** The resType-to-extension table the archive index names override files and resources by. */
export function resourceTypesExport(): ResourceTypesExport {
    return {
        format: "resource-types",
        types: resourceTypeEntries().map(([code, ext]) => ({ code, ext })),
    };
}
