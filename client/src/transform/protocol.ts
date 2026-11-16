import type { DDialogData } from "@bgforge/shared/dialog-types";

export interface Snapshot {
    id: string;
    revision: string;
    text: string;
}
export type TransformKind = "td" | "tbaf";
export interface TransformRequest {
    entry: Snapshot;
    modules: Snapshot[];
    resolutions: { importer: string; specifier: string; target: string | null }[];
    translation: { policy: "source" } | { policy: "override"; tag: string | null };
}
export interface Span {
    start: { byte: number; line: number; column: number };
    end: { byte: number; line: number; column: number };
}
export interface TransformDiagnostic {
    code: string;
    file: string;
    message: string;
    span: Span;
    unmapped?: boolean;
}
export type TransformResult =
    | { status: "pending"; imports: { importer: string; specifier: string }[] }
    | { status: "refused"; diagnostics: TransformDiagnostic[] }
    | {
          status: "success";
          artifacts: { identity: string; format: string; bytes: number[] }[];
          warnings: TransformDiagnostic[];
          provenance: { artifact: string; line: number; source: { file: string; span: Span } | null }[];
      };
export type WorkerRequest =
    | { id: number; operation: "initialize"; bytes: ArrayBuffer }
    | { id: number; operation: "transform"; kind: TransformKind; request: TransformRequest }
    | { id: number; operation: "parseTD"; source: string };
export type WorkerResponse =
    | { id: number; status: "ready" }
    | { id: number; status: "result"; result: TransformResult }
    | { id: number; status: "model"; model: DDialogData }
    | { id: number; status: "error"; message: string };
