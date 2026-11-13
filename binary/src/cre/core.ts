/** Creature snapshot values and display projection; Rust owns decoding and encoding. */
import { defaultCore } from "../core/runtime";
import { coreValue, fieldValue } from "../ie-common/core-values";
import { projectCoreTree } from "../ie-common/core-tree";
import { group } from "../ie-common/parse-helpers";
import type { ParseResult } from "../types";
import type { CreCanonicalDocument } from "./canonical-schemas";
import { rebuildCreCanonicalDocument } from "./canonical-reader";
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
    return rebuildCreCanonicalDocument(result);
}

export function creBytes(document: CreCanonicalDocument): Uint8Array {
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
    const doc = coreValue(defaultCore().create("cre", records));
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
