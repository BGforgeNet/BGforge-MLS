import { parentPort } from "node:worker_threads";
import { defaultCore } from "@bgforge/binary/core";
import { configureCore, isCoreTrap, type Response } from "@bgforge/binary-editor";
import { createWorkerHandler, type WorkerRequest } from "./worker-core";
import { errorText } from "@bgforge/shared/error-text";

if (!parentPort) throw new Error("binary-editor worker must be spawned with a parentPort");
const port = parentPort;
const handle = createWorkerHandler();

function serve(msg: WorkerRequest): void {
    let response: Response;
    try {
        response = handle(msg.request);
    } catch (error) {
        // A trap lost the core instance with every document in it. Thrown out of the listener it ends the
        // worker, which the bridge reports and the pool never reuses.
        if (isCoreTrap(error)) throw error;
        response = { type: "error", message: errorText(error) };
    }
    port.postMessage({ id: msg.id, response });
}

// One core instance per worker, ready before the port serves its first queued request.
try {
    configureCore(defaultCore());
    port.on("message", serve);
} catch (error) {
    const message = `The format core did not load: ${errorText(error)}`;
    port.on("message", (msg: WorkerRequest) => port.postMessage({ id: msg.id, response: { type: "error", message } }));
}
