/**
 * Renders the typed API mod scripts use (`crates/core-node/ts/generated.ts`) from the spec exports and their
 * topologies: a class per record with a getter per field and a setter per field the core lets a script set, closed
 * enums as literal unions, the document classes (`Item`, `Creature`, `Area`, `Store`) with their records and
 * operations, and a `Game` whose `open` hands the exports' hashes to the addon, which refuses to bind tables built
 * from different exports. One source for the Rust tables and these types.
 */

import path from "node:path";

export const CORE_API_PATH = path.resolve(import.meta.dirname, "../../../crates/core-node/ts/generated.ts");

interface ExportedField {
    readonly name: string;
    readonly kind?: "chars" | "array" | "scalar";
    readonly role?: string;
    readonly enum?: Readonly<Record<string, unknown>>;
    readonly enumOpen?: boolean;
    readonly ref?: { readonly kind: string };
}

interface Exported {
    readonly hash: string;
    readonly structs: Readonly<Record<string, { readonly fields: readonly ExportedField[] }>>;
}

interface Topology {
    readonly header: string;
    readonly signatureField: string;
    readonly versionField: string;
}

/** One format's export and topology, as their files' text. */
export interface FormatSource {
    readonly exportText: string;
    readonly topologyText: string;
}

export interface CoreApiSources {
    readonly itm: FormatSource;
    readonly cre: FormatSource;
    readonly are: FormatSource;
    readonly sto: FormatSource;
}

/** Members every record class declares; a field of the same name would shadow one. */
const RESERVED_MEMBERS = new Set(["core", "handle", "record", "index"]);

const pascal = (name: string) => name.charAt(0).toUpperCase() + name.slice(1);

function fieldType(className: string, field: ExportedField, unions: string[]): string {
    if (field.kind === "chars") return field.ref ? "Resref" : "string";
    if (field.kind === "array") return "number[]";
    if (field.enum !== undefined && field.enumOpen !== true) {
        const name = `${className}${pascal(field.name)}`;
        const keys = Object.keys(field.enum)
            .map(Number)
            .sort((a, b) => a - b);
        unions.push(`export type ${name} = ${keys.join(" | ")};`);
        return name;
    }
    return "number";
}

function accessors(className: string, field: ExportedField, settable: boolean, unions: string[]): string {
    if (RESERVED_MEMBERS.has(field.name)) {
        throw new Error(`${className}.${field.name} would shadow a member of the generated class`);
    }
    const native = field.kind === "chars" ? "Text" : field.kind === "array" ? "Ints" : "Int";
    const type = fieldType(className, field, unions);
    const read = type === "Resref" || type === "string" || type === "number[]" ? type : "number";
    const args = `this.handle, this.record, this.index, "${field.name}"`;
    const lines = [`    get ${field.name}(): ${read} {`, `        return this.core.get${native}(${args});`, "    }"];
    if (settable) {
        lines.push(
            `    set ${field.name}(value: ${type}) {`,
            `        this.core.set${native}(${args}, value);`,
            "    }",
        );
    }
    return lines.join("\n");
}

/** A class with a getter (and where settable a setter) per field of a struct, over the shared record base. */
function recordClass(
    className: string,
    fields: readonly ExportedField[],
    identity: ReadonlySet<string>,
    unions: string[],
    base: string,
    extra = "",
): string {
    const members = fields.map((f) =>
        accessors(className, f, (f.role ?? null) === null && !identity.has(f.name), unions),
    );
    return [`export class ${className} extends ${base} {`, members.join("\n\n"), extra, "}"].join("\n");
}

function structFields(exported: Exported, struct: string): readonly ExportedField[] {
    const found = exported.structs[struct];
    if (!found) throw new Error(`the export has no ${struct} struct`);
    return found.fields;
}

/** The records of one kind of a document, as instances of a record class. */
const list = (method: string, kind: number, className: string) => `
    get ${method}(): ${className}[] {
        return Array.from({ length: this.core.count(this.handle, ${kind}) }, (_, i) => new ${className}(this.core, this.handle, ${kind}, i));
    }`;

const DOCUMENT_MEMBERS = `
    validate(): Finding[] {
        return this.core.validate(this.handle);
    }

    /** Stages the document if it changed since it was opened; returns whether it did. */
    commit(): boolean {
        return this.core.commit(this.handle);
    }

    close(): void {
        this.core.close(this.handle);
    }`;

const ITEM_MEMBERS = `${list("abilities", 1, "Ability")}
${list("effects", 2, "Effect")}

    removeAbility(index: number): void {
        this.core.removeAbility(this.handle, index);
    }

    removeEffect(index: number): void {
        this.core.removeEffect(this.handle, index);
    }

    /** Adds a zeroed effect at the end of the ability's range, or of the equipping effects without one. */
    addEffect(ability?: Ability): Effect {
        return new Effect(this.core, this.handle, 2, this.core.addEffect(this.handle, ability?.index));
    }
${DOCUMENT_MEMBERS}`;

const CREATURE_MEMBERS = `${list("knownSpells", 1, "CreKnownSpell")}
${list("spellMemInfo", 2, "CreSpellMemInfo")}
${list("memorizedSpells", 3, "CreMemorizedSpell")}
${list("items", 5, "CreItem")}

    /** Effects in the creature's own record version (header byte \`effStructureVersion\`). */
    get effects(): (CreEffectV1 | CreEffectV2)[] {
        const v2 = this.effStructureVersion === 1;
        return Array.from({ length: this.core.count(this.handle, 4) }, (_, i) =>
            v2 ? new CreEffectV2(this.core, this.handle, 4, i) : new CreEffectV1(this.core, this.handle, 4, i),
        );
    }

    /** Item slot \`slot\`: an item-table index, -1 when empty; the last two are the selected weapon and its ability. */
    slot(slot: number): number {
        return this.core.creSlot(this.handle, slot);
    }

    setSlot(slot: number, value: number): void {
        this.core.creSetSlot(this.handle, slot, value);
    }

    /** Removes an item and relinks the slots, as WeiDU's \`DELETE_CRE_ITEM\` does for one match. */
    removeItem(index: number): void {
        this.core.creRemoveItem(this.handle, index);
    }

    /** Adds an item as WeiDU's \`ADD_CRE_ITEM\` does; returns its index in the item table. */
    addItem(resref: Resref, options: CreItemPlacement): number {
        return this.core.creAddItem(this.handle, placement(resref, options));
    }

    /** Replaces the item in the first occupied slot of \`options.slots\` as WeiDU's \`REPLACE_CRE_ITEM\` does, or adds. */
    replaceItem(resref: Resref, options: CreItemPlacement): number {
        return this.core.creReplaceItem(this.handle, placement(resref, options));
    }
${DOCUMENT_MEMBERS}`;

const AREA_MEMBERS = `${list("containers", 1, "AreaContainer")}
${list("items", 2, "AreaItem")}

    /** Container \`index\`'s range of the item table, as [first, count]. */
    containerItems(index: number): [number, number] {
        const [first, count] = this.core.containerItems(this.handle, index);
        return [first ?? 0, count ?? 0];
    }

    /** Removes item \`index\` of the item table and relinks the containers, as WeiDU's \`DELETE_AREA_ITEM\` does. */
    removeItem(index: number): void {
        this.core.removeItem(this.handle, index);
    }
${DOCUMENT_MEMBERS}`;

const STORE_MEMBERS = `${list("items", 1, "StoreItem")}

    /** Removes item for sale \`index\`, as WeiDU's \`DELETE_STORE_ITEM\` does. */
    removeItem(index: number): void {
        this.core.removeItem(this.handle, index);
    }
${DOCUMENT_MEMBERS}`;

const GAME = `
/** Where an added or replacing creature item goes, as WeiDU's \`ADD_CRE_ITEM\` takes it. */
export interface CreItemPlacement {
    /** Candidate slots, the first empty one taken (or the first, its item moved to the inventory). */
    readonly slots: readonly number[];
    readonly charges?: readonly [number, number, number];
    readonly flags?: number;
    /** Into a weapon slot, make it the selected weapon. */
    readonly equip?: boolean;
    /** With \`equip\`, move the shield to the inventory first. */
    readonly twoHanded?: boolean;
}

function placement(resref: Resref, options: CreItemPlacement): NativeItemPlacement {
    return {
        resref,
        charges: options.charges ?? [0, 0, 0],
        flags: options.flags ?? 0,
        slots: options.slots,
        equip: options.equip ?? false,
        twoHanded: options.twoHanded ?? false,
    };
}

/** An install opened for a mod: its resources and documents, and the component's staged writes. */
export class Game {
    readonly native: NativeCore;

    private constructor(native: NativeCore) {
        this.native = native;
    }

    /** Opens the install; throws when the addon was built from other spec exports than these types. */
    static open(gameDir: string): Game {
        return new Game(loadAddon().Core.open(gameDir, SCHEMA_HASH));
    }

    /** The readable resources of a type, by upper-case resref, sorted. */
    names(ext: string): string[] {
        return this.native.list(ext);
    }

    /** Whether a resource can be read, as WeiDU's \`FILE_EXISTS_IN_GAME\` answers. */
    exists(resref: string, ext: string): boolean {
        return this.native.exists(resref, ext);
    }

    read(resref: string, ext: string): Uint8Array {
        return this.native.read(resref, ext);
    }

    /** The readable items' resrefs, sorted. */
    itemNames(): string[] {
        return this.native.list("itm");
    }

    /** Opens one item; close it when done. */
    item(resref: string): Item {
        return new Item(this.native, this.native.openDoc(resref, "itm"), 0, 0);
    }

    /** Every readable item in resref order, each closed once the loop moves past it. */
    *items(): Generator<Item> {
        for (const resref of this.itemNames()) {
            const item = this.item(resref);
            try {
                yield item;
            } finally {
                item.close();
            }
        }
    }

    creature(resref: string): Creature {
        return new Creature(this.native, this.native.openDoc(resref, "cre"), 0, 0);
    }

    area(resref: string): Area {
        return new Area(this.native, this.native.openDoc(resref, "are"), 0, 0);
    }

    store(resref: string): Store {
        return new Store(this.native, this.native.openDoc(resref, "sto"), 0, 0);
    }

    /** Appends a string to \`dialog.tlk\` (an identical existing one is reused, as WeiDU's \`SAY\`); returns the strref. */
    tlkAppend(text: string): number {
        return this.native.tlkAppend(Buffer.from(text, "utf8"));
    }

    /** Removes a resource's \`chitin.key\` entries, as WeiDU's \`DISABLE_FROM_KEY\`; the KEY is written only when one goes. */
    keyDisable(resref: string, ext: string): number {
        return this.native.keyDisable(resref, ext);
    }

    /** Stages a resource's new bytes from a text pass the host runs (DLG, BCS). */
    stageBytes(resref: string, ext: string, bytes: Uint8Array): void {
        this.native.stageBytes(resref, ext, bytes);
    }
}
`;

/** The TypeScript module for the four formats' exports and topologies. */
export function renderCoreApi(sources: CoreApiSources): string {
    const parsed = Object.fromEntries(
        Object.entries(sources).map(([format, source]) => [
            format,
            {
                exported: JSON.parse(source.exportText) as Exported,
                topology: JSON.parse(source.topologyText) as Topology,
            },
        ]),
    ) as Record<keyof CoreApiSources, { exported: Exported; topology: Topology }>;
    const unions: string[] = [];
    const classes: string[] = [];
    const add = (format: keyof CoreApiSources, struct: string, className: string, base: string, extra = "") => {
        const { exported, topology } = parsed[format];
        const identity = new Set([topology.signatureField, topology.versionField]);
        classes.push(recordClass(className, structFields(exported, struct), identity, unions, base, extra));
    };
    add("itm", parsed.itm.topology.header, "Item", "DocRecord", ITEM_MEMBERS);
    add("itm", "ability", "Ability", "DocRecord");
    add("itm", "effect", "Effect", "DocRecord");
    add("cre", parsed.cre.topology.header, "Creature", "DocRecord", CREATURE_MEMBERS);
    add("cre", "knownSpell", "CreKnownSpell", "DocRecord");
    add("cre", "spellMemInfo", "CreSpellMemInfo", "DocRecord");
    add("cre", "memorizedSpell", "CreMemorizedSpell", "DocRecord");
    add("cre", "effectV1", "CreEffectV1", "DocRecord");
    add("cre", "effectV2", "CreEffectV2", "DocRecord");
    add("cre", "item", "CreItem", "DocRecord");
    add("are", parsed.are.topology.header, "Area", "DocRecord", AREA_MEMBERS);
    add("are", "container", "AreaContainer", "DocRecord");
    add("are", "item", "AreaItem", "DocRecord");
    add("sto", parsed.sto.topology.header, "Store", "DocRecord", STORE_MEMBERS);
    add("sto", "item", "StoreItem", "DocRecord");
    const hash = (["itm", "cre", "are", "sto"] as const).map((f) => `${f}:${parsed[f].exported.hash}`).join(",");
    return `// Auto-generated from crates/formats-ie/spec/{itm,cre,are,sto}.json by \`pnpm spec-export\`. Do not hand-edit.
import { type Finding, type NativeCore, type NativeItemPlacement, loadAddon } from "./addon.ts";

export type { Finding, Refusal } from "./addon.ts";

/** The spec exports these types were generated from; the addon refuses to bind tables built from others. */
export const SCHEMA_HASH = "${hash}";

/** A resource reference: up to 8 printable ASCII characters without spaces. */
export type Resref = string;

${[...new Set(unions)].join("\n")}

/** One record of an open document: \`record\` is its kind in the document's format, \`index\` its position. */
export class DocRecord {
    protected readonly core: NativeCore;
    protected readonly handle: number;
    protected readonly record: number;
    readonly index: number;

    constructor(core: NativeCore, handle: number, record: number, index: number) {
        this.core = core;
        this.handle = handle;
        this.record = record;
        this.index = index;
    }
}

${classes.join("\n\n")}
${GAME}`;
}
