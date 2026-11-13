/** EFF's snapshot and display projections; Rust owns decoding, validation and byte encoding. */
import { defaultCore } from "../core/runtime";
import { coreValue, fieldValue } from "../ie-common/core-values";
import { projectCoreTree } from "../ie-common/core-tree";
import { group } from "../ie-common/parse-helpers";
import { structFromDisplayFull } from "../ie-common/rebuild-ability-effects";
import { parseWithSchemaValidation } from "../schema-validation";
import type { ParsedGroup, ParseResult, ParseOpaqueRange } from "../types";
import { decodeOpaqueRange } from "../opaque-range";
import { effCanonicalDocumentSchemaPermissive, type EffCanonicalDocument } from "./canonical-schemas";
import { effHeaderSpec } from "./specs/header";
import { effBodySpecAnnotated } from "./specs/body.overrides";
import { effTree } from "./tree";

export function effDocument(result: ParseResult): EffCanonicalDocument {
    if (result.unreadableSections?.length)
        throw new Error(`The ${result.unreadableSections.join(", ")} section could not be read`);
    const find = (name: string) => {
        const found = result.root.fields.find((e): e is ParsedGroup => "fields" in e && e.name === name);
        if (!found) throw new Error(`Missing EFF group: "${name}" in "${result.root.name}"`);
        return found;
    };
    const raw = result.document ?? {
        header: structFromDisplayFull(find("EFF Header"), effHeaderSpec, {}),
        body: structFromDisplayFull(find("EFF Body"), effBodySpecAnnotated, {}),
    };
    return parseWithSchemaValidation(effCanonicalDocumentSchemaPermissive, raw, "Invalid EFF canonical document");
}

export function effBytes(document: EffCanonicalDocument, opaqueRanges: readonly ParseOpaqueRange[] = []): Uint8Array {
    const rows: Readonly<Record<string, unknown>>[] = [document.header, document.body];
    const records = [effHeaderSpec, effBodySpecAnnotated].map((spec, section) => [
        Object.fromEntries(
            Object.entries(spec).map(([key, field]) => [key, fieldValue(field, rows[section]![key], "EFF")]),
        ),
    ]);
    const doc = coreValue(defaultCore().create("eff", records));
    try {
        if (opaqueRanges.length) {
            const base = doc.bytes();
            const [tail] = opaqueRanges;
            if (opaqueRanges.length !== 1 || !tail || tail.offset !== base.length)
                throw new Error("EFF opaque bytes must follow its fixed records");
            const raw = decodeOpaqueRange(tail);
            const bytes = new Uint8Array(base.length + raw.length);
            bytes.set(base);
            bytes.set(raw, base.length);
            coreValue(doc.replaceBytes(bytes));
        }
        return coreValue(doc.write());
    } finally {
        doc.free();
    }
}

export function parseEff(bytes: Uint8Array): ParseResult {
    const opened = defaultCore().open(bytes, "eff");
    if (!opened.ok)
        return {
            format: "eff",
            formatName: "Infinity Engine EFF v2",
            root: group("EFF File", []),
            errors: opened.diagnostics.map((d) => d.message),
        };
    const doc = opened.value;
    try {
        return projectCoreTree(doc, effTree, doc.openDiagnostics, { bytes, layout: doc.openLayout });
    } finally {
        doc.free();
    }
}
