import type { DDialogData } from "@bgforge/shared/dialog-types";
import type { TransformKind, TransformRequest, TransformResult, WorkerRequest, WorkerResponse } from "./protocol";

type Call = WorkerRequest extends infer Request ? (Request extends WorkerRequest ? Omit<Request, "id"> : never) : never;

/** Owns a real Web Worker. Disposing rejects pending operations before terminating it. */
export class TransformWorker {
    private readonly worker: Worker;
    private nextId = 1;
    private closed = false;
    private readonly pending = new Map<number, { resolve(value: WorkerResponse): void; reject(error: Error): void }>();
    private readonly onMessage = (event: MessageEvent<WorkerResponse>): void => {
        const response = event.data;
        const pending = this.pending.get(response.id);
        if (!pending) return;
        this.pending.delete(response.id);
        if (response.status === "error") pending.reject(new Error(response.message));
        else pending.resolve(response);
    };
    private readonly onError = (event: ErrorEvent): void =>
        this.fail(new Error(event.message || "Transform worker failed"));
    private readonly onMessageError = (): void => this.fail(new Error("Transform worker message could not be decoded"));

    constructor(worker: Worker) {
        this.worker = worker;
        worker.addEventListener("message", this.onMessage);
        worker.addEventListener("error", this.onError);
        worker.addEventListener("messageerror", this.onMessageError);
    }

    async initialize(bytes: ArrayBuffer): Promise<void> {
        const response = await this.call({ operation: "initialize", bytes });
        if (response.status !== "ready") throw new Error("Unexpected transform initialization response");
    }
    async transform(kind: TransformKind, request: TransformRequest): Promise<TransformResult> {
        const response = await this.call({ operation: "transform", kind, request });
        if (response.status !== "result") throw new Error("Unexpected transform response");
        return response.result;
    }
    async parseTD(source: string): Promise<DDialogData> {
        const response = await this.call({ operation: "parseTD", source });
        if (response.status !== "model") throw new Error("Unexpected TD source response");
        return response.model;
    }
    dispose(): void {
        this.fail(new Error("Transform worker disposed"));
    }
    private fail(error: Error): void {
        this.closed = true;
        for (const pending of this.pending.values()) pending.reject(error);
        this.pending.clear();
        this.worker.removeEventListener("message", this.onMessage);
        this.worker.removeEventListener("error", this.onError);
        this.worker.removeEventListener("messageerror", this.onMessageError);
        this.worker.terminate();
    }
    private call(request: Call): Promise<WorkerResponse> {
        if (this.closed) return Promise.reject(new Error("Transform worker is closed"));
        const id = this.nextId++;
        return new Promise((resolve, reject) => {
            this.pending.set(id, { resolve, reject });
            try {
                // oxlint-disable-next-line unicorn/require-post-message-target-origin -- Dedicated Worker messages have no target origin.
                this.worker.postMessage({ ...request, id } satisfies WorkerRequest);
            } catch (error) {
                this.pending.delete(id);
                reject(error);
            }
        });
    }
}
