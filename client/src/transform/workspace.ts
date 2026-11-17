import type { Snapshot } from "./protocol";

export interface WorkspaceFiles {
    /** Missing files return undefined. Permission and provider errors must reject. */
    readFile(uri: string): Promise<string | undefined>;
    openDocuments(): readonly Snapshot[];
    /** Hosts can supply package exports or configured path mappings without a native path. */
    resolveModule?(importer: string, specifier: string): Promise<string | null>;
}
export interface WorkspaceFileSystem {
    load(importer: string, specifier: string): Promise<Snapshot | null>;
}

/** Capture open buffers once per transform so later edits cannot change an in-flight graph. */
export function createWorkspaceFileSystem(files: WorkspaceFiles): WorkspaceFileSystem {
    const buffers = new Map(files.openDocuments().map((snapshot) => [snapshot.id, { ...snapshot }]));
    const loaded = new Map<string, Promise<Snapshot | null>>();
    async function read(id: string): Promise<Snapshot | null> {
        const buffer = buffers.get(id);
        if (buffer) return buffer;
        let pending = loaded.get(id);
        if (!pending) {
            pending = files
                .readFile(id)
                .then((text) => (text === undefined ? null : { id, revision: "workspace", text }));
            loaded.set(id, pending);
        }
        return pending;
    }
    return {
        async load(importer, specifier) {
            if (files.resolveModule) {
                const id = await files.resolveModule(importer, specifier);
                return id === null ? null : read(id);
            }
            if (!specifier.startsWith(".") && !specifier.startsWith("/")) {
                throw new Error(`A workspace module resolver is required for ${specifier}`);
            }
            const base = new URL(specifier, importer).href;
            const candidates = /\.(?:ts|td|tbaf)$/.test(base)
                ? [base]
                : [`${base}.d.ts`, `${base}.ts`, `${base}.tbaf`, `${base}/index.ts`];
            for (const id of candidates) {
                // Resolution order is significant: declaration files win over source files.
                // eslint-disable-next-line no-await-in-loop
                const snapshot = await read(id);
                if (snapshot) return snapshot;
            }
            return null;
        },
    };
}
