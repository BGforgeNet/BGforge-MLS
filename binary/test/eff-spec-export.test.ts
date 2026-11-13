import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { EFF_EXPORT_PATH, effExport, renderExport } from "./tools/spec-export";

describe("EFF spec export and topology", () => {
    it("pins the export, its hash, and the single v2 effect", () => {
        const text = fs.readFileSync(EFF_EXPORT_PATH, "utf8");
        expect(text).toBe(renderExport(effExport()));
        const lines = text.split("\n");
        const body = [lines[0], ...lines.slice(2)].join("\n");
        expect(lines[1]).toBe(`    "hash": "${createHash("sha256").update(body).digest("hex")}",`);
        const { structs } = effExport();
        expect(Object.values(structs).map((s) => s.size)).toEqual([8, 0x108]);
        expect(structs.body?.fields.find((f) => f.name === "opcode")?.offset).toBe(8);
        expect(
            JSON.parse(fs.readFileSync(path.join(path.dirname(EFF_EXPORT_PATH), "eff.topology.json"), "utf8")),
        ).toEqual({
            format: "eff",
            header: "header",
            signatureField: "signature",
            versionField: "version",
            sections: [{ name: "effects", struct: "body", offset: 8, count: 1 }],
        });
    });
});
