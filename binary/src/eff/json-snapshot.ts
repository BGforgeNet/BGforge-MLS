/** The EFF JSON envelope; the core constructs and encodes its fixed records. */
import { effCanonicalSnapshotSchemaPermissive, type EffCanonicalSnapshot } from "./canonical-schemas";
import { effParser, effDocument, effBytes } from "./index";
import type { ParseResult } from "../types";
import { createIeJsonSnapshot } from "../ie-common/json-snapshot";

function snapshot(result: ParseResult): EffCanonicalSnapshot {
    return {
        schemaVersion: 1,
        format: "eff",
        formatName: result.formatName,
        document: effDocument(result),
        ...(result.opaqueRanges?.length ? { opaqueRanges: result.opaqueRanges } : {}),
        ...(result.warnings ? { warnings: result.warnings } : {}),
    };
}

const layer = createIeJsonSnapshot<EffCanonicalSnapshot>({
    formatLabel: "EFF",
    snapshotSchemaPermissive: effCanonicalSnapshotSchemaPermissive,
    createSnapshot: snapshot,
    serializeSnapshot: (value) => effBytes(value.document, value.opaqueRanges),
    getParser: () => effParser,
    comparableSnapshot: (value) => {
        const data = { ...value };
        delete data.warnings;
        return data;
    },
});

export const buildCanonicalEffJsonSnapshot = layer.buildJson;
export const createCanonicalEffJsonSnapshot = layer.createJson;
export const loadCanonicalEffJsonSnapshot = layer.loadJson;
