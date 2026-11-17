import { readFile } from "node:fs/promises";
import { describe, expect, it, vi } from "vitest";
import { callTransform, createTDSourceParser, createTransformCore, defaultTransformCore } from "../src/index";

describe("shared transform transport", () => {
    it("preserves asynchronous wasm loading errors", async () => {
        const failure = new Error("invalid wasm bytes");
        vi.stubGlobal("WebAssembly", { instantiate: vi.fn().mockRejectedValue(failure) });
        try {
            await expect(createTransformCore(new ArrayBuffer(0))).rejects.toBe(failure);
        } finally {
            vi.unstubAllGlobals();
        }
    });
    it("returns the same results and source models through both host entries", async () => {
        const bytes = await readFile(new URL("../../binary/wasm/formats-ie.wasm", import.meta.url));
        const browser = await createTransformCore(new Uint8Array(bytes).buffer);
        const node = defaultTransformCore();
        const request = {
            entry: {
                id: "vfs://workspace/dialog.td",
                revision: "1",
                text: 'function start(){say("hello");exit();} begin("D", [start]);',
            },
            modules: [],
            resolutions: [],
            translation: { policy: "source" } as const,
        };
        expect(browser.transform("td", request)).toEqual(callTransform(node, "td", request));
        expect(browser.parseTD(request.entry.text)).toEqual(createTDSourceParser(node)(request.entry.text));
        request.entry.text = "if (True()) { Attack(1.5); }";
        const refusal = browser.transform("tbaf", request);
        expect(refusal.status).toBe("refused");
        expect(refusal).toEqual(callTransform(node, "tbaf", request));
    });
});
