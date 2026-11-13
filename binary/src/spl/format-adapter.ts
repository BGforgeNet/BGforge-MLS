/** SPL presentation and compatibility operations over the Rust document boundary. */
import type { BinaryFormatAdapter } from "../format-adapter";
import type { Op } from "../core/boundary";
import type { CoreDoc } from "../core/wasm";
import type { ParseResult } from "../types";
import { abilityEffectsSemanticFieldKey } from "../ie-common/semantic-keys";
import { ABILITIES_SECTION, EFFECTS_SECTION } from "../ie-common/ability-effects-sections";
import { splDocument, splFromDocument } from "./core";
import {
    buildCanonicalSplJsonSnapshot,
    createCanonicalSplJsonSnapshot,
    loadCanonicalSplJsonSnapshot,
} from "./json-snapshot";
import { splCompiledPatternFields, splDomainRanges, splPresentationSchema } from "./presentation-schema";
import { splLayout } from "./layout-schema";

/** Field names read by the effect relationship overlay. */
export const SPL_FIELDS = {
    headerStart: "castingFeatureBlocksIndex",
    headerCount: "castingFeatureBlocksCount",
    abilityStart: "featureBlocksOffset",
    abilityCount: "featureBlocksCount",
} as const;

function section(path: readonly string[]): number | undefined {
    if (path.length !== 1) return undefined;
    if (path[0] === ABILITIES_SECTION) return 1;
    if (path[0] === EFFECTS_SECTION) return 2;
    return undefined;
}

function mutate(result: ParseResult, build: (doc: CoreDoc) => Op | undefined): Uint8Array | undefined {
    const doc = splFromDocument(splDocument(result));
    try {
        const op = build(doc);
        if (op === undefined || !doc.op(op).ok) return undefined;
        const written = doc.write();
        return written.ok ? written.value : undefined;
    } finally {
        doc.free();
    }
}

function listOp(
    result: ParseResult,
    path: readonly string[],
    op: "remove" | "duplicate",
    index: number,
): Uint8Array | undefined {
    const id = section(path);
    return id === undefined || index < 0 ? undefined : mutate(result, () => ({ op, section: id, index }));
}

export const splFormatAdapter: BinaryFormatAdapter = {
    formatId: "spl",
    presentationSchema: splPresentationSchema,
    compiledPatternFields: splCompiledPatternFields,
    domainRanges: splDomainRanges,
    layout: splLayout,
    documentCacheStrategy: "clear",
    crossRefRelationships: [
        {
            kind: "slice",
            ownerGroup: ABILITIES_SECTION,
            headerGroup: "SPL Header",
            targetGroup: EFFECTS_SECTION,
            sliceNoun: "Effect",
            fields: SPL_FIELDS,
            orphanInfo: true,
            overlapWarn: true,
        },
    ],
    buildJsonSnapshot: buildCanonicalSplJsonSnapshot,
    createJsonSnapshot: createCanonicalSplJsonSnapshot,
    loadJsonSnapshot: loadCanonicalSplJsonSnapshot,
    rebuildCanonicalDocument: splDocument,
    toSemanticFieldKey: (segments) => abilityEffectsSemanticFieldKey("spl", "SPL Header", segments),
    isRemovableEntry: (path) => path.length === 2 && section(path.slice(0, 1)) !== undefined,
    buildAddEntryBytes(result, path) {
        const id = section(path);
        return id === undefined
            ? undefined
            : mutate(result, () =>
                  id === 1 ? { op: "add", section: 1 } : { op: "addChild", ownerSection: 0, ownerIndex: 0, section: 2 },
              );
    },
    buildRemoveEntryBytes: (result, path, index) => listOp(result, path, "remove", index),
    buildDuplicateEntryBytes: (result, path, index) => listOp(result, path, "duplicate", index),
    buildMoveEntryBytes(result, path, index, direction) {
        const id = section(path);
        const to = index + (direction === "up" ? -1 : 1);
        return id === undefined || index < 0 || to < 0
            ? undefined
            : mutate(result, () => ({ op: "reorder", section: id, index, to }));
    },
    buildInsertEntryBytes(result, path, index, position) {
        const id = section(path);
        if (id === undefined || index < 0) return;
        return mutate(result, (doc) => {
            const layout = doc.layout();
            const rows = layout.sections[id];
            if (rows?.state !== "readable" || index >= rows.count) return;
            const at = index + (position === "after" ? 1 : 0);
            if (id === 1) return { op: "insert", section: 1, at };
            const owner = layout.effectRanges.find((r) => index >= r.start && index < r.start + r.count);
            return owner === undefined
                ? undefined
                : {
                      op: "insertChild",
                      ownerSection: owner.ownerSection,
                      ownerIndex: owner.ownerIndex,
                      section: 2,
                      at: at - owner.start,
                  };
        });
    },
    buildAddChildEntryBytes(result, path, index, childSection) {
        return section(path) !== 1 || index < 0 || childSection !== EFFECTS_SECTION
            ? undefined
            : mutate(result, () => ({ op: "addChild", ownerSection: 1, ownerIndex: index, section: 2 }));
    },
};
