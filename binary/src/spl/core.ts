/** SPL's compatibility projection and snapshot field values; Rust owns record layout and byte encoding. */
import { defaultCore } from "../core/runtime";
import type { CoreDoc } from "../core/wasm";
import { coreValue, fieldValue } from "../ie-common/core-values";
export { coreValue } from "../ie-common/core-values";
import { group } from "../ie-common/parse-helpers";
import type { ParseResult } from "../types";
import { parseWithSchemaValidation } from "../schema-validation";
import { rebuildAbilityEffectsDocument } from "../ie-common/rebuild-ability-effects";
import { effectSpecAnnotated } from "../ie-common/specs/effect.overrides";
import { splHeaderSpecAnnotated } from "./specs/header.overrides";
import { splAbilityPresentation, splAbilitySpecAnnotated } from "./specs/ability.overrides";
import { splCanonicalDocumentSchemaPermissive, type SplCanonicalDocument } from "./canonical-schemas";
import { splTree } from "./tree";

/** The snapshot's data projection, including the legacy display-tree-only representation. */
export function splDocument(result: ParseResult): SplCanonicalDocument {
    if (result.unreadableSections?.length) {
        throw new Error(`The ${result.unreadableSections.join(", ")} section could not be read`);
    }
    const raw =
        result.document ??
        rebuildAbilityEffectsDocument(result, {
            label: "SPL",
            headerSpec: splHeaderSpecAnnotated,
            abilitySpec: splAbilitySpecAnnotated,
            headerPresentation: {},
            abilityPresentation: splAbilityPresentation,
        });
    return parseWithSchemaValidation(splCanonicalDocumentSchemaPermissive, raw, "Invalid SPL canonical document");
}

/** Creates a temporary core document from snapshot data. The caller owns and must free it. */
export function splFromDocument(document: SplCanonicalDocument): CoreDoc {
    const records = [[document.header], document.abilities, document.effects];
    const specs = [splHeaderSpecAnnotated, splAbilitySpecAnnotated, effectSpecAnnotated];
    return coreValue(
        defaultCore().create(
            "spl",
            records.map((rows, section) =>
                rows.map((row) => {
                    // Each row is a schema-validated record; its spec supplies exactly these keys.
                    const values: Readonly<Record<string, unknown>> = row;
                    return Object.fromEntries(
                        Object.entries(specs[section]!).map(([key, spec]) => [
                            key,
                            fieldValue(spec, values[key], "SPL"),
                        ]),
                    );
                }),
            ),
        ),
    );
}

/** Writes through the core, including when a caller supplies an edited snapshot data projection. */
export function splBytes(document: SplCanonicalDocument): Uint8Array {
    const doc = splFromDocument(document);
    try {
        return coreValue(doc.write());
    } finally {
        doc.free();
    }
}

/** Projects only the records the core found readable. */
export function splCoreTree(doc: CoreDoc): ParseResult {
    const sections = doc.layout().sections;
    const run = (id: number) => {
        const section = sections[id];
        return section?.state === "readable" ? { offset: section.offset, count: section.count } : undefined;
    };
    const result = splTree.build(doc.bytes(), run(1), run(2));
    const warnings = doc.openDiagnostics.filter((d) => d.severity === "warning").map((d) => d.message);
    const errors = doc.openDiagnostics.filter((d) => d.severity === "error").map((d) => d.message);
    const unreadableSections = sections
        .filter((section) => section.state === "unreadable")
        .map((section) => section.name);
    if (warnings.length) result.warnings = warnings;
    if (errors.length) result.errors = errors;
    if (unreadableSections.length) result.unreadableSections = unreadableSections;
    return result;
}

export function parseSpl(bytes: Uint8Array): ParseResult {
    const opened = defaultCore().open(bytes, "spl");
    if (!opened.ok)
        return {
            format: "spl",
            formatName: "Infinity Engine SPL v1",
            root: group("SPL File", []),
            errors: opened.diagnostics.map((d) => d.message),
        };
    try {
        return splCoreTree(opened.value);
    } finally {
        opened.value.free();
    }
}
