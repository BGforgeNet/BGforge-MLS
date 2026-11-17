# Browser TD and TBAF transforms

`pnpm build:base:client` builds two browser modules under `client/out/transform/`:

- `browser.mjs`: `TransformWorker`, `createWorkspaceFileSystem`, `transformWorkspace` and `writeArtifacts`.
- `worker.mjs`: a dedicated Web Worker that runs the Rust core's TD/TBAF transforms and TD source parser.

Create a module Worker from the worker bundle and pass it to `TransformWorker`. Initialize it with an
`ArrayBuffer` containing the built core wasm. The host controls asset loading; the worker does not fetch files or
start a process. Dispose the client to terminate its worker and reject pending operations.

The worker imports `@bgforge/transform-core`, which owns the shared wasm calls,
request/result/diagnostic types, source parser and module loading. The same package
serves the Node transpilers. Client code owns worker messaging and workspace access.

For each transform, create a fresh workspace adapter. Its `readFile(uri)` asynchronously returns source text, or
`undefined` for a missing file. Permission and provider errors must reject. Its `openDocuments()` returns snapshots
with `id`, `revision` and `text`; the adapter captures these before loading imports. In VS Code, use
`workspace.fs.readFile(Uri.parse(uri))` for stored files and `workspace.textDocuments` for open buffers. Use URI
strings as identities, including for virtual providers. No `fsPath` is needed.

Pass the adapter, worker's bound `transform` method, language (`td` or `tbaf`) and entry snapshot to
`transformWorkspace`. The entry and unsaved imports win over stored files. The host resolves pending imports
between synchronous core calls. Relative imports try declaration files, TypeScript, TBAF and directory index files
in that order. Supply `resolveModule(importer, specifier)` to use package exports or project path mappings; it
returns a URI or `null` for a missing module. When supplied, it handles all imports.

Compilation returns artifacts, warnings and source provenance, or structured refusal diagnostics. It does not
write files. This lets read-only virtual workspaces compile and display output. `writeArtifacts` accepts a host
write callback and propagates write errors. The result remains available after a write failure. TD-to-D and
TBAF-to-BAF need neither a game installation nor WeiDU. Downstream compilation is a separate host operation.

`parseTD(source)` returns the source dialog model with original UTF-16 edit anchors. The shared TD edit operations
can update that source and submit the new buffer to the same worker. TypeScript authoring remains separate: the
[TD plugin](../plugins/td-plugin/README.md) has an ESM browser initializer with embedded declarations.

## Browser verification

`pnpm test:harness` includes the transform browser drive after the existing webview checks. For the transform
drive alone, build the core with `pnpm core:build`, run `pnpm build:td-plugin`, install Chromium with
`pnpm exec playwright install chromium-headless-shell`, then run:

```sh
pnpm exec tsx client/test/transform/harness/drive.mts "$PWD/tmp/browser-transforms"
```

The drive serves browser modules locally, opens Chromium, and terminates both before returning. It checks a
read-only virtual workspace, an unsaved imported buffer, TD source edits, TBAF output, TypeScript hover,
signatures and completion filtering. It also compares all frozen TD/TBAF captures through the worker, including
output bytes, warnings, source provenance and refusals. Its output directory must be absolute and under `tmp`.
It prints screenshot paths and writes a check summary there.

This drive tests the portable modules directly. The extension's desktop entry and Node language server remain
separate; code-server runs that desktop extension host and does not prove browser-only execution.
