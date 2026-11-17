import { describe, expect, it } from "vitest";
import { TransformWorker } from "../../src/transform/worker-client";
import type { WorkerRequest, WorkerResponse, TransformRequest } from "../../src/transform/protocol";
import type { DDialogData } from "@bgforge/shared/dialog-types";

class Port extends EventTarget {
    sent: WorkerRequest[] = [];
    terminated = false;
    postError: Error | undefined;
    postMessage(message: WorkerRequest): void {
        if (this.postError) throw this.postError;
        this.sent.push(message);
    }
    terminate(): void {
        this.terminated = true;
    }
    reply(message: WorkerResponse): void {
        this.dispatchEvent(new MessageEvent("message", { data: message }));
    }
    client(): TransformWorker {
        // The test port implements only the Worker event and message methods consumed by the client.
        return new TransformWorker(this as unknown as Worker);
    }
}
const request: TransformRequest = {
    entry: { id: "mod://workspace/main.td", revision: "1", text: "" },
    modules: [],
    resolutions: [],
    translation: { policy: "source" },
};
const model: DDialogData = { states: [], blocks: [] };

describe("browser worker request lifetime", () => {
    it("correlates concurrent responses in reply order", async () => {
        const port = new Port();
        const client = port.client();
        try {
            const initialized = client.initialize(new ArrayBuffer(0));
            port.reply({ id: port.sent[0]!.id, status: "ready" });
            await initialized;
            const transform = client.transform("td", request);
            const parse = client.parseTD("");
            port.reply({ id: port.sent[2]!.id, status: "model", model });
            port.reply({ id: port.sent[1]!.id, status: "result", result: { status: "refused", diagnostics: [] } });
            expect(await parse).toEqual(model);
            expect(await transform).toEqual({ status: "refused", diagnostics: [] });
            port.reply({ id: port.sent[1]!.id, status: "error", message: "duplicate response" });
        } finally {
            client.dispose();
        }
        expect(port.terminated).toBe(true);
    });
    it("propagates worker refusals and wrong response types", async () => {
        const port = new Port();
        const client = port.client();
        try {
            const parse = client.parseTD("");
            port.reply({ id: port.sent[0]!.id, status: "error", message: "Not initialized" });
            await expect(parse).rejects.toThrow("Not initialized");
            const transform = client.transform("td", request);
            port.reply({ id: port.sent[1]!.id, status: "ready" });
            await expect(transform).rejects.toThrow("Unexpected transform response");
            const initialization = client.initialize(new ArrayBuffer(0));
            port.reply({ id: port.sent[2]!.id, status: "model", model });
            await expect(initialization).rejects.toThrow("Unexpected transform initialization response");
            const source = client.parseTD("");
            port.reply({ id: port.sent[3]!.id, status: "ready" });
            await expect(source).rejects.toThrow("Unexpected TD source response");
        } finally {
            client.dispose();
        }
    });
    it("rejects pending and future operations after disposal", async () => {
        const port = new Port();
        const client = port.client();
        const pending = client.parseTD("");
        client.dispose();
        await expect(pending).rejects.toThrow("disposed");
        await expect(client.parseTD("")).rejects.toThrow("closed");
    });
    it("propagates message serialization errors", async () => {
        const port = new Port();
        const client = port.client();
        try {
            port.postError = new Error("Cannot clone request");
            await expect(client.parseTD("")).rejects.toThrow("Cannot clone request");
        } finally {
            client.dispose();
        }
    });
    it.each(["error", "messageerror"])("terminates and rejects after a worker %s event", async (name) => {
        const port = new Port();
        const client = port.client();
        const pending = client.parseTD("");
        const event = new Event(name);
        port.dispatchEvent(event);
        await expect(pending).rejects.toThrow(/Transform worker/);
        expect(port.terminated).toBe(true);
    });
});
