/** ITM's compatibility projection and snapshot field values; Rust owns record layout and byte encoding. */
import { defaultCore } from "../core/runtime";
import type { CoreDoc, Outcome } from "../core/wasm";
import type { Value } from "../core/boundary";
import { group } from "../ie-common/parse-helpers";
import type { ParseResult } from "../types";
import { parseWithSchemaValidation } from "../schema-validation";
import { rebuildAbilityEffectsDocument } from "../ie-common/rebuild-ability-effects";
import { effectSpecAnnotated } from "../ie-common/specs/effect.overrides";
import { codecByteLength } from "../spec/codec-meta";
import { flagArrayToInt } from "../spec/coded-projection";
import { isArraySpec, isCharsSpec, type FieldSpec } from "../spec/types";
import { itmHeaderSpecAnnotated } from "./specs/header.overrides";
import { itmAbilityPresentation, itmAbilitySpecAnnotated } from "./specs/ability.overrides";
import { itmCanonicalDocumentSchemaPermissive, type ItmCanonicalDocument } from "./canonical-schemas";
import { itmTree } from "./tree";

export function coreValue<T>(outcome: Outcome<T>): T {
    if (!outcome.ok) throw new Error(outcome.diagnostics.map((d) => d.message).join("; "));
    return outcome.value;
}

/** The snapshot's data projection, including the legacy display-tree-only representation. */
export function itmDocument(result: ParseResult): ItmCanonicalDocument {
    if (result.unreadableSections?.length) {
        throw new Error(`The ${result.unreadableSections.join(", ")} section could not be read`);
    }
    const raw =
        result.document ??
        rebuildAbilityEffectsDocument(result, {
            label: "ITM",
            headerSpec: itmHeaderSpecAnnotated,
            abilitySpec: itmAbilitySpecAnnotated,
            headerPresentation: {},
            abilityPresentation: itmAbilityPresentation,
        });
    return parseWithSchemaValidation(itmCanonicalDocumentSchemaPermissive, raw, "Invalid ITM canonical document");
}

/** Converts the snapshot's named flags and Latin-1 strings to boundary values, without calculating wire offsets. */
function fieldValue(spec: FieldSpec, value: unknown): Value {
    if (isCharsSpec(spec)) {
        if (typeof value !== "string") throw new Error("Expected text");
        const bytes = Array.from(value, (c) => c.codePointAt(0)!);
        if (bytes.some((b) => b > 255)) throw new Error("ITM strings contain only byte-valued characters");
        return { kind: "chars", bytes };
    }
    if (isArraySpec(spec)) {
        if (!Array.isArray(value) || !value.every((v): v is number => typeof v === "number"))
            throw new Error("Expected integer array");
        return { kind: "ints", values: value };
    }
    if (spec.flags) {
        if (!Array.isArray(value) || !value.every((v): v is string => typeof v === "string"))
            throw new Error("Expected flag names");
        return { kind: "int", value: flagArrayToInt(spec.flags, value, codecByteLength(spec.codec) * 8) };
    }
    if (typeof value !== "number") throw new Error("Expected integer");
    return { kind: "int", value };
}

/** Creates a temporary core document from snapshot data. The caller owns and must free it. */
export function itmFromDocument(document: ItmCanonicalDocument): CoreDoc {
    const records = [[document.header], document.abilities, document.effects];
    const specs = [itmHeaderSpecAnnotated, itmAbilitySpecAnnotated, effectSpecAnnotated];
    return coreValue(
        defaultCore().create(
            "itm",
            records.map((rows, section) =>
                rows.map((row) => {
                    // Each row is a schema-validated record; its spec supplies exactly these keys.
                    const values: Readonly<Record<string, unknown>> = row;
                    return Object.fromEntries(
                        Object.entries(specs[section]!).map(([key, spec]) => [key, fieldValue(spec, values[key])]),
                    );
                }),
            ),
        ),
    );
}

/** Writes through the core, including when a caller supplies an edited snapshot data projection. */
export function itmBytes(document: ItmCanonicalDocument): Uint8Array {
    const doc = itmFromDocument(document);
    try {
        return coreValue(doc.write());
    } finally {
        doc.free();
    }
}

/** Projects only the records the core found readable. */
export function itmCoreTree(doc: CoreDoc): ParseResult {
    const sections = doc.layout().sections;
    const run = (id: number) => {
        const section = sections[id];
        return section?.state === "readable" ? { offset: section.offset, count: section.count } : undefined;
    };
    const result = itmTree.build(doc.bytes(), run(1), run(2));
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

export function parseItm(bytes: Uint8Array): ParseResult {
    const opened = defaultCore().open(bytes, "itm");
    if (!opened.ok)
        return {
            format: "itm",
            formatName: "Infinity Engine ITM v1",
            root: group("ITM File", []),
            errors: opened.diagnostics.map((d) => d.message),
        };
    try {
        return itmCoreTree(opened.value);
    } finally {
        opened.value.free();
    }
}
