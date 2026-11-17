import { describe, expect, it } from "vitest";
import { createWorkspaceFileSystem } from "../../src/transform/workspace";
import { transformWorkspace, writeArtifacts } from "../../src/transform/host";
import type { TransformRequest, TransformResult } from "../../src/transform/protocol";

describe("asynchronous virtual transform workspace", () => {
    it("prefers an unsaved import and retains virtual identities", async () => {
        const reads: string[] = [];
        const workspace = createWorkspaceFileSystem({
            readFile: async (uri) => {
                reads.push(uri);
                return uri.endsWith("/lib.ts") ? "export const n = 1;" : undefined;
            },
            openDocuments: () => [{ id: "mod://workspace/lib.ts", revision: "2", text: "export const n = 7;" }],
        });
        const calls: TransformRequest[] = [];
        const step = async (_kind: "td" | "tbaf", request: TransformRequest): Promise<TransformResult> => {
            calls.push(structuredClone(request));
            return request.resolutions.length === 0
                ? { status: "pending", imports: [{ importer: request.entry.id, specifier: "./lib" }] }
                : { status: "success", artifacts: [], warnings: [], provenance: [] };
        };
        const result = await transformWorkspace(step, workspace, "td", {
            id: "mod://workspace/main.td",
            revision: "1",
            text: 'import { n } from "./lib";',
        });
        expect(result.status).toBe("success");
        expect(calls[1]?.modules).toEqual([
            { id: "mod://workspace/lib.ts", revision: "2", text: "export const n = 7;" },
        ]);
        expect(reads).not.toContain("mod://workspace/lib.ts");
    });

    it("records missing modules and preserves read errors", async () => {
        const missing = createWorkspaceFileSystem({ readFile: async () => undefined, openDocuments: () => [] });
        expect(await missing.load("vfs://workspace/main.td", "./absent")).toBeNull();
        const denied = createWorkspaceFileSystem({
            readFile: async () => {
                throw new Error("Permission denied");
            },
            openDocuments: () => [],
        });
        await expect(denied.load("vfs://workspace/main.td", "./lib")).rejects.toThrow("Permission denied");
    });

    it("leaves successful results readable when a workspace cannot write", async () => {
        const result: Extract<TransformResult, { status: "success" }> = {
            status: "success",
            artifacts: [{ identity: "vfs://workspace/main.d", format: "d", bytes: [65] }],
            warnings: [],
            provenance: [],
        };
        await expect(
            writeArtifacts(result, async () => {
                throw new Error("Read-only workspace");
            }),
        ).rejects.toThrow("Read-only workspace");
        expect(result.artifacts[0]?.bytes).toEqual([65]);
    });
});

it("uses host module resolution and caches stored snapshots within one graph", async () => {
    let value = "first";
    const workspace = createWorkspaceFileSystem({
        readFile: async () => value,
        openDocuments: () => [],
        resolveModule: async (_importer, specifier) => (specifier === "missing" ? null : "vfs://workspace/pkg.ts"),
    });
    expect(await workspace.load("vfs://workspace/main.td", "package")).toMatchObject({ text: "first" });
    value = "second";
    expect(await workspace.load("vfs://workspace/main.td", "package")).toMatchObject({ text: "first" });
    expect(await workspace.load("vfs://workspace/main.td", "missing")).toBeNull();
});

it("requires a host resolver for package imports", async () => {
    const workspace = createWorkspaceFileSystem({ readFile: async () => undefined, openDocuments: () => [] });
    await expect(workspace.load("vfs://workspace/main.td", "package")).rejects.toThrow(
        "workspace module resolver is required",
    );
});

it("rejects a transform that requests a resolved import again", async () => {
    const workspace = createWorkspaceFileSystem({ readFile: async () => undefined, openDocuments: () => [] });
    await expect(
        transformWorkspace(
            async () => ({
                status: "pending",
                imports: [{ importer: "vfs://workspace/main.td", specifier: "./missing" }],
            }),
            workspace,
            "td",
            { id: "vfs://workspace/main.td", revision: "1", text: "" },
        ),
    ).rejects.toThrow("already resolved import");
});

it("shares a stored snapshot between concurrent import resolutions", async () => {
    let reads = 0;
    const workspace = createWorkspaceFileSystem({
        readFile: async () => `snapshot ${++reads}`,
        openDocuments: () => [],
        resolveModule: async () => "vfs://workspace/shared.ts",
    });
    const snapshots = await Promise.all([
        workspace.load("vfs://workspace/a.td", "shared"),
        workspace.load("vfs://workspace/b.td", "shared"),
    ]);
    expect(snapshots[0]).toEqual(snapshots[1]);
});

it("probes dotted source basenames with declaration precedence", async () => {
    const snapshots = new Map([
        ["mod://workspace/lib.part.ts", "export const ID = 4;"],
        ["mod://workspace/engine.ids.d.ts", "export declare function See(): boolean;"],
        ["mod://workspace/engine.ids.ts", "export function See(){return false;}"],
        ["mod://workspace/actions.d.ts", "export declare function Probe(n: number): void;"],
    ]);
    const workspace = createWorkspaceFileSystem({
        readFile: async (uri) => snapshots.get(uri),
        openDocuments: () => [],
    });
    expect(await workspace.load("mod://workspace/main.tbaf", "./lib.part")).toMatchObject({
        id: "mod://workspace/lib.part.ts",
    });
    expect(await workspace.load("mod://workspace/main.tbaf", "./engine.ids")).toMatchObject({
        id: "mod://workspace/engine.ids.d.ts",
    });
    expect(await workspace.load("mod://workspace/main.tbaf", "./actions.d")).toMatchObject({
        id: "mod://workspace/actions.d.ts",
    });
});
