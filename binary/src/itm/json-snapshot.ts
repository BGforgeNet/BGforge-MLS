/** The stable ITM JSON envelope; record construction and byte encoding belong to the Rust core. */
import { itmCanonicalSnapshotSchemaPermissive, type ItmCanonicalSnapshot } from "./canonical-schemas";
import { itmParser, itmDocument, itmBytes } from "./index";
import type { ParseResult } from "../types";
import { createIeJsonSnapshot } from "../ie-common/json-snapshot";

function snapshot(result: ParseResult): ItmCanonicalSnapshot {
    return {
        schemaVersion: 1,
        format: "itm",
        formatName: result.formatName,
        document: itmDocument(result),
        ...(result.opaqueRanges?.length ? { opaqueRanges: result.opaqueRanges } : {}),
        ...(result.warnings ? { warnings: result.warnings } : {}),
    };
}

const layer = createIeJsonSnapshot<ItmCanonicalSnapshot>({
    formatLabel: "ITM",
    snapshotSchemaPermissive: itmCanonicalSnapshotSchemaPermissive,
    createSnapshot: snapshot,
    serializeSnapshot: (value) => itmBytes(value.document),
    getParser: () => itmParser,
});
export const buildCanonicalItmJsonSnapshot = layer.buildJson;
export const createCanonicalItmJsonSnapshot = layer.createJson;
export const loadCanonicalItmJsonSnapshot = layer.loadJson;
