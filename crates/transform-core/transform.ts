import type { SourcePosition } from "../../transpilers/common/line-map";
import { TranspileError } from "../../transpilers/common/transpile-error";
import type { TDWarning } from "../../transpilers/td/src/types";
import type { TDSourceCore } from "./td-source";

export interface TransformCore extends TDSourceCore {
    transform_td(pointer: number, length: number): number;
    transform_tbaf(pointer: number, length: number): number;
}
export interface Snapshot {
    id: string;
    revision: string;
    text: string;
}
export interface TransformRequest {
    entry: Snapshot;
    modules: Snapshot[];
    resolutions: { importer: string; specifier: string; target: string | null }[];
    translation: { policy: "source" } | { policy: "override"; tag: string | null };
}
interface Location {
    file: string;
    span: { start: { line: number; column: number }; end: { line: number; column: number } };
}
interface Diagnostic extends Location {
    message: string;
    unmapped?: boolean;
}
type Result =
    | { status: "pending"; imports: { importer: string; specifier: string }[] }
    | { status: "refused"; diagnostics: Diagnostic[] }
    | {
          status: "success";
          artifacts: { bytes: number[] }[];
          warnings: Diagnostic[];
          provenance: { line: number; source: Location | null }[];
      };
export interface TransformOutput {
    output: string;
    warnings: TDWarning[];
    sourceMap: ReadonlyArray<SourcePosition | undefined>;
}

/** Executes one synchronous core call. No borrowed memory survives the call. */
function call(core: TransformCore, kind: "td" | "tbaf", request: TransformRequest): Result {
    const bytes = new TextEncoder().encode(JSON.stringify([request]));
    const pointer = core.alloc(bytes.length);
    try {
        new Uint8Array(core.memory.buffer, pointer, bytes.length).set(bytes);
        const status =
            kind === "td" ? core.transform_td(pointer, bytes.length) : core.transform_tbaf(pointer, bytes.length);
        const output = new TextDecoder().decode(new Uint8Array(core.memory.buffer, core.out_ptr(), core.out_len()));
        if (status !== 0) throw new Error(`Transform transport: ${output}`);
        // The core owns this JSON schema; transport failures are handled above.
        const results = JSON.parse(output) as Result[];
        const result = results[0];
        if (!result || results.length !== 1) throw new Error("Transform transport returned no result");
        return result;
    } finally {
        core.dealloc(pointer, bytes.length);
    }
}

/** Hosts resolve imports asynchronously and may return unsaved snapshots with any stable identity. */
export async function transform(
    core: TransformCore,
    kind: "td" | "tbaf",
    input: TransformRequest,
    load: (importer: string, specifier: string) => Promise<Snapshot | null>,
): Promise<TransformOutput> {
    const request = structuredClone(input);
    for (let round = 0; round < 1025; round++) {
        const result = call(core, kind, request);
        if (result.status === "refused") {
            const first = result.diagnostics[0];
            if (!first) throw new TranspileError("Transform refused without a diagnostic", { file: input.entry.id });
            throw new TranspileError(first.message, {
                file: first.file,
                ...(first.unmapped ? {} : { line: first.span.start.line + 1 }),
            });
        }
        if (result.status === "success") {
            const artifact = result.artifacts[0];
            if (!artifact) throw new Error("Transform returned no artifact");
            const sourceMap: (SourcePosition | undefined)[] = [];
            for (const origin of result.provenance) {
                sourceMap[origin.line] = origin.source
                    ? { file: origin.source.file, line: origin.source.span.start.line }
                    : undefined;
            }
            return {
                output: new TextDecoder().decode(Uint8Array.from(artifact.bytes)),
                warnings: result.warnings.map((warning) => ({
                    message: warning.message,
                    line: warning.span.start.line + 1,
                    columnStart: warning.span.start.column,
                    columnEnd: warning.span.end.column,
                })),
                sourceMap,
            };
        }
        // A round depends on the snapshots returned by the preceding round.
        // oxlint-disable-next-line no-await-in-loop
        const loaded = await Promise.all(
            result.imports.map(async (item) => ({ item, source: await load(item.importer, item.specifier) })),
        );
        for (const { item, source } of loaded) {
            request.resolutions.push({
                importer: item.importer,
                specifier: item.specifier,
                target: source?.id ?? null,
            });
            if (
                source &&
                source.id !== request.entry.id &&
                !request.modules.some((module) => module.id === source.id)
            ) {
                request.modules.push(source);
            }
        }
    }
    throw new TranspileError("Module graph exceeds 1024 import rounds", { file: input.entry.id });
}
