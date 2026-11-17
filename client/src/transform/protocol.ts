import type { DDialogData } from "@bgforge/shared/dialog-types";

import type { TransformKind, TransformRequest, TransformResult } from "@bgforge/transform-core";
export type {
    Snapshot,
    TransformKind,
    TransformRequest,
    TransformResult,
    TransformDiagnostic,
} from "@bgforge/transform-core";
export type WorkerRequest =
    | { id: number; operation: "initialize"; bytes: ArrayBuffer }
    | { id: number; operation: "transform"; kind: TransformKind; request: TransformRequest }
    | { id: number; operation: "parseTD"; source: string };
export type WorkerResponse =
    | { id: number; status: "ready" }
    | { id: number; status: "result"; result: TransformResult }
    | { id: number; status: "model"; model: DDialogData }
    | { id: number; status: "error"; message: string };
