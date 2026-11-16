import { beforeAll, describe, expect, it } from "vitest";
import { readFile } from "node:fs/promises";
import { createTransformCore } from "../../src/transform/core";
import { createWorkspaceFileSystem, transformWorkspace } from "../../src/transform/index";

let core: Awaited<ReturnType<typeof createTransformCore>>;
beforeAll(async () => {
    const bytes = await readFile(new URL("../../../binary/wasm/formats-ie.wasm", import.meta.url));
    core = await createTransformCore(new Uint8Array(bytes).buffer);
});
describe("browser transform core boundary", () => {
    it("compiles virtual imports with unsaved source snapshots", async () => {
        const result = await transformWorkspace(
            async (kind, request) => core.transform(kind, request),
            createWorkspaceFileSystem({
                readFile: async () => undefined,
                openDocuments: () => [
                    { id: "vfs://workspace/lib.ts", revision: "2", text: 'export const line = "unsaved";' },
                ],
            }),
            "td",
            {
                id: "vfs://workspace/dialog.td",
                revision: "1",
                text: 'import {line} from "./lib"; function start(){say(line); exit();} begin("D", [start]);',
            },
        );
        expect(result.status).toBe("success");
        if (result.status !== "success") throw new Error(JSON.stringify(result));
        expect(new TextDecoder().decode(Uint8Array.from(result.artifacts[0]!.bytes))).toContain("~unsaved~");
        expect(result.provenance.some((origin) => origin.source?.file === "vfs://workspace/dialog.td")).toBe(true);
    });
    it("returns TBAF bytes and structured refusals", () => {
        const request = {
            entry: { id: "vfs://workspace/main.tbaf", revision: "1", text: "if (True()) { Attack(7); }" },
            modules: [],
            resolutions: [],
            translation: { policy: "source" } as const,
        };
        const result = core.transform("tbaf", request);
        expect(result.status).toBe("success");
        request.entry.text = "if (True()) { Attack(1.5); }";
        const refused = core.transform("tbaf", request);
        expect(refused.status).toBe("refused");
    });
    it("parses successive source buffers without keeping old states", () => {
        expect(core.parseTD('function start(){ say("hello"); exit(); } begin("D", [start]);').states).toHaveLength(1);
        expect(core.parseTD("function start( {").states).toEqual([]);
    });
    it("rejects a module with no transform ABI", async () => {
        const empty = Uint8Array.from([0, 97, 115, 109, 1, 0, 0, 0]);
        await expect(createTransformCore(empty.buffer)).rejects.toThrow("does not expose the transform core");
    });
});
