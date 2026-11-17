import { createTransformCore } from "@bgforge/transform-core";
import type { WorkerRequest, WorkerResponse } from "./protocol";

let core: Awaited<ReturnType<typeof createTransformCore>> | undefined;
let queue = Promise.resolve();
async function handle(message: WorkerRequest): Promise<WorkerResponse> {
    try {
        if (message.operation === "initialize") {
            if (core) throw new Error("Transform worker is already initialized");
            core = await createTransformCore(message.bytes);
            return { id: message.id, status: "ready" };
        }
        if (!core) throw new Error("Transform worker is not initialized");
        if (message.operation === "parseTD") {
            return { id: message.id, status: "model", model: core.parseTD(message.source) };
        }
        return { id: message.id, status: "result", result: core.transform(message.kind, message.request) };
    } catch (error) {
        return { id: message.id, status: "error", message: error instanceof Error ? error.message : String(error) };
    }
}
// A worker receives messages only from its owning host. Queue initialization with later requests.
globalThis.addEventListener("message", (event: MessageEvent<WorkerRequest>) => {
    queue = queue.then(async () => {
        const response = await handle(event.data);
        // oxlint-disable-next-line unicorn/require-post-message-target-origin -- Worker messages have no target origin.
        globalThis.postMessage(response);
    });
});
