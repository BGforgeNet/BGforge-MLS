/**
 * The committed ITM spec export (`crates/formats-ie/spec/itm.json`) is what the exporter produces from the current
 * spec, its hash covers its body, and its layout matches IESDP's ITM v1 offsets. The hand-written topology beside it
 * names only fields the export has, so a renamed spec field fails here rather than in the Rust build.
 */

import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { u8 } from "typed-binary";
import { describe, expect, it } from "vitest";
import { arraySpec } from "../src/spec/types";
import { CORE_API_PATH, renderCoreApi } from "./tools/core-api";
import {
    ARE_EXPORT_PATH,
    CRE_EXPORT_PATH,
    ITM_EXPORT_PATH,
    RESOURCE_TYPES_EXPORT_PATH,
    STO_EXPORT_PATH,
    type ResourceTypesExport,
    areExport,
    creExport,
    stoExport,
    exportStruct,
    itmExport,
    renderExport,
    resourceTypesExport,
} from "./tools/spec-export";

const committed = fs.readFileSync(ITM_EXPORT_PATH, "utf8");

interface ExportedField {
    readonly name: string;
    readonly offset: number;
    readonly size: number;
    readonly codec?: string;
    readonly derivedFrom?: Readonly<Record<string, string>>;
    readonly parts?: readonly unknown[];
}

interface Exported {
    readonly hash: string;
    readonly structs: Readonly<Record<string, { readonly size: number; readonly fields: readonly ExportedField[] }>>;
}

interface Topology {
    readonly header: string;
    readonly signatureField: string;
    readonly versionField: string;
    readonly sections: readonly {
        readonly name: string;
        readonly struct: string;
        readonly offsetField: string;
        readonly countField?: string;
        readonly extent?: string;
    }[];
    readonly effectRanges: readonly {
        readonly owner: string;
        readonly indexField: string;
        readonly countField: string;
    }[];
}

const exported = JSON.parse(committed) as Exported;
const topology = JSON.parse(
    fs.readFileSync(path.join(path.dirname(ITM_EXPORT_PATH), "itm.topology.json"), "utf8"),
) as Topology;

function field(struct: string, name: string): ExportedField {
    const found = exported.structs[struct]?.fields.find((f) => f.name === name);
    if (!found) throw new Error(`${struct}.${name} is not in the export`);
    return found;
}

describe("ITM spec export", () => {
    it("is what the exporter produces from the current spec (run `pnpm spec-export` after a spec change)", () => {
        expect(committed).toBe(renderExport(itmExport()));
    });

    it("carries the sha256 of its text without the hash line", () => {
        const lines = committed.split("\n");
        const body = [lines[0], ...lines.slice(2)].join("\n");
        expect(lines[1]).toBe(`    "hash": "${exported.hash}",`);
        expect(createHash("sha256").update(body).digest("hex")).toBe(exported.hash);
    });

    it("lays the structs out at IESDP's ITM v1 offsets", () => {
        expect(field("header", "price").offset).toBe(0x34);
        expect(field("header", "enchantment").offset).toBe(0x60);
        expect(field("header", "extendedHeadersOffset").offset).toBe(0x64);
        expect(field("header", "extendedHeadersCount").offset).toBe(0x68);
        expect(field("header", "featureBlocksOffset").offset).toBe(0x6a);
        expect(exported.structs["header"]?.size).toBe(0x72);
        expect(exported.structs["ability"]?.size).toBe(0x38);
        expect(exported.structs["effect"]?.size).toBe(0x30);
    });
});

describe("ITM topology", () => {
    it("names the header fields holding the signature and the version, at the file's first eight bytes", () => {
        const preamble = [
            field(topology.header, topology.signatureField),
            field(topology.header, topology.versionField),
        ];
        expect(preamble.map((f) => [f.offset, f.size])).toEqual([
            [0, 4],
            [4, 4],
        ]);
    });

    it("binds every section's offset and count to an unsigned header field", () => {
        const bound = topology.sections.flatMap((s) => [s.offsetField, ...(s.countField ? [s.countField] : [])]);
        expect(bound.map((name) => field(topology.header, name).codec)).toEqual(["uint32", "uint16", "uint32"]);
    });

    it("names a struct the export has for every section and effect-range owner", () => {
        const names = [...topology.sections.map((s) => s.struct), ...topology.effectRanges.map((r) => r.owner)];
        expect(names.filter((name) => !exported.structs[name])).toEqual([]);
        for (const range of topology.effectRanges) {
            expect(field(range.owner, range.indexField).codec).toBe("uint16");
            expect(field(range.owner, range.countField).codec).toBe("uint16");
        }
    });

    it("has a section for every section or array a derived header field is computed from", () => {
        const sources = exported.structs[topology.header]?.fields.flatMap((f) => Object.values(f.derivedFrom ?? {}));
        expect(sources).toEqual(["abilities", "abilities", "effects"]);
        const sections = new Set(topology.sections.map((s) => s.name));
        expect(sources?.filter((name) => !sections.has(name))).toEqual([]);
    });
});

describe("CRE spec export", () => {
    const creText = fs.readFileSync(CRE_EXPORT_PATH, "utf8");
    // Parsed JSON is `any`; the shape is the exporter's own, checked by the freshness test below.
    const cre = JSON.parse(creText) as Exported & {
        readonly itemSlots: { readonly count: number; readonly refCount: number; readonly labels: readonly string[] };
    };
    const creField = (struct: string, name: string) => {
        const found = cre.structs[struct]?.fields.find((f) => f.name === name);
        if (!found) throw new Error(`${struct}.${name} is not in the CRE export`);
        return found;
    };

    it("is what the exporter produces from the current spec (run `pnpm spec-export` after a spec change)", () => {
        expect(creText).toBe(renderExport(creExport()));
    });

    it("lays the structs out at IESDP's CRE v1.0 offsets", () => {
        expect(creField("header", "effStructureVersion").offset).toBe(0x33);
        expect(creField("header", "itemSlotsOffset").offset).toBe(0x2b8);
        expect(creField("header", "itemsOffset").offset).toBe(0x2bc);
        expect(creField("header", "itemsCount").offset).toBe(0x2c0);
        expect(creField("header", "effectsOffset").offset).toBe(0x2c4);
        expect(cre.structs["header"]?.size).toBe(0x2d4);
        expect(cre.structs["effectV1"]?.size).toBe(0x30);
        expect(cre.structs["effectV2"]?.size).toBe(0x108);
        expect(cre.structs["item"]?.size).toBe(0x14);
    });

    it("exports a packed proficiency byte as one slot carrying its two parts", () => {
        const slot = creField("header", "proficiency6");
        expect([slot.offset, slot.size, slot.parts?.length]).toEqual([0x73, 1, 2]);
    });

    it("carries the item-slot block's size, item-index slots and labels", () => {
        expect([cre.itemSlots.count, cre.itemSlots.refCount, cre.itemSlots.labels[9]]).toEqual([40, 38, "Weapon 1"]);
    });
});

describe("ARE and STO spec exports", () => {
    const sizes = (text: string) =>
        Object.fromEntries(Object.entries((JSON.parse(text) as Exported).structs).map(([name, s]) => [name, s.size]));

    it("are what the exporter produces from the current specs (run `pnpm spec-export` after a spec change)", () => {
        expect(fs.readFileSync(ARE_EXPORT_PATH, "utf8")).toBe(renderExport(areExport()));
        expect(fs.readFileSync(STO_EXPORT_PATH, "utf8")).toBe(renderExport(stoExport()));
    });

    it("have IESDP's record sizes", () => {
        expect(sizes(fs.readFileSync(ARE_EXPORT_PATH, "utf8"))).toEqual({ header: 0x11c, container: 0xc0, item: 0x14 });
        expect(sizes(fs.readFileSync(STO_EXPORT_PATH, "utf8"))).toEqual({
            header: 0x9c,
            item: 0x1c,
            drink: 0x14,
            cure: 0x0c,
        });
    });
});

describe("generated core API", () => {
    const specDir = path.dirname(ITM_EXPORT_PATH);
    const source = (format: string) => ({
        exportText: fs.readFileSync(path.join(specDir, `${format}.json`), "utf8"),
        topologyText: fs.readFileSync(path.join(specDir, `${format}.topology.json`), "utf8"),
    });
    const api = renderCoreApi({ itm: source("itm"), cre: source("cre"), are: source("are"), sto: source("sto") });

    it("is what the generator renders from the committed exports (run `pnpm spec-export` after a change)", () => {
        expect(fs.readFileSync(CORE_API_PATH, "utf8")).toBe(api);
    });

    it("offers a setter for a data field and none for a derived, reserved or identity one", () => {
        expect(api).toContain("set price(value: number)");
        expect(api).toContain("set attackType(value: AbilityAttackType)");
        expect(api).toContain("set item(value: Resref)");
        for (const name of [
            "extendedHeadersOffset",
            "featureBlocksIndex",
            "signature",
            "itemsCount",
            "firstItemIndex",
        ]) {
            expect(api).toContain(`get ${name}()`);
            expect(api).not.toContain(`set ${name}(`);
        }
    });
});

describe("resource-type export", () => {
    const committedTypes = fs.readFileSync(RESOURCE_TYPES_EXPORT_PATH, "utf8");

    it("is what the exporter produces from the current table (run `pnpm spec-export` after a change)", () => {
        expect(committedTypes).toBe(renderExport(resourceTypesExport()));
    });

    it("carries IESDP's codes for the formats the core reads", () => {
        const { types } = JSON.parse(committedTypes) as ResourceTypesExport;
        const code = (ext: string) => types.find((t) => t.ext === ext)?.code;
        expect([code("itm"), code("cre"), code("tis"), code("2da")]).toEqual([0x3ed, 0x3f1, 0x3eb, 0x3f4]);
    });
});

describe("spec export refuses what it cannot carry", () => {
    it("refuses a count computed by a function", () => {
        const spec = { values: arraySpec({ element: { codec: u8 }, count: { fromCtx: () => 3 } }) };
        expect(() => exportStruct("s", spec)).toThrow("s.values: only fixed array counts can be exported, got fromCtx");
    });

    it("refuses a function value inside a data key", () => {
        // The cast plants what the enum type forbids: a value only a spec built at runtime could carry.
        const spec = { kind: { codec: u8, enum: { 0: "none", 1: (() => "x") as unknown as string } } };
        expect(() => exportStruct("s", spec)).toThrow(
            "s.kind.enum.1: a function value is not data and cannot be exported",
        );
    });

    it("refuses a declaration key it has not classified", () => {
        // A bit range belongs to a packed part; on a field that owns its bytes nothing reads it.
        const spec = { part: { codec: u8, bitRange: [0, 4] as const } };
        expect(() => exportStruct("s", spec)).toThrow(
            's.part: declaration key "bitRange" is not classified by the spec export (data or display-only)',
        );
    });
});
