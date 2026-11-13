import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { SPL_EXPORT_PATH, renderExport, splExport } from "./tools/spec-export";

describe("SPL spec export and topology", () => {
    it("pins the export, its hash, and the header and ability effect ranges", () => {
        const text = fs.readFileSync(SPL_EXPORT_PATH, "utf8");
        expect(text).toBe(renderExport(splExport()));
        const lines = text.split("\n");
        const body = [lines[0], ...lines.slice(2)].join("\n");
        expect(lines[1]).toBe(`    "hash": "${createHash("sha256").update(body).digest("hex")}",`);
        const { structs } = splExport();
        expect(Object.values(structs).map((s) => s.size)).toEqual([0x72, 0x28, 0x30]);
        const field = (record: string, name: string) => structs[record]?.fields.find((f) => f.name === name);
        expect(field("header", "level")?.offset).toBe(0x34);
        const topology = {
            format: "spl",
            header: "header",
            signatureField: "signature",
            versionField: "version",
            sections: [
                {
                    name: "abilities",
                    struct: "ability",
                    offsetField: "extendedHeadersOffset",
                    countField: "extendedHeadersCount",
                },
                { name: "effects", struct: "effect", offsetField: "featureBlocksOffset", extent: "to-eof" },
            ],
            effectRanges: [
                { owner: "header", indexField: "castingFeatureBlocksIndex", countField: "castingFeatureBlocksCount" },
                { owner: "ability", indexField: "featureBlocksOffset", countField: "featureBlocksCount" },
            ],
        };
        expect(
            JSON.parse(fs.readFileSync(path.join(path.dirname(SPL_EXPORT_PATH), "spl.topology.json"), "utf8")),
        ).toEqual(topology);
        for (const section of topology.sections) {
            expect(structs[section.struct]).toBeDefined();
            expect(field("header", section.offsetField)?.codec).toBe("uint32");
            if (section.countField) expect(field("header", section.countField)?.codec).toBe("uint16");
        }
        for (const range of topology.effectRanges) {
            expect(field(range.owner, range.indexField)?.codec).toBe("uint16");
            expect(field(range.owner, range.countField)?.codec).toBe("uint16");
        }
    });
});
