/** Both sides receive the same immutable entry, graph and options. No formatting is normalized here. */
export async function differential<Input, Output>(
    input: Input,
    baseline: (input: Input) => Promise<Output>,
    candidate: (input: Input) => Promise<Output>,
): Promise<{ baseline: Output; candidate: Output }> {
    return { baseline: await baseline(input), candidate: await candidate(input) };
}
export interface Snapshot {
    id: string;
    revision: string;
    text: string;
}
export interface PrepareRequest {
    entry: Snapshot;
    modules: Snapshot[];
    resolutions: { importer: string; specifier: string; target: string | null }[];
    translation: { policy: "source" } | { policy: "override"; tag: string | null };
}
export interface Position {
    byte: number;
    line: number;
    column: number;
}
export interface Span {
    start: Position;
    end: Position;
}
export type PrepareResult =
    | {
          status: "pending";
          imports: { importer: string; specifier: string; span: Span }[];
          modules: {
              source: Snapshot;
              imports: { specifier: string; span: Span }[];
              statements: Span[];
              declarations: boolean;
          }[];
      }
    | { status: "refused"; diagnostics: { code: string; file: string; message: string; span: Span }[] }
    | {
          status: "ready";
          modules: {
              source: Snapshot;
              imports: { specifier: string; span: Span }[];
              statements: Span[];
              declarations: boolean;
          }[];
          translation: PrepareRequest["translation"];
      };

/** Resumption is asynchronous even when a host already has every snapshot in memory. */
export async function loadModules(
    input: PrepareRequest,
    prepare: (input: PrepareRequest) => Promise<PrepareResult>,
    load: (importer: string, specifier: string) => Promise<Snapshot | null>,
): Promise<PrepareResult> {
    const request = structuredClone(input);
    for (let round = 0; round < 1025; round++) {
        // Each round depends on the snapshots returned by the preceding round.
        // eslint-disable-next-line no-await-in-loop
        const result = await prepare(request);
        if (result.status !== "pending") return result;
        // Loads within a round are independent; merge their snapshots only after every lookup completes.
        // eslint-disable-next-line no-await-in-loop
        const loaded = await Promise.all(
            result.imports.map(async (item) => ({ item, snapshot: await load(item.importer, item.specifier) })),
        );
        for (const { item, snapshot } of loaded) {
            request.resolutions = request.resolutions.filter(
                (edge) => edge.importer !== item.importer || edge.specifier !== item.specifier,
            );
            request.resolutions.push({
                importer: item.importer,
                specifier: item.specifier,
                target: snapshot?.id ?? null,
            });
            if (snapshot && !request.modules.some((module) => module.id === snapshot.id))
                request.modules.push(snapshot);
        }
    }
    throw new Error("Module loading did not converge");
}
