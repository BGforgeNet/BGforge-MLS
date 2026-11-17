import type { Snapshot, TransformKind, TransformRequest, TransformResult } from "./protocol";
import type { WorkspaceFileSystem } from "./workspace";

export type TransformStep = (kind: TransformKind, request: TransformRequest) => Promise<TransformResult>;
const SOURCE_TRANSLATION = { policy: "source" } as const;

/** File reads happen between core calls, outside the worker's synchronous wasm instance. */
export async function transformWorkspace(
    step: TransformStep,
    workspace: WorkspaceFileSystem,
    kind: TransformKind,
    entry: Snapshot,
    translation: TransformRequest["translation"] = SOURCE_TRANSLATION,
): Promise<Exclude<TransformResult, { status: "pending" }>> {
    const request: TransformRequest = { entry: { ...entry }, modules: [], resolutions: [], translation };
    for (let round = 0; round < 1025; round++) {
        // Each call consumes the snapshots requested by the previous call.
        // eslint-disable-next-line no-await-in-loop
        const result = await step(kind, request);
        if (result.status !== "pending") return result;
        // Independent lookups share one captured set of unsaved buffers.
        // eslint-disable-next-line no-await-in-loop
        const loaded = await Promise.all(
            result.imports.map(async (item) => ({
                item,
                snapshot: await workspace.load(item.importer, item.specifier),
            })),
        );
        for (const { item, snapshot } of loaded) {
            if (
                request.resolutions.some((edge) => edge.importer === item.importer && edge.specifier === item.specifier)
            ) {
                throw new Error(`Transform requested an already resolved import: ${item.specifier}`);
            }
            request.resolutions.push({
                importer: item.importer,
                specifier: item.specifier,
                target: snapshot?.id ?? null,
            });
            if (snapshot && snapshot.id !== entry.id && !request.modules.some((module) => module.id === snapshot.id)) {
                request.modules.push(snapshot);
            }
        }
    }
    throw new Error("Transform module loading did not converge");
}

/** Compilation itself is read-only. Writing is an explicit host operation and failures propagate. */
export async function writeArtifacts(
    result: Extract<TransformResult, { status: "success" }>,
    writeFile: (uri: string, bytes: Uint8Array) => Promise<void>,
): Promise<void> {
    for (const artifact of result.artifacts) {
        // Preserve artifact order for providers with serialized writes.
        // eslint-disable-next-line no-await-in-loop
        await writeFile(artifact.identity, Uint8Array.from(artifact.bytes));
    }
}
