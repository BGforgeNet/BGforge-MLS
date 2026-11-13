/** Temporary two-codec comparison, including every field and each available structure operation. */
import { createHash } from "node:crypto";
import type { Core, Op, Value } from "../../src/core/index";
import { fieldValue } from "../../src/ie-common/core-values";
import type { FieldSpec } from "../../src/spec/types";
import { creParser } from "../../src/cre/legacy";
import { rebuildCreCanonicalDocument } from "../../src/cre/canonical-reader";
import { creHeaderSpecAnnotated } from "../../src/cre/specs/header.overrides";
import { creKnownSpellSpecAnnotated } from "../../src/cre/specs/known-spell.overrides";
import { creSpellMemInfoSpecAnnotated } from "../../src/cre/specs/spell-mem-info.overrides";
import { creMemorizedSpellSpecAnnotated } from "../../src/cre/specs/memorized-spell.overrides";
import { creItemSpecAnnotated } from "../../src/cre/specs/item.overrides";
import { effectSpecAnnotated } from "../../src/ie-common/specs/effect.overrides";
import { effBodySpecAnnotated } from "../../src/eff/specs/body.overrides";
import { CRE_GROUP_LABELS } from "../../src/cre/types";
import {
    buildCreAddEntryBytes,
    buildCreDuplicateEntryBytes,
    buildCreInsertEntryBytes,
    buildCreMemorizeBytes,
    buildCreMoveEntryBytes,
    buildCreRemoveEntryBytes,
    buildCreRemoveOrphanMemorizedBytes,
} from "../../src/cre/entity-ops";

export const hash = (bytes: Uint8Array | string) => createHash("sha256").update(bytes).digest("hex");
export interface CreTally {
    files: number;
    tsOpened: number;
    coreOpened: number;
    fields: number;
    writes: number;
    ops: number;
    bothRefused: string[];
    coreOnly: { file: string; diagnostics: unknown }[];
    failures: string[];
}
export const emptyCreTally = (): CreTally => ({
    files: 0,
    tsOpened: 0,
    coreOpened: 0,
    fields: 0,
    writes: 0,
    ops: 0,
    bothRefused: [],
    coreOnly: [],
    failures: [],
});
export function creSummary(tally: CreTally): string {
    return JSON.stringify({ ...tally, failures: tally.failures.length, examples: tally.failures.slice(0, 5) });
}
function semanticValue(value: Value): Value {
    if (value.kind !== "chars") return value;
    const end = value.bytes.indexOf(0);
    return { kind: "chars", bytes: end === -1 ? value.bytes : value.bytes.slice(0, end) };
}
export function reference(bytes: Uint8Array) {
    const parsed = creParser.parse(bytes);
    if (parsed.errors?.length) return undefined;
    const doc = rebuildCreCanonicalDocument(parsed);
    const specs: readonly Readonly<Record<string, FieldSpec>>[] = [
        creHeaderSpecAnnotated,
        creKnownSpellSpecAnnotated,
        creSpellMemInfoSpecAnnotated,
        creMemorizedSpellSpecAnnotated,
        doc.effects.kind === "v1" ? effectSpecAnnotated : effBodySpecAnnotated,
        creItemSpecAnnotated,
    ];
    const rows: readonly (readonly Readonly<Record<string, unknown>>[])[] = [
        [doc.header],
        doc.knownSpells,
        doc.spellMemInfo,
        doc.memorizedSpells,
        doc.effects.records,
        doc.items,
    ];
    const values: { section: number; index: number; name: string; value: Value }[] = rows.flatMap((records, section) =>
        records.flatMap((row, index) =>
            Object.entries(specs[section]!).map(([name, field]) => ({
                section,
                index,
                name,
                value: semanticValue(fieldValue(field, row[name], "CRE")),
            })),
        ),
    );
    doc.itemSlots.forEach((value, index) =>
        values.push({ section: 6, index, name: "value", value: { kind: "int", value } }),
    );
    return { parsed, doc, specs, values, counts: [...rows.map((r) => r.length), doc.itemSlots.length] };
}

export function checkCre(core: Core, label: string, bytes: Uint8Array, tally: CreTally): void {
    tally.files++;
    const ref = reference(bytes);
    if (ref) tally.tsOpened++;
    const opened = core.open(bytes, "cre");
    if (!opened.ok) {
        if (ref) tally.failures.push(`${label}: core refused a TypeScript read: ${JSON.stringify(opened.diagnostics)}`);
        else tally.bothRefused.push(label);
        return;
    }
    tally.coreOpened++;
    const doc = opened.value;
    try {
        if (!ref) {
            tally.coreOnly.push({ file: label, diagnostics: doc.openDiagnostics });
            return;
        }
        for (const { section, index, name, value } of ref.values) {
            const actual = doc.get(section, index, name);
            if (JSON.stringify(actual) !== JSON.stringify(value))
                tally.failures.push(
                    `${label}: field ${section}/${index}/${name}: ${JSON.stringify(actual)} != ${JSON.stringify(value)}`,
                );
            tally.fields++;
        }
        const written = doc.write();
        const expectedWrite = creParser.serialize(ref.parsed);
        if (!written.ok || hash(written.value) !== hash(expectedWrite))
            tally.failures.push(`${label}: unchanged write differs`);
        else tally.writes++;
        const jobs: { name: string; op: Op; expected: () => Uint8Array | undefined }[] = [];
        const names = [
            CRE_GROUP_LABELS.header,
            CRE_GROUP_LABELS.knownSpells,
            CRE_GROUP_LABELS.spellMemInfo,
            CRE_GROUP_LABELS.memorizedSpells,
            CRE_GROUP_LABELS.effects,
            CRE_GROUP_LABELS.items,
        ];
        for (let section = 1; section <= 5; section++) {
            const path = [names[section]!];
            const count = ref.counts[section]!;
            if (section !== 3)
                jobs.push({
                    name: `${section}/add`,
                    op: { op: "add", section },
                    expected: () => buildCreAddEntryBytes(ref.parsed, path),
                });
            if (!count) continue;
            jobs.push(
                {
                    name: `${section}/remove`,
                    op: { op: "remove", section, index: 0 },
                    expected: () =>
                        section === 3 &&
                        !ref.doc.spellMemInfo.some((r) => r.firstMemorizedSpellIndex === 0 && r.memorizedSpellCount > 0)
                            ? buildCreRemoveOrphanMemorizedBytes(ref.parsed, 0)
                            : buildCreRemoveEntryBytes(ref.parsed, path, 0),
                },
                {
                    name: `${section}/duplicate`,
                    op: { op: "duplicate", section, index: 0 },
                    expected: () => buildCreDuplicateEntryBytes(ref.parsed, path, 0),
                },
            );
            for (const position of ["before", "after"] as const) {
                const at = position === "before" ? 0 : 1;
                const owner = ref.doc.spellMemInfo.findIndex(
                    (r) => r.firstMemorizedSpellIndex === 0 && r.memorizedSpellCount > 0,
                );
                const op: Op =
                    section === 3
                        ? { op: "insertChild", section, ownerSection: 2, ownerIndex: owner, at }
                        : { op: "insert", section, at };
                if (section !== 3 || owner !== -1)
                    jobs.push({
                        name: `${section}/insert-${position}`,
                        op,
                        expected: () => buildCreInsertEntryBytes(ref.parsed, path, 0, position),
                    });
            }
            if (count > 1)
                jobs.push({
                    name: `${section}/reorder`,
                    op: { op: "reorder", section, index: 0, to: 1 },
                    expected: () => buildCreMoveEntryBytes(ref.parsed, path, 0, "down"),
                });
        }
        if (ref.doc.spellMemInfo.length)
            jobs.push({
                name: "memorize",
                op: { op: "addChild", section: 3, ownerSection: 2, ownerIndex: 0 },
                expected: () => buildCreMemorizeBytes(ref.parsed, 0),
            });
        for (const job of jobs) {
            let expected: Uint8Array | undefined;
            try {
                expected = job.expected();
            } catch {
                expected = undefined;
            }
            const result = doc.op(job.op);
            if (!result.ok) {
                if (expected)
                    tally.failures.push(`${label}: ${job.name}: core refused: ${JSON.stringify(result.diagnostics)}`);
                continue;
            }
            const actual = doc.write();
            if (!expected || !actual.ok || hash(expected) !== hash(actual.value))
                tally.failures.push(`${label}: ${job.name}: ${expected ? "bytes differ" : "only core accepted"}`);
            else tally.ops++;
            const undone = doc.undo();
            if (!undone.ok) throw new Error(`${label}: undo failed`);
        }
    } finally {
        doc.free();
    }
}
