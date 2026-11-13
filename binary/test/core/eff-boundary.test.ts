import fs from "node:fs";
import path from "node:path";
import { beforeAll, describe, expect, test } from "vitest";
import { instantiateCore, type Core } from "../../src/core/index";

let core: Core;
describe("EFF boundary", () => {
    beforeAll(async () => {
        core = await instantiateCore(fs.readFileSync(path.resolve(import.meta.dirname, "../../wasm/formats-ie.wasm")));
    });
    test("paths use the document's sections on open, validate, edit refusal and write refusal", () => {
        const bytes = new Uint8Array(128);
        bytes.set(Buffer.from("EFF V2.0"));
        const opened = core.open(bytes, "eff");
        if (!opened.ok) throw new Error("EFF open refused");
        const doc = opened.value;
        try {
            expect(doc.openDiagnostics[0]?.path?.section).toBe(1);
            expect(doc.validate()[0]?.path?.section).toBe(1);
            const edit = doc.set(1, 0, "opcode", { kind: "int", value: 1 });
            expect(edit.ok).toBe(false);
            if (edit.ok) throw new Error("Truncated effect accepted an edit");
            expect(edit.diagnostics[0]?.path?.section).toBe(1);
            const write = doc.write();
            expect(write.ok).toBe(false);
            if (write.ok) throw new Error("Truncated effect accepted a write");
            expect(write.diagnostics[0]?.path?.section).toBe(1);
            expect(doc.bytes()).toEqual(bytes);
        } finally {
            doc.free();
        }
    });
    test("create and set refusals keep body field paths", () => {
        const bad = core.create("eff", [[{}], [{ opcode: { kind: "int", value: -1 } }]]);
        expect(bad.ok).toBe(false);
        if (bad.ok) throw new Error("Invalid opcode accepted");
        expect(bad.diagnostics[0]?.path).toEqual({ section: 1, index: 0, field: "opcode" });
        const opened = core.create("eff");
        if (!opened.ok) throw new Error("EFF create refused");
        const doc = opened.value;
        try {
            expect(doc.set(1, 0, "opcode", { kind: "int", value: 42 }).ok).toBe(true);
            expect(doc.get(1, 0, "opcode")).toEqual({ kind: "int", value: 42 });
            expect(doc.undo().ok).toBe(true);
            expect(doc.get(1, 0, "opcode")).toEqual({ kind: "int", value: 0 });
            expect(doc.redo().ok).toBe(true);
            expect(doc.get(1, 0, "opcode")).toEqual({ kind: "int", value: 42 });
        } finally {
            doc.free();
        }
    });
});
