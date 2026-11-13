import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { expect, test } from "vitest";
import { CRE_EXPORT_PATH, creExport, effExport, itmExport, renderExport } from "./tools/spec-export";

test("CRE's current export, hash and shared effect records stay pinned", () => {
    const text = fs.readFileSync(CRE_EXPORT_PATH, "utf8");
    const exported = creExport();
    expect(text).toBe(renderExport(exported));
    const lines = text.split("\n");
    const body = [lines[0], ...lines.slice(2)].join("\n");
    expect(lines[1]).toBe(`    "hash": "${createHash("sha256").update(body).digest("hex")}",`);
    expect(exported.structs.effectV1).toEqual(itmExport().structs.effect);
    expect(exported.structs.effectV2).toEqual(effExport().structs.body);
});

test("CRE topology pins five counted sections, slots and memorization ownership", () => {
    const topology = JSON.parse(fs.readFileSync(path.join(path.dirname(CRE_EXPORT_PATH), "cre.topology.json"), "utf8"));
    expect(topology).toEqual({
        format: "cre",
        header: "header",
        signatureField: "signature",
        versionField: "version",
        sections: [
            {
                name: "knownSpells",
                struct: "knownSpell",
                offsetField: "knownSpellsOffset",
                countField: "knownSpellsCount",
            },
            {
                name: "spellMemInfo",
                struct: "spellMemInfo",
                offsetField: "spellMemInfoOffset",
                countField: "spellMemInfoCount",
            },
            {
                name: "memorizedSpells",
                struct: "memorizedSpell",
                offsetField: "memorizedSpellsOffset",
                countField: "memorizedSpellsCount",
            },
            {
                name: "effects",
                versionField: "effStructureVersion",
                structByVersion: { "0": "effectV1", "1": "effectV2" },
                offsetField: "effectsOffset",
                countField: "effectsCount",
            },
            { name: "items", struct: "item", offsetField: "itemsOffset", countField: "itemsCount" },
        ],
        itemSlots: { offsetField: "itemSlotsOffset" },
        memorizationRanges: {
            owner: "spellMemInfo",
            startField: "firstMemorizedSpellIndex",
            countField: "memorizedSpellCount",
        },
    });
});
