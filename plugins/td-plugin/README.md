# TD TypeScript Plugin

TypeScript Language Service Plugin for `.td` (TypeScript-to-D dialog transpiler) files. Runs inside tsserver, not the LSP server.

## What it does

- **Injects `td-runtime.d.ts`** into the project file list so TD API functions (`begin`, `say`, `reply`, `goTo`, etc.) are available without manual declarations.
- **Overrides compiler settings** to use ES2020 target and exclude DOM lib, preventing browser types from cluttering completions.
- **Filters completions** in `.td` files by blocking ES2020 lib names (`Array`, `Map`, `Promise`, etc.) while keeping keywords, members, and locals.
- **Filters TD names** out of non-`.td` file completions (e.g., `.tbaf` files in the same project).

## How it works

Overrides the `LanguageServiceHost` and intercepts `LanguageService` via a `Proxy`:

- `getScriptFileNames` - appends `td-runtime.d.ts` when the project contains `.td` files
- `getCompilationSettings` - sets `target: ES2020` and `lib: ["lib.es2020.d.ts"]` for `.td` projects, from
  `shared/td-project-settings.ts`, which the `fgtp` type check applies too
- `getCompletionsAtPosition` - applies blocklist filtering per file type

Uses the current `host.getScriptFileNames()` (not a stale pre-override reference) so files added by other plugins or tsserver are seen.

## Source files

| File                        | Purpose                                                                                        |
| --------------------------- | ---------------------------------------------------------------------------------------------- |
| `src/index.ts`              | Plugin entry point, host overrides, completion proxy                                           |
| `src/inject-runtime.ts`     | Resolves and injects `td-runtime.d.ts`, overrides compiler settings, extracts TD runtime names |
| `src/filter-completions.ts` | Pure completion filtering: blocks ES2020 lib names in `.td` files, TD runtime names elsewhere  |

## Build

The desktop build produces two standalone CJS outputs:

- `node_modules/bgforge-td-plugin/index.js` - loaded by tsserver in VSCode
- `server/out/td-plugin.js` - bundled into `@bgforge/mls-server` for other editors

The same build also produces an ESM browser initializer. The package's `browser` condition and
`@bgforge/td-plugin/browser` select it; the installed `bgforge-td-plugin` package exposes the same condition and
subpath. The standalone server package carries it as `out/td-plugin-browser.mjs`. Its default export accepts
`{ typescript }` and returns the same plugin module as the desktop initializer.
The VSIX includes both entries and the package manifest.

The browser build embeds the ambient declarations and their global-name list. It supplies the runtime through
language-service host snapshots, versions and reads, without a native path or filesystem access. All other
snapshots come from the original host, including unsaved buffers. Compiler settings keep the project's options
and apply the same TD target and library override as the desktop entry. Completion filtering, hover and signature
help use the same declarations and completion rules.

## Tests

```bash
pnpm test:project td-plugin
```
