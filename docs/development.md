# Development

How to build, test and debug the repository. [README.md](README.md) indexes every other document, including the
architecture and internals guides.

This project uses `pnpm` exclusively - `pnpm exec <command>`, never `npx`.

TD/TBAF changes are checked against committed frozen outputs in `transpilers/test/fixtures/oracle/`
and `transpilers/test/fixtures/core-reference.json`. Native and wasm tests compare bytes, refusals,
warnings, provenance and source-dialog models with those values. They require no TypeScript evaluator.
Keep the npm CLI's TypeScript check and TSSL's TypeScript path separate from core language validation.

For shared, provisioned external fixtures, `BGFORGE_EXTERNAL_READONLY=1 pnpm test:all` verifies the checkouts and
compares generated outputs without resets, installs or output writes. The fixture dependencies and generated SSL
must already be available; missing prerequisites fail the gate.

## Prerequisites

- **Node.js 24**, the line CI builds and tests on. The published packages declare `engines.node` `>=22`, which is the
  floor for consumers, not the development version.
- **pnpm** at the version pinned by the root `package.json` `packageManager` field.
- **Rust** through rustup, which installs the toolchain, components and targets `rust-toolchain.toml` pins, plus
  **`cargo-deny`** and **`cargo-machete`** on `PATH`, for the workspace under `crates/` and its gate.
- **Network access** for the first `pnpm build:grammar` (tree-sitter downloads its WASI SDK into its own cache), for
  the WeiDU binary `scripts/ensure-weidu.sh` downloads when none is on `PATH`, for the pinned lint binaries
  `pnpm lint:shell` and `pnpm lint:workflows` fetch, for the code-server `pnpm dev:web` downloads into `.dev/` on
  first run, and for `pnpm test:external`.
- **`curl` and `xmllint`** (libxml2) for the script tests: `scripts/utils/test/generate-ksh.test.ts` downloads the KDE
  syntax-highlighting schema and validates the generated Kate bundle against it.
- **`zip`** for `pnpm package` and `pnpm build:editors`.
- **`unzip`** to unpack the WeiDU download `scripts/ensure-weidu.sh` falls back to, and for `pnpm package` and
  `pnpm package:grammars`, which unpack their archives to verify the contents.
- **`xvfb-run`** and the host libraries Electron needs, for `pnpm test:e2e` only.
- **Chromium** for `pnpm test:harness` only: `pnpm exec playwright install chromium`.

## Quick start

```bash
pnpm install
pnpm build:grammar    # tree-sitter WASMs - gitignored, and every build below copies them
pnpm build            # client, server, webviews, TS plugins, CLIs
pnpm test             # dev-loop suite
```

`pnpm build:grammar` is needed again only after a grammar change. There are no git hooks: run `pnpm test` before
pushing. Its first phase is the static checks (lint, format, typecheck, dead code), and it stops at the first
failure - the same phase CI's test step opens with.

## Everyday commands

| Command                                        | For                                                                          |
| ---------------------------------------------- | ---------------------------------------------------------------------------- |
| `pnpm build:dev`                               | The minimal build F5 runs: client, webviews, TS plugins, server              |
| `pnpm watch:client`, `pnpm watch:server`       | Rebuild on change                                                            |
| `pnpm test:project <name> [file filter]`       | One package's tests; names are in each package's vitest config               |
| `pnpm lint`                                    | Every lint pass the gate runs                                                |
| `pnpm exec oxfmt <files>`                      | Format changed files (`--check` to verify only)                              |
| `pnpm lsp-probe <request> <file> <line> <col>` | Ask the built server one LSP request                                         |
| `pnpm ssl-diff <file.ssl>`                     | Compare one SSL construct against the reference compiler                     |
| `pnpm anim-probe <gameDir> <query> <arg>...`   | Ask an Infinity Engine install about an animation                            |
| `pnpm bench:images <samples> <bam>...`         | Measure native BAM table and selected-frame decode ratios                    |
| `pnpm dev:web`                                 | Run the whole extension in code-server ([dev-web.md](../scripts/dev-web.md)) |
| `pnpm test:harness`                            | Mount the real webview bundles in headless Chromium                          |
| `pnpm test:e2e`                                | E2E tests in a real VS Code, after `pnpm build`                              |

When to reach for each probe, and its flags: the "Reach for the right probe" section of [AGENTS.md](../AGENTS.md).

The animation probe and image benchmark use `fgimg`. Build it with
`cargo build --release -p fgimg-cli` before running them. The probe emits native set, member and cycle metadata as JSON.
Image codecs and animation-set semantics live in [image-core](../crates/image-core/README.md),
`image-fallout` and [image-ie](../crates/image-ie/README.md). Their host adapters, browser geometry and behaviour tests
live in `binary-editor/`; run `pnpm test:project binary-editor-image` and
`pnpm test:project binary-editor-animation`. The binary-editor typecheck covers both adapters.
The build and test scripts behind these commands: [scripts/README.md](../scripts/README.md).

## Verification tiers

Cheapest first:

1. `scripts/test-scoped.sh [paths...]` while iterating - maps changed paths (default: uncommitted changes) to the
   affected suites. `--dry-run` prints the plan.
2. `pnpm test` when a change outgrows the scoped suites.
3. `pnpm test:cov <pkg>...` on the packages you touched, once code has moved between files - it is the cheap way
   to find a coverage breach, which otherwise surfaces only at the end of the full gate. See
   `scripts/test-coverage.sh` for why it is a tier of its own.
4. `pnpm build:all` + `pnpm test:all` before submitting, and for anything spanning subsystems or touching shared
   build infra, grammars, transpilers, or the server. Beside it, `scripts/core-gate.sh` is the Rust gate: it covers
   the workspace under `crates/` and the TypeScript built on it, and its header lists the steps.

`pnpm test` is not a close-out gate however green: it enforces no coverage thresholds - `pnpm test:cov`, `test:all`
and CI do - so a change can pass `pnpm test` and still commit a breach. What each command runs and leaves out is in
[scripts/README.md](../scripts/README.md).

`pnpm test:harness` is a tier of its own, outside `test:all`: it is the only check that sees a render, mount, CSP
or layout regression. Run it yourself after a webview change rather than finding out on push. The harness READMEs
cover the individual drivers.

`pnpm test:e2e` is outside `test:all` too; CI runs it on every push.

Every vitest config and suite runs from any working directory; includes and fixture paths are anchored to their own
file. Keep it that way.

## Coverage thresholds

Per-package vitest coverage thresholds reflect the slice of behaviour each package's unit tests are responsible
for, not the package's full execution surface. The values, and each package's exclusions, live in that package's
own vitest config (`coverage.thresholds`). Some packages run intentionally low floors because another layer - a
grammar corpus, a fixture-driven integration suite, a corpus differential - verifies most of their behaviour; each
config says which layer.

Floors are round percentages set a point or two under the measured actuals, not the actuals themselves: a floor
pinned to the exact current figure goes red the first time a refactor shifts a ratio by a fraction, which trains
everyone to edit the number rather than read it. Ratchet upward only on deliberate coverage work - a widened unit
slice, a newly covered path - never as a reflex after an unrelated change moved the figure.

Stryker mutates only the files listed under `mutate` in `stryker.conf.json`, and its thresholds live in the same
file. The reasoning behind that scope is in the header of `.github/workflows/mutation.yml`.

## CI

| Workflow              | Runs on                                      | Runs                                                                                     |
| --------------------- | -------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `build.yml`           | Every push and pull request; `vX.Y.Z` tags   | `pnpm test:all`, build, package; the release steps on a tag; `core-gate.sh` (`core` job) |
| `harness.yml`         | Every push and pull request                  | `pnpm test:harness`                                                                      |
| `codeql.yml`          | Pushes and pull requests to `master`; weekly | CodeQL static analysis                                                                   |
| `scorecard.yml`       | Pushes and pull requests to `master`; weekly | OpenSSF Scorecard                                                                        |
| `mutation.yml`        | Weekly; manual dispatch                      | `pnpm test:mutation`                                                                     |
| `test-node-next.yml`  | Weekly; manual dispatch                      | `pnpm test:all` on the Node "Current" line                                               |
| `publish-library.yml` | `<lib>/vX.Y.Z` tags                          | Build and publish one library, after its test suite ([releasing.md](releasing.md))       |

## Testing against real external files

The `external/` mod trees are gitignored but reproducible - `pnpm test:external` checks them out at pinned refs. So
real-corpus coverage belongs in a committed test, never a throwaway script.

For shared corpus directories, set `BGFORGE_EXTERNAL_READONLY=1` on test commands. Fixture setup verifies that
tracked files and initialized submodules are clean, without cloning or resetting them. The binary suite performs
these checks directly and never invokes the reset entry in this mode. The default reset refuses
directories that resolve outside the current worktree.

The [TLK core corpus gate](../server/test/integration/tlk-core-parity.test.ts) uses `BGFORGE_TLK_CORPUS` for the
parent of `bg2ee`, `bgee` and `tob`, then run `pnpm test:project server-integration tlk-core-parity`. It checks
all 40 localized male/female tables against an independent reader: every strref, raw metadata, unchanged bytes,
encoding views and search results. `BGFORGE_TLK_PARITY_REPORT` optionally appends aggregate counts to an absolute
output path. The same corpus variable enables native unchanged-encoding and append/reuse parity in
[native corpus test](../crates/formats-ie/tests/tlk_corpus.rs). Missing installs skip explicitly; a configured corpus must be complete.

The IDS core corpus gate is `server/test/integration/ids-core-parity.test.ts`. Set `BGFORGE_IE_GAME` to an
install and run `pnpm test:project server-integration ids-core-parity`. It checks every effective resource,
every indexed KEY copy (including backup namespaces), and every loose file, plus the external corpus.
Committed digests preserve the retired reader's last-name, ordered-alias and animation views without game data.
An unknown payload fails instead of silently reducing coverage. Run each available install separately.
Set `BGFORGE_IDS_CORPUS_OUTPUT` to a new absolute scratch file to capture the compared IDS bytes for the native
gate. Then set `BGFORGE_IDS_CORPUS` to that file and run `cargo test -p formats-ie --test ids_corpus -- --nocapture`.
Multiple captures use the platform path separator. The native gate checks the same independent alias digests;
the synthetic Rust cases separately pin the native integer domain. A missing capture reports an explicit skip.
Test setup checks tracked external fixtures without resetting shared checkouts or removing untracked files.

The matching 2DA gate is `two-da-core-parity.test.ts`, selected with `two-da-core-parity`. It checks archive
row names/cells, formatter output, semantic spans and installer minimums zero through three over the same
effective/KEY/loose inventory. The installer digests pin WeiDU's boundary-empty-field behavior at zero minimum.
Independent GemRB and WeiDU readers remain in the existing formatting corpus gate. `binary/test/core/text.test.ts`
compares the compiled text specifications with their files and drives their conformance cases through wasm.

The TRA gate is `tra-core-parity.test.ts`, selected with `pnpm test:project server-integration tra-core-parity`.
It compares independent readers, formatting, edits and installer results through server, CLI and installer
decoding policies. Set `BGFORGE_TRA_CORPUS` to the installed mod tree to require all 1907 local files alongside
the external corpus. `BGFORGE_TRA_PARITY_REPORT` optionally appends counts to an absolute scratch file.
The native installer gate uses the same variable plus `BGFORGE_TRA_EXTERNAL` for the external corpus root:
`cargo test -p formats-ie --test tra_installer`. Without both variables it reports an explicit corpus skip.
The grammar differential and translation-index grammar tests independently pin acceptance and entry ranges.

- Home: `server/test/integration/**`, run by `pnpm test:integration`.
- Helpers: `test/integration/test-helpers.ts` - `FALLOUT_FIXTURES`, `IE_FIXTURES`, `loadFixture`/`loadFixtures`.
- Gate a corpus sweep with `describe.skipIf(files.length === 0)` so it skips cleanly when the corpus is absent.
- Read a sibling first: `integration/weidu-d.test.ts`, `integration/fallout-ssl.test.ts`.
- Never commit copies of gitignored `external/` files as fixtures.

## Public surfaces

Five libraries publish to npm, plus the server package. What holds each contract:

| Surface                                                            | Held by                                                                |
| ------------------------------------------------------------------ | ---------------------------------------------------------------------- |
| `@bgforge/binary` API                                              | `binary/test/public-api.test.ts`                                       |
| `@bgforge/format` API                                              | `format/test/public-api.test.ts`                                       |
| `@bgforge/transpile` API                                           | `transpilers/test/public-api.test.ts` + `transpilers/test/api.test.ts` |
| `@bgforge/ssl` API                                                 | nothing - no test pins it                                              |
| `@bgforge/tssl` API                                                | nothing - no test pins it                                              |
| `@bgforge/mls-server` protocol                                     | [lsp-api.md](lsp-api.md), by convention                                |
| CLI flags and exit codes (`fgbin`, `fgfmt`, `fgtp`, `ssl`, `tssl`) | `pnpm test:cli`                                                        |
| `*.pro.json` snapshot shape                                        | the committed snapshots under `client/testFixture/proto/`              |
| `*.{map,itm,spl,eff,cre,dlg}.json` snapshot shape                  | nothing - no committed snapshot pins it                                |

Where a test pins the surface, adding a public export means extending its list, and removing one fails before
downstream consumers see the break. Each CLI ships from its library's package and shares its version. The JSON
snapshot shape moves with `@bgforge/binary`; until the versioned specification queued in
[todo.md](todo.md) lands, treat any change to `createBinaryJsonSnapshot` output as breaking.

The LSP protocol has nothing behind it but this rule: if a change affects what a client must send, can receive, or
may rely on over LSP or the shared client/server protocol, update [lsp-api.md](lsp-api.md) in the same
change: new requests, notifications, commands or payload fields, changed meaning or encoding of existing parameters,
and behaviour third-party clients must opt into. Architecture docs are not a substitute for the wire-level contract.

## Debugging

Press F5 to launch the Extension Development Host; the server accepts a debugger on port 6009. Server logs go to the
Output panel, "BGforge MLS" channel. For TS plugin logs, set `"typescript.tsserver.log": "verbose"` and check the
Output panel under "TypeScript".
