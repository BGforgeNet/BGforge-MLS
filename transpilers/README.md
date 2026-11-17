# `@bgforge/transpile`

TypeScript-to-scripting-language transpilers for classic RPG mod development:

- **TBAF** -> Infinity Engine BAF (AI scripts)
- **TD** -> Infinity Engine D (dialog files)

## Install

```bash
pnpm add @bgforge/transpile
# or
npm install @bgforge/transpile
```

Requires Node 22 or newer.

## Usage

### Dispatch by file extension

```ts
import { transpile } from "@bgforge/transpile";

const result = await transpile("mydialog.td", sourceText);
console.log(result.kind); // "td" | "tbaf"
console.log(result.output); // generated script
if (result.kind === "td") {
  console.log(result.warnings); // TD only
}
```

### Call a transpiler directly

```ts
import { tbaf, td } from "@bgforge/transpile";

const baf = await tbaf("script.tbaf", sourceText);
const dResult = await td("dialog.td", sourceText);
```

The named exports use the Rust core through WebAssembly under Node. They keep asynchronous results,
load imported source snapshots from disk, and leave output writes to the caller. The supplied entry
text takes precedence over its saved file.

### Map generated lines back to the source

`tbafWithSourceMap` transpiles exactly as above and additionally returns `sourceMap`: for each 0-based line of the generated file, the absolute path and 0-based line the author wrote it on, or `undefined` for a line the transpiler emitted on its own. `td` already returns a result object, so it carries `sourceMap` without a separate entry point.

```ts
import { tbafWithSourceMap } from "@bgforge/transpile";

const { output, sourceMap } = await tbafWithSourceMap("script.tbaf", sourceText);
const origin = sourceMap[12]; // { file: "/mod/script.tbaf", line: 4 } | undefined
```

This is what lets a caller move an error reported against the generated file onto the line the author can act on - the SSL and WeiDU compilers only ever see the generated output.

### Errors

```ts
import { transpile, UnknownTranspileExtensionError } from "@bgforge/transpile";

try {
  await transpile("file.unknown", "");
} catch (err) {
  if (err instanceof UnknownTranspileExtensionError) {
    // err.message lists accepted extensions
  }
}
```

## `fgtp` CLI

Installing globally exposes the `fgtp` CLI:

```bash
pnpm add -g @bgforge/transpile
```

```
fgtp <file.td|file.tbaf|dir> [--save] [--check] [--no-typecheck] [-r] [-q] [--jobs <n>] [--exclude-from <path>] [--exclude-base <dir>]
```

- `--save` - write the transpiled output alongside the source
  (`.td` -> `.d`, `.tbaf` -> `.baf`)
- `--check` - exit 1 if any output is not up to date
- `--no-typecheck` - transpile without the type check described below
- `-r` - recurse into directories
- `-q` - quiet mode (suppress summary)
- `--jobs <n>` - process a directory's files with N parallel workers
- `--exclude-from <path>` - skip the files listed in `<path>` (`#` comments and blank lines ignored)
- `--exclude-base <dir>` - resolve `--exclude-from` entries against `<dir>` instead of the target

Without `--save`, the transpiled output is printed to stdout.

### Type checking

Each script is type-checked before it is transpiled, and a script with type errors is not transpiled: no output is
written for it and the run exits 1. A name the script does not bind, such as a misspelled engine action, is an error
here rather than text in the generated file. Errors print as `file:line:column: error TS<code>: message`.

The check uses the nearest `tsconfig.json` whose files include the script (its `include` matches `.tbaf` and `.td`),
so its options, `strict` among them, are the mod's own. Where no `tsconfig.json` includes the script, it is checked
with strict defaults, and the run says so once. A project holding `.td` scripts gets the TD API (`begin`, `say`,
`reply`, `goTo`, ...) declared and the editor's ES2020 library, so the command line reports what the editor shows.

Only the script's own errors are reported; errors in the mod's `.ts` modules are for `tsc`. Transpiling from the editor
does not run the check, since the editor shows the same errors as you type.

### TSSL is not here

`.tssl` is compiled by [`@bgforge/tssl`](../compilers/tssl/), which installs its own `tssl` binary. It is
a compiler rather than a transpiler: its default output is Fallout INT bytecode with no intermediate SSL,
and emitting the readable `.ssl` is one option of it (`tssl --ssl`). See
[CHANGELOG](./CHANGELOG.md) 0.3.0 for the migration.

### Native `fgtp`

Build the native command with `cargo build --release -p fgtp-cli`. It uses the same core for TD and TBAF
and needs no Node, game installation or WeiDU. It supports stdout, `--save`, `--check`, recursive directories,
quiet output, parallel jobs and exclusion lists with the same output extensions. Failures and stale checks
exit 1; successful runs exit 0. Warnings and failures go to stderr. A closed output pipe does not interrupt
file writes.

The native command checks TD/TBAF's own rules only. It does not run a full TypeScript type check.
Use the npm command when that check is required; its default remains unchanged. Native `--no-typecheck`
is accepted for command compatibility and does not disable the core's language checks.

## Per-language transpiler guides

- [TBAF](./tbaf/docs/) - TypeScript to Infinity Engine BAF
- [TD](./td/docs/) - TypeScript to Infinity Engine D

## For contributors: package layout

This section describes the repository source, not the published package.

- **One package**: the Node adapters, CLI, common helpers and TD declarations ship as `@bgforge/transpile`.
  The public API is `src/index.ts`. `src/internal.ts` is the second entry point, `@bgforge/transpile/internal`: the
  pipeline, error type, line provenance, output-path mapping, shared parse project, TD warning shape and the
  type-check helpers (which tsconfig.json governs a script, the error it gets) that the BGforge MLS server and the
  TSSL compiler build on. It has no semver promise and ships no type declarations.
- **Type check** (`src/typecheck.ts`): `fgtp`'s, for TBAF and TD. The TSSL compiler has its own program builder
  (`compilers/tssl/src/typecheck.ts`) over the helpers in `common/script-typecheck.ts`. The TD runtime declarations
  it needs ship beside the bundle as `out/td-runtime.d.ts`, copied by the build.
- **Shared pipeline** (`transpilers/common/transpiler-pipeline.ts`): `createTranspiler()` handles extension
  validation and `@tra` tag extraction for TSSL, and never writes to stdout.
- **Core adapters** (`src/core-node.ts`): public TD/TBAF functions load immutable module snapshots and return
  core output, warnings and line provenance. The portable transport is `@bgforge/transform-core`.
  Relative imports probe declaration and source suffixes even when the basename contains dots, such as
  `lib.dialog.ts` or `engine.ids.d.ts`; declarations take precedence over runtime sources.
- **One evaluator**: native and wasm TD/TBAF use the Rust core. Tests compare both against frozen output,
  warnings, refusals, source maps and source-dialog models. No TypeScript evaluator is shipped or required.
  TSSL retains its TypeScript path and resolves imports through its checker.
- **Type-check policy**: npm `fgtp` retains the full TypeScript check by default. Native `fgtp` checks the TD/TBAF
  language rules without Node. Browser workers use the same core with asynchronous workspace snapshots.
- **Per-language IR** in the core: TBAF has condition algebra for BAF `OR` groups; TD has a dialog model,
  state and transition resolution, method-chain parsing and orphan detection.

`transpilers/common/` plays the role the rest of the repo names "shared". The name stays: renaming it would churn
every importer for no functional gain.
