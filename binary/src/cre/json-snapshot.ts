/** The stable creature JSON envelope; Rust constructs and encodes its records. */

import { creCanonicalSnapshotSchemaPermissive, type CreCanonicalSnapshot } from "./canonical-schemas";
import { creDocument, creBytes } from "./core";
import type { ParseResult } from "../types";
import { creParser } from "./index";
import { createIeJsonSnapshot } from "../ie-common/json-snapshot";

const layer = createIeJsonSnapshot<CreCanonicalSnapshot>({
    formatLabel: "CRE",
    snapshotSchemaPermissive: creCanonicalSnapshotSchemaPermissive,
    createSnapshot: (result: ParseResult): CreCanonicalSnapshot => ({
        schemaVersion: 1,
        format: "cre",
        formatName: result.formatName,
        document: creDocument(result),
        ...(result.opaqueRanges?.length ? { opaqueRanges: result.opaqueRanges } : {}),
        ...(result.warnings ? { warnings: result.warnings } : {}),
    }),
    serializeSnapshot: (snapshot) => creBytes(snapshot.document),
    getParser: () => creParser,
});

export const buildCanonicalCreJsonSnapshot = layer.buildJson;
export const createCanonicalCreJsonSnapshot = layer.createJson;
export const loadCanonicalCreJsonSnapshot = layer.loadJson;
