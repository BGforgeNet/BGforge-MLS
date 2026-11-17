import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { defaultCore } from "../src/core/runtime";
import { effParser } from "../src/eff";
import { creParser } from "../src/cre";
import { dlgParser } from "../src/dlg";
import { effFormatAdapter } from "../src/eff/format-adapter";
import { creFormatAdapter } from "../src/cre/format-adapter";
import { dlgFormatAdapter } from "../src/dlg/format-adapter";

describe("IE snapshot adapter contracts", () => {
    it("preserves edited EFF body values through both snapshot entry points", () => {
        const opened = defaultCore().create("eff");
        if (!opened.ok) throw new Error("EFF creation refused");
        try {
            expect(opened.value.set(1, 0, "opcode", { kind: "int", value: 42 }).ok).toBe(true);
            const written = opened.value.write();
            if (!written.ok) throw new Error("EFF write refused");
            const parsed = effParser.parse(written.value);
            const snapshot = effFormatAdapter.buildJsonSnapshot(parsed);
            expect(snapshot).toMatchObject({ format: "eff", document: { body: { opcode: 42 } } });
            const json = effFormatAdapter.createJsonSnapshot(parsed);
            expect(JSON.parse(json)).toEqual(snapshot);
            const loaded = effFormatAdapter.loadJsonSnapshot(json);
            expect(loaded.bytes).toEqual(written.value);
            expect(effFormatAdapter.rebuildCanonicalDocument(loaded.parseResult)).toEqual(parsed.document);
        } finally {
            opened.value.free();
        }
    });

    it("preserves an empty BG1 dialog without growing its header", () => {
        const bytes = new Uint8Array(48);
        bytes.set(new TextEncoder().encode("DLG V1.0"));
        const view = new DataView(bytes.buffer);
        for (const at of [12, 20, 24, 32, 40]) view.setUint32(at, 48, true);
        const parsed = dlgParser.parse(bytes);
        expect(parsed.errors).toBeUndefined();
        const snapshot = dlgFormatAdapter.buildJsonSnapshot(parsed);
        expect(snapshot).toMatchObject({ format: "dlg", document: { states: [], transitions: [] } });
        const json = dlgFormatAdapter.createJsonSnapshot(parsed);
        expect(JSON.parse(json)).toEqual(snapshot);
        const loaded = dlgFormatAdapter.loadJsonSnapshot(json);
        expect(loaded.bytes).toEqual(bytes);
        expect(dlgFormatAdapter.rebuildCanonicalDocument(loaded.parseResult)).toEqual(parsed.document);
    });

    it("builds a CRE object snapshot with the same records as its JSON form", () => {
        const bytes = new Uint8Array(
            fs.readFileSync(path.resolve(import.meta.dirname, "../../crates/formats-ie/tests/fixtures/four-items.cre")),
        );
        const parsed = creParser.parse(bytes);
        expect(creFormatAdapter.buildJsonSnapshot(parsed)).toEqual(
            JSON.parse(creFormatAdapter.createJsonSnapshot(parsed)),
        );
        expect(creFormatAdapter.buildJsonSnapshot(parsed)).toMatchObject({
            format: "cre",
            document: { items: expect.any(Array) },
        });
        expect(creFormatAdapter.buildJsonSnapshot(parsed)).toHaveProperty("document.items.length", 4);
    });

    it("routes EFF and dialog display paths to stable semantic keys", () => {
        expect(effFormatAdapter.toSemanticFieldKey([])).toBeUndefined();
        expect(effFormatAdapter.toSemanticFieldKey(["EFF Header", "Version"])).toBe("eff.header.version");
        expect(effFormatAdapter.toSemanticFieldKey(["EFF Body", "Opcode"])).toBe("eff.body.opcode");
        expect(effFormatAdapter.toSemanticFieldKey(["Other Group", "Field Name"])).toBe("eff.otherGroup.fieldName");
        expect(dlgFormatAdapter.toSemanticFieldKey([])).toBeUndefined();
        expect(dlgFormatAdapter.toSemanticFieldKey(["States", "State 1", "Text"])).toBe("dlg.states.state1.text");
    });
});
