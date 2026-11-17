import { callTransform, type TransformCore, type TransformRequest, type Snapshot } from "@bgforge/transform-core";
import type { SourcePosition } from "../common/line-map";
import { TranspileError } from "../common/transpile-error";
import type { TDWarning } from "../common/td-warning";
export interface TransformOutput {
    output: string;
    warnings: TDWarning[];
    sourceMap: ReadonlyArray<SourcePosition | undefined>;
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
        const result = callTransform(core, kind, request);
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
