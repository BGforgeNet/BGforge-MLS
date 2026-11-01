import { parentPort } from "node:worker_threads";
import { instantiateCore } from "@bgforge/binary/core";
import { configureCore, isCoreTrap, type Response } from "@bgforge/binary-editor";
import coreModule from "../../../binary/wasm/formats-ie.wasm";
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

// One core instance per worker, instantiated before the first request is served: the port queues messages until
// a listener is attached, so requests that arrive meanwhile wait and are then served in order. A pool's spare
// worker instantiates while it is parked.
void instantiateCore(coreModule).then(
    (core) => {
        configureCore(core);
        port.on("message", serve);
    },
    (error: unknown) => {
        const message = `The format core did not load: ${errorText(error)}`;
        port.on("message", (msg: WorkerRequest) =>
            port.postMessage({ id: msg.id, response: { type: "error", message } }),
        );
    },
);
