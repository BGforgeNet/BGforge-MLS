/** The stable SPL JSON envelope; record construction and byte encoding belong to the Rust core. */
import { splCanonicalSnapshotSchemaPermissive, type SplCanonicalSnapshot } from "./canonical-schemas";
import { splParser, splDocument, splBytes } from "./index";
import type { ParseResult } from "../types";
import { createIeJsonSnapshot } from "../ie-common/json-snapshot";

function snapshot(result: ParseResult): SplCanonicalSnapshot {
    return {
        schemaVersion: 1,
        format: "spl",
        formatName: result.formatName,
        document: splDocument(result),
        ...(result.opaqueRanges?.length ? { opaqueRanges: result.opaqueRanges } : {}),
        ...(result.warnings ? { warnings: result.warnings } : {}),
    };
}

const layer = createIeJsonSnapshot<SplCanonicalSnapshot>({
    formatLabel: "SPL",
    snapshotSchemaPermissive: splCanonicalSnapshotSchemaPermissive,
    createSnapshot: snapshot,
    serializeSnapshot: (value) => splBytes(value.document),
    getParser: () => splParser,
});
export const buildCanonicalSplJsonSnapshot = layer.buildJson;
export const createCanonicalSplJsonSnapshot = layer.createJson;
export const loadCanonicalSplJsonSnapshot = layer.loadJson;
