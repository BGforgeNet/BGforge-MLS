/**
 * A document the format core holds, as the editor sees it: the display tree rebuilt from the core's bytes and
 * layout, and the two directions between a core address (section, record, field) and a model node.
 *
 * The core addresses a field by its spec key; the display tree names it by the label the spec's presentation
 * gives that key. The format's tree binding maps one to the other through that same labelling rule.
 */
import {
    itmTree,
    splTree,
    type IeAbilityEffectsSection,
    type IeAbilityEffectsTree,
    type ParseResult,
} from "@bgforge/binary";
import type { CoreDoc, Diagnostic as CoreDiagnostic, DiagnosticPath, FormatInfo } from "@bgforge/binary/core";
import type { FlatNode, Model } from "./model";
import type { NodeId, Diagnostic } from "./types";

/**
 * The per-format switch: the formats the editor shows from the core, by format id. A format the core serves but
 * this table lacks still opens through its TypeScript parser.
 */
const CORE_TREES: Readonly<Record<string, IeAbilityEffectsTree>> = { itm: itmTree, spl: splTree };

export function coreTreeFor(formatId: string): IeAbilityEffectsTree | undefined {
    return CORE_TREES[formatId];
}

/** A snapshot would drop unreadable records. Shared by the export guard and the toolbar state. */
export function snapshotDisabledReason(result: ParseResult): string | undefined {
    const unreadable = result.unreadableSections;
    return unreadable?.length
        ? `No JSON snapshot: the ${unreadable.join(", ").toLowerCase()} could not be read`
        : undefined;
}

/** Effect additions rebuild the core document's layout, which requires every section to be readable. */
export function effectAddDisabledReason(result: ParseResult): string | undefined {
    if (!coreTreeFor(result.format)) return undefined;
    const section = result.unreadableSections?.[0];
    return section === undefined
        ? undefined
        : `${section.charAt(0).toUpperCase()}${section.slice(1)} could not be read, so the file cannot be re-laid out`;
}

export interface CoreState {
    readonly doc: CoreDoc;
    readonly tree: IeAbilityEffectsTree;
    /** The topology name of each section, by section id. */
    readonly sections: readonly IeAbilityEffectsSection[];
    /** What the last mutating request was refused, reported by validate until the next mutating request. */
    refusals: Diagnostic[];
}

export function createCoreState(doc: CoreDoc, tree: IeAbilityEffectsTree, format: FormatInfo): CoreState {
    const sections = format.sections.map(({ name }) => {
        if (!(name in tree.groups)) {
            throw new Error(`The format core's ${format.id} has a section "${name}" the editor does not display`);
        }
        // Narrowed by the membership check above: the tree displays exactly the sections it names a group for.
        return name as IeAbilityEffectsSection;
    });
    return { doc, tree, sections, refusals: [] };
}

/** The id of the section with topology name `name`. */
export function sectionId(core: CoreState, name: IeAbilityEffectsSection): number {
    const id = core.sections.indexOf(name);
    if (id === -1) throw new Error(`The format core's document has no ${name} section`);
    return id;
}

/** The section a top-level display group shows; undefined for any other group. */
export function sectionOfGroup(core: CoreState, groupName: string): IeAbilityEffectsSection | undefined {
    return core.sections.find((section) => core.tree.groups[section] === groupName);
}

/**
 * The display tree over the core's working bytes. `diagnostics` are the findings of the read that produced them
 * (an open or a byte replacement), carried as the parse result's warnings and errors by severity.
 */
export function coreParseResult(core: CoreState, diagnostics: readonly CoreDiagnostic[]): ParseResult {
    const { sections } = core.doc.layout();
    const run = (name: IeAbilityEffectsSection) => {
        const section = sections[sectionId(core, name)];
        return section?.state === "readable" ? { offset: section.offset, count: section.count } : undefined;
    };
    const result = core.tree.build(core.doc.bytes(), run("abilities"), run("effects"));
    const messages = (severity: CoreDiagnostic["severity"]) =>
        diagnostics.filter((d) => d.severity === severity).map((d) => d.message);
    const warnings = messages("warning");
    const errors = messages("error");
    const unreadableSections = sections
        .filter((section) => section.state === "unreadable")
        .map((section) => section.name);
    if (warnings.length > 0) result.warnings = warnings;
    if (errors.length > 0) result.errors = errors;
    if (unreadableSections.length > 0) {
        result.unreadableSections = unreadableSections;
        // Keep the section in the display tree, but lock its decoded prefix so the view marks the exact region
        // that cannot be safely edited. The core preserves those bytes for a later successful write.
        const lockedGroups = new Set(
            unreadableSections.map((section) => core.tree.groups[section as IeAbilityEffectsSection]),
        );
        const mark = (group: { name: string; fields: readonly unknown[]; editingLocked?: boolean }): void => {
            if (lockedGroups.has(group.name)) group.editingLocked = true;
            for (const child of group.fields) {
                if (typeof child === "object" && child !== null && "fields" in child) {
                    mark(child as { name: string; fields: readonly unknown[]; editingLocked?: boolean });
                }
            }
        };
        mark(result.root);
    }
    return result;
}

function childNodes(model: Model, parentId: NodeId | ""): FlatNode[] {
    return (model.childrenByParent.get(parentId) ?? []).map((i) => model.nodes[i]!);
}

/** The depth-0 group showing `section`. */
function sectionGroup(core: CoreState, model: Model, section: IeAbilityEffectsSection): FlatNode | undefined {
    return childNodes(model, "").find((n) => n.kind === "group" && n.name === core.tree.groups[section]);
}

function nodeById(model: Model, id: NodeId | undefined): FlatNode | undefined {
    const index = id === undefined ? undefined : model.byId.get(id);
    return index === undefined ? undefined : model.nodes[index];
}

/** The node's chain of ancestors and itself, outermost first. */
function lineage(model: Model, node: FlatNode): FlatNode[] {
    const chain: FlatNode[] = [];
    for (let at: FlatNode | undefined = node; at !== undefined; at = nodeById(model, at.parentId)) chain.unshift(at);
    return chain;
}

/** Where a field node's value lives in the core: a record's field, or one element of an array field. */
export interface FieldAddress {
    readonly section: number;
    readonly index: number;
    readonly key: string;
    /** The element of an array field the node shows (a slot of a slots view). */
    readonly element?: number;
}

/**
 * The core address of a field node; undefined for a node the core does not address. A record's ordinal among
 * its section group's children is its index: the tree builds one entry per record, in record order.
 */
export function fieldAddress(core: CoreState, model: Model, node: FlatNode): FieldAddress | undefined {
    const [group, ...below] = lineage(model, node);
    const section = group === undefined ? undefined : sectionOfGroup(core, group.name);
    if (group === undefined || section === undefined) return undefined;
    // The header's group is its one record; every other section's records are entries under its group.
    const record = section === "header" ? group : below.shift();
    if (record === undefined) return undefined;
    const index = section === "header" ? 0 : childNodes(model, group.id).indexOf(record);
    // Below the record: the field, or an array field's group and the element node.
    const [field, element] = below;
    const key = field === undefined ? undefined : core.tree.fieldKey(section, field.name);
    if (field === undefined || key === undefined || below.length > 2) return undefined;
    const at = { section: sectionId(core, section), index, key };
    return element === undefined ? at : { ...at, element: childNodes(model, field.id).indexOf(element) };
}

/**
 * The node a core diagnostic path names: the field, else its record, else its section group; "" (file level) for
 * a path that is absent or names nothing the tree shows.
 */
export function nodeForPath(core: CoreState, model: Model, path: DiagnosticPath | undefined): NodeId {
    const name = path === undefined ? undefined : core.sections[path.section];
    const group = name === undefined ? undefined : sectionGroup(core, model, name);
    if (path === undefined || name === undefined || group === undefined) return "";
    const record = name === "header" ? group : childNodes(model, group.id)[path.index ?? -1];
    if (record === undefined) return group.id;
    const label = path.field === undefined ? undefined : core.tree.fieldLabel(name, path.field);
    const field = label === undefined ? undefined : childNodes(model, record.id).find((n) => n.name === label);
    return (field ?? record).id;
}

/** The core's diagnostics as editor diagnostics, each on the node its path names. */
export function coreDiagnostics(core: CoreState, model: Model, diagnostics: readonly CoreDiagnostic[]): Diagnostic[] {
    return diagnostics.map((d) => ({
        nodeId: nodeForPath(core, model, d.path),
        severity: d.severity,
        message: d.message,
    }));
}

/** The `WebAssembly` global's trap error, typed by the one member read. */
type WebAssemblyErrors = { readonly WebAssembly?: { readonly RuntimeError?: abstract new () => Error } };

/**
 * Whether `error` is a trap of the core module: an export that aborted. The instance is lost with every document
 * in it, so a trap is never answered like a refused request.
 */
export function isCoreTrap(error: unknown): boolean {
    // The cast types the one member read: the editor's lib carries no WebAssembly declarations.
    const runtimeError = (globalThis as unknown as WebAssemblyErrors).WebAssembly?.RuntimeError;
    return runtimeError !== undefined && error instanceof runtimeError;
}
