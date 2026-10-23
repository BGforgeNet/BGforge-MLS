/**
 * Renders the typed ITM API mod scripts use (`crates/core-node/ts/generated.ts`) from the spec export and its
 * topology: an `Item`, `Ability` and `Effect` class with a getter per field and a setter per field the core lets a
 * script set, closed enums as literal unions, and a `Game` whose `open` hands the export's hash to the addon, which
 * refuses to bind tables generated from a different export. One source for the Rust tables and these types.
 */

import path from "node:path";

export const ITEM_API_PATH = path.resolve(import.meta.dirname, "../../../crates/core-node/ts/generated.ts");

interface ExportedField {
    readonly name: string;
    readonly kind?: "chars" | "array";
    readonly codec?: string;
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

/** Members every record class declares; a field of the same name would shadow one. */
const RESERVED_MEMBERS = new Set([
    "index",
    "abilities",
    "effects",
    "removeAbility",
    "removeEffect",
    "addEffect",
    "validate",
    "commit",
    "close",
]);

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

function accessors(className: string, record: number, field: ExportedField, settable: boolean, unions: string[]) {
    if (RESERVED_MEMBERS.has(field.name)) {
        throw new Error(`${className}.${field.name} would shadow a member of the generated class`);
    }
    const native = field.kind === "chars" ? "Text" : field.kind === "array" ? "Ints" : "Int";
    const type = fieldType(className, field, unions);
    const read = type === "Resref" || type === "string" || type === "number[]" ? type : "number";
    const args = `this.handle, ${record}, this.index, "${field.name}"`;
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

function recordClass(
    className: string,
    record: number,
    fields: readonly ExportedField[],
    identity: ReadonlySet<string>,
    unions: string[],
    extra: string,
): string {
    const members = fields.map((f) =>
        accessors(className, record, f, (f.role ?? null) === null && !identity.has(f.name), unions),
    );
    return [
        `export class ${className} {`,
        "    protected readonly core: NativeCore;",
        "    protected readonly handle: number;",
        "    readonly index: number;",
        "",
        "    constructor(core: NativeCore, handle: number, index: number) {",
        "        this.core = core;",
        "        this.handle = handle;",
        "        this.index = index;",
        "    }",
        "",
        members.join("\n\n"),
        extra,
        "}",
    ].join("\n");
}

const ITEM_MEMBERS = `
    /** Every ability, in file order. */
    get abilities(): Ability[] {
        return Array.from({ length: this.core.count(this.handle, 1) }, (_, i) => new Ability(this.core, this.handle, i));
    }

    /** The flat effect list: the equipping effects and every ability's, each owner's a range of it. */
    get effects(): Effect[] {
        return Array.from({ length: this.core.count(this.handle, 2) }, (_, i) => new Effect(this.core, this.handle, i));
    }

    removeAbility(index: number): void {
        this.core.removeAbility(this.handle, index);
    }

    removeEffect(index: number): void {
        this.core.removeEffect(this.handle, index);
    }

    /** Adds a zeroed effect at the end of the ability's range, or of the equipping effects without one. */
    addEffect(ability?: Ability): Effect {
        return new Effect(this.core, this.handle, this.core.addEffect(this.handle, ability?.index));
    }

    validate(): Finding[] {
        return this.core.validate(this.handle);
    }

    /** Stages the item if it changed since it was opened; returns whether it did. */
    commit(): boolean {
        return this.core.commit(this.handle);
    }

    close(): void {
        this.core.close(this.handle);
    }`;

/** The TypeScript module for an export (`itm.json` text) and its topology (`itm.topology.json` text). */
export function renderItemApi(exportText: string, topologyText: string): string {
    const exported = JSON.parse(exportText) as Exported;
    const topology = JSON.parse(topologyText) as Topology;
    const identity = new Set([topology.signatureField, topology.versionField]);
    const fields = (struct: string) => {
        const found = exported.structs[struct];
        if (!found) throw new Error(`the export has no ${struct} struct`);
        return found.fields;
    };
    const unions: string[] = [];
    const classes = [
        recordClass("Item", 0, fields(topology.header), identity, unions, `\n${ITEM_MEMBERS}`),
        recordClass("Ability", 1, fields("ability"), identity, unions, ""),
        recordClass("Effect", 2, fields("effect"), identity, unions, ""),
    ];
    return `// Auto-generated from crates/formats-ie/spec/itm.json by \`pnpm spec-export\`. Do not hand-edit.
import { type Finding, type NativeCore, loadAddon } from "./addon.ts";

export type { Finding, Refusal } from "./addon.ts";

/** The spec export these types were generated from; the addon refuses to bind tables built from another. */
export const SCHEMA_HASH = "${exported.hash}";

/** A resource reference: up to 8 printable ASCII characters without spaces. */
export type Resref = string;

${unions.join("\n")}

${classes.join("\n\n")}

/** An install opened for a mod: its items, and the component's staged writes. */
export class Game {
    readonly native: NativeCore;

    private constructor(native: NativeCore) {
        this.native = native;
    }

    /** Opens the install; throws when the addon was built from a different spec export than these types. */
    static open(gameDir: string): Game {
        return new Game(loadAddon().Core.open(gameDir, SCHEMA_HASH));
    }

    /** The readable items' resrefs, sorted. */
    itemNames(): string[] {
        return this.native.list("itm");
    }

    /** Opens one item; close it when done. */
    item(resref: string): Item {
        return new Item(this.native, this.native.openItm(resref), 0);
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
}
`;
}
