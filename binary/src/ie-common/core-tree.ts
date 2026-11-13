/** Display projections over records located by the format core. */
import { fieldLabel, type StructPresentation } from "../spec/presentation";
import type { StructSpec } from "../spec/types";
import type { ParseResult } from "../types";
import type { CoreDoc } from "../core/wasm";
import type { Diagnostic, Layout } from "../core/boundary";

export interface IeRecordRun {
    readonly offset: number;
    readonly count: number;
}

export interface IeCoreTree {
    readonly groups: Readonly<Record<string, string>>;
    /** Sections whose display group is the record itself, rather than a list of records. */
    readonly singleRecords: ReadonlySet<string>;
    /** Lists of scalar records, displayed as fields directly below their section group. */
    readonly scalarRecords?: ReadonlySet<string>;
    buildSections(data: Uint8Array, sections: Readonly<Record<string, IeRecordRun | undefined>>): ParseResult;
    fieldKey(section: string, label: string): string | undefined;
    fieldLabel(section: string, key: string): string | undefined;
}

/** One projection path for parser calls and editor documents, including unreadable-section locks. */
export function projectCoreTree(
    doc: CoreDoc,
    tree: IeCoreTree,
    diagnostics: readonly Diagnostic[],
    initial?: { bytes: Uint8Array; layout: Layout },
): ParseResult {
    const { sections } = initial?.layout ?? doc.layout();
    const runs = Object.fromEntries(
        sections.map((section) => [
            section.name,
            section.state === "readable" ? { offset: section.offset, count: section.count } : undefined,
        ]),
    );
    const result = tree.buildSections(initial?.bytes ?? doc.bytes(), runs);
    const messages = (severity: Diagnostic["severity"]) =>
        diagnostics.filter((d) => d.severity === severity).map((d) => d.message);
    const warnings = messages("warning");
    const errors = messages("error");
    const unreadable = sections.filter((section) => section.state === "unreadable").map((section) => section.name);
    if (warnings.length) result.warnings = warnings;
    if (errors.length) result.errors = errors;
    if (unreadable.length) {
        result.unreadableSections = unreadable;
        const locked = new Set(unreadable.map((section) => tree.groups[section]));
        const mark = (group: ParseResult["root"]): void => {
            if (locked.has(group.name)) group.editingLocked = true;
            for (const child of group.fields) if ("fields" in child) mark(child);
        };
        mark(result.root);
    }
    return result;
}

/** Label and key maps use the same presentation rule as the display walker. */
export function labelTable<T>(spec: StructSpec<T>, presentation: StructPresentation<T>) {
    const byLabel = new Map<string, string>();
    const byKey = new Map<string, string>();
    for (const key of Object.keys(spec) as (keyof T & string)[]) {
        const label = fieldLabel(presentation, key);
        byLabel.set(label, key);
        byKey.set(key, label);
    }
    return { byLabel, byKey };
}
