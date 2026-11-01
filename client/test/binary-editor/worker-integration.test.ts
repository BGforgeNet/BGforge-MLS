import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { Worker } from "node:worker_threads";
import { build } from "esbuild";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { builtArtifactsPresent } from "@bgforge/shared/cli/test/built-artifacts";
import { WorkerBridge, workerPort } from "../../src/binary-editor/worker-bridge";

const MAP_FIXTURE = path.resolve(__dirname, "../../testFixture/maps/arcaves.map");
const REPO = path.resolve(__dirname, "../../..");
const ITM_FIXTURE = path.join(REPO, "crates/formats-ie/tests/fixtures/two-abilities.itm");
/** The core module the worker bundle embeds; without it the bundle does not build. */
const CORE_MODULE = path.join(REPO, "binary/wasm/formats-ie.wasm");
const OUT = path.join(os.tmpdir(), `bgforge-be-worker-${process.pid}.cjs`);

describe.skipIf(!builtArtifactsPresent([CORE_MODULE], "pnpm core:build"))("worker integration", () => {
    let bridge: WorkerBridge;
    let worker: Worker;

    beforeAll(async () => {
        await build({
            entryPoints: [path.resolve(__dirname, "../../src/binary-editor/worker.ts")],
            bundle: true,
            platform: "node",
            format: "cjs",
            outfile: OUT,
            external: ["vscode"],
            // As the production build (scripts/build-base-client.sh) embeds the module.
            loader: { ".wasm": "binary" },
            supported: { "from-base64": false },
            alias: {
                "@bgforge/binary/core": path.join(REPO, "binary/src/core/index.ts"),
                "@bgforge/binary": path.join(REPO, "binary/src/index.ts"),
                "@bgforge/binary-editor": path.join(REPO, "binary-editor/src/index.ts"),
            },
        });
        worker = new Worker(OUT);
        bridge = new WorkerBridge(workerPort(worker));
    });

    afterAll(async () => {
        bridge?.dispose();
        await worker?.terminate();
        fs.rmSync(OUT, { force: true });
    });

    it("round-trips an unedited map through the spawned worker", async () => {
        const original = new Uint8Array(fs.readFileSync(MAP_FIXTURE));
        const opened = await bridge.send({ type: "open", uri: `file://${MAP_FIXTURE}`, bytes: original });
        if (opened.type !== "opened") throw new Error("expected opened");
        const ser = await bridge.send({ type: "serialize", sessionId: opened.result.sessionId });
        if (ser.type !== "serialized") throw new Error("expected serialized");
        expect(Buffer.from(ser.bytes).equals(Buffer.from(original))).toBe(true);
    });

    it("answers getChildren and round-trips loadJson through the spawned worker", async () => {
        const bytes = new Uint8Array(fs.readFileSync(MAP_FIXTURE));
        const opened = await bridge.send({ type: "open", uri: `file://${MAP_FIXTURE}`, bytes });
        expect(opened.type).toBe("opened");
        if (opened.type !== "opened") throw new Error("expected opened");
        const sid = opened.result.sessionId;

        const kids = await bridge.send({ type: "getChildren", sessionId: sid, nodeId: null, start: 0, end: 10 });
        expect(kids.type).toBe("children");

        const snap = await bridge.send({ type: "snapshot", sessionId: sid });
        expect(snap.type).toBe("snapshot");
        if (snap.type !== "snapshot") throw new Error("expected snapshot");
        const loaded = await bridge.send({ type: "loadJson", sessionId: sid, json: snap.json });
        expect(loaded.type).toBe("opened");
    });

    // The first request reaches a worker whose core is still instantiating; it must wait for it, not miss it.
    it("instantiates the core in a fresh worker and opens an ITM through it", async () => {
        const fresh = new Worker(OUT);
        const freshBridge = new WorkerBridge(workerPort(fresh));
        try {
            const bytes = new Uint8Array(fs.readFileSync(ITM_FIXTURE));
            const opened = await freshBridge.send({ type: "open", uri: `file://${ITM_FIXTURE}`, bytes });
            if (opened.type !== "opened") throw new Error(`expected opened, got ${JSON.stringify(opened)}`);
            const sessionId = opened.result.sessionId;
            expect(opened.result.errors).toEqual([]);
            // Only the core refuses a string longer than its field and says so on the field: the TypeScript
            // path stores the value and fails at save.
            const icon = opened.result.layout.layout?.fields["itm.header.inventoryIcon"]?.id;
            if (icon === undefined) throw new Error("no inventory icon field in the layout");
            const edited = await freshBridge.send({ type: "editField", sessionId, nodeId: icon, value: "TOOLONG01" });
            if (edited.type !== "edited") throw new Error(`expected edited, got ${JSON.stringify(edited)}`);
            expect(edited.result.undoStep).toBe(false);
            expect(edited.result.changeSet.diagnostics[0]?.message).toBe(
                'inventoryIcon = "TOOLONG01" is not up to 8 printable ASCII bytes',
            );
            const ser = await freshBridge.send({ type: "serialize", sessionId });
            if (ser.type !== "serialized") throw new Error("expected serialized");
            expect(Buffer.from(ser.bytes).equals(Buffer.from(bytes))).toBe(true);
            expect(await freshBridge.send({ type: "markSaved", sessionId })).toEqual({ type: "saved" });
        } finally {
            freshBridge.dispose();
            await fresh.terminate();
        }
    });
});
