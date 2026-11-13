/** Creature snapshot values and display projection; Rust owns decoding and encoding. */
import { defaultCore } from "../core/runtime";
import { coreValue, fieldValue } from "../ie-common/core-values";
import { projectCoreTree } from "../ie-common/core-tree";
import { group } from "../ie-common/parse-helpers";
import type { ParsedField, ParsedGroup, ParseResult } from "../types";
import type { CoreDoc } from "../core/wasm";
import { parseWithSchemaValidation } from "../schema-validation";
import { structFromDisplayFull } from "../ie-common/rebuild-ability-effects";
import { creCanonicalDocumentSchemaPermissive, type CreCanonicalDocument } from "./canonical-schemas";
import { CRE_GROUP_LABELS, CRE_ITEM_SLOT_LABELS } from "./types";
import { creHeaderSpecAnnotated } from "./specs/header.overrides";
import { creKnownSpellSpecAnnotated } from "./specs/known-spell.overrides";
import { creSpellMemInfoSpecAnnotated } from "./specs/spell-mem-info.overrides";
import { creMemorizedSpellSpecAnnotated } from "./specs/memorized-spell.overrides";
import { creItemSpecAnnotated } from "./specs/item.overrides";
import { effectSpecAnnotated } from "../ie-common/specs/effect.overrides";
import { effBodySpecAnnotated } from "../eff/specs/body.overrides";
import { creTree } from "./tree";

export function creDocument(result: ParseResult): CreCanonicalDocument {
    if (result.unreadableSections?.length)
        throw new Error(`The ${result.unreadableSections.join(", ")} section could not be read`);
    return parseWithSchemaValidation(
        creCanonicalDocumentSchemaPermissive,
        result.document ?? documentFromDisplay(result),
        "Invalid CRE canonical document",
    );
}

/** Reconstructs snapshot values when a caller has edited the display tree and cleared its cached document. */
function documentFromDisplay(result: ParseResult) {
    const section = (name: string): ParsedGroup => {
        const found = result.root.fields.find(
            (entry): entry is ParsedGroup => "fields" in entry && entry.name === name,
        );
        if (!found) throw new Error(`Missing CRE group: "${name}"`);
        return found;
    };
    const records = (name: string) => section(name).fields.filter((entry): entry is ParsedGroup => "fields" in entry);
    const header = structFromDisplayFull(section(CRE_GROUP_LABELS.header), creHeaderSpecAnnotated, {});
    const effectGroups = records(CRE_GROUP_LABELS.effects);
    const effects =
        header.effStructureVersion === 0
            ? {
                  kind: "v1" as const,
                  records: effectGroups.map((g) => structFromDisplayFull(g, effectSpecAnnotated, {})),
              }
            : {
                  kind: "v2" as const,
                  records: effectGroups.map((g) => structFromDisplayFull(g, effBodySpecAnnotated, {})),
              };
    const slots = new Map(
        section(CRE_GROUP_LABELS.itemSlots)
            .fields.filter((entry): entry is ParsedField => !("fields" in entry))
            .map((entry) => [entry.name, entry]),
    );
    return {
        header,
        knownSpells: records(CRE_GROUP_LABELS.knownSpells).map((g) =>
            structFromDisplayFull(g, creKnownSpellSpecAnnotated, {}),
        ),
        spellMemInfo: records(CRE_GROUP_LABELS.spellMemInfo).map((g) =>
            structFromDisplayFull(g, creSpellMemInfoSpecAnnotated, {}),
        ),
        memorizedSpells: records(CRE_GROUP_LABELS.memorizedSpells).map((g) =>
            structFromDisplayFull(g, creMemorizedSpellSpecAnnotated, {}),
        ),
        effects,
        items: records(CRE_GROUP_LABELS.items).map((g) => structFromDisplayFull(g, creItemSpecAnnotated, {})),
        itemSlots: CRE_ITEM_SLOT_LABELS.map((label) => {
            const field = slots.get(label);
            const value = field?.rawValue ?? field?.value;
            if (typeof value !== "number") throw new TypeError(`Item slot "${label}" had no numeric rawValue/value`);
            return value;
        }),
    };
}

/** Creates a core document from snapshot values. The caller owns and frees the handle. */
export function creFromDocument(document: CreCanonicalDocument): CoreDoc {
    const rows: readonly (readonly Readonly<Record<string, unknown>>[])[] = [
        [document.header],
        document.knownSpells,
        document.spellMemInfo,
        document.memorizedSpells,
        document.effects.records,
        document.items,
    ];
    const specs = [
        creHeaderSpecAnnotated,
        creKnownSpellSpecAnnotated,
        creSpellMemInfoSpecAnnotated,
        creMemorizedSpellSpecAnnotated,
        document.effects.kind === "v1" ? effectSpecAnnotated : effBodySpecAnnotated,
        creItemSpecAnnotated,
    ];
    const records = rows.map((section, i) =>
        section.map((row) =>
            Object.fromEntries(
                Object.entries(specs[i]!).map(([key, spec]) => [key, fieldValue(spec, row[key], "CRE")]),
            ),
        ),
    );
    records.push(document.itemSlots.map((value) => ({ value: { kind: "int" as const, value } })));
    return coreValue(defaultCore().create("cre", records));
}

export function creBytes(document: CreCanonicalDocument): Uint8Array {
    const doc = creFromDocument(document);
    try {
        return coreValue(doc.write());
    } finally {
        doc.free();
    }
}

export function parseCre(bytes: Uint8Array): ParseResult {
    const opened = defaultCore().open(bytes, "cre");
    if (!opened.ok)
        return {
            format: "cre",
            formatName: "Infinity Engine CRE v1",
            root: group("CRE File", []),
            errors: opened.diagnostics.map((d) => d.message),
        };
    const doc = opened.value;
    try {
        return projectCoreTree(doc, creTree, doc.openDiagnostics, { bytes, layout: doc.openLayout });
    } finally {
        doc.free();
    }
}
