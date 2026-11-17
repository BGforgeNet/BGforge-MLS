# Documentation

The index of every document in the repo. Start here.

## For Users

| Document                                                       | Contents                                                                               |
| -------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| [settings.md](settings.md)                                     | All extension/server settings with defaults and per-editor examples                    |
| [editors/](editors/)                                           | Setup guides for Neovim, Emacs, Helix, Zed, Kate, Sublime, JetBrains, Geany, Notepad++ |
| [editors/typescript-plugins.md](editors/typescript-plugins.md) | TSSL/TD TypeScript plugin setup (all editors)                                          |
| [file_associations.md](file_associations.md)                   | Which language or editor opens each file type in VS Code, and how to change it         |
| [themes.md](themes.md)                                         | The BGforge Monokai color theme and the BGforge file icon theme                        |
| [changelog.md](changelog.md)                                   | Release changelog                                                                      |
| [../SECURITY.md](../SECURITY.md)                               | How to report a security vulnerability                                                 |

## For Developers

| Document                                         | Contents                                                                                 |
| ------------------------------------------------ | ---------------------------------------------------------------------------------------- |
| [development.md](development.md)                 | Prerequisites, quick start, everyday commands, verification tiers, CI, debugging         |
| [architecture.md](architecture.md)               | System overview, build pipeline, client/server/CLI structure, packaging                  |
| [browser-transforms.md](browser-transforms.md)   | Portable TD/TBAF workers, virtual workspace snapshots and browser checks                 |
| [lsp-api.md](lsp-api.md)                         | Public LSP commands, conventions layered on standard methods, and integration notes      |
| [../server/INTERNALS.md](../server/INTERNALS.md) | Server internals: provider registry, symbol system, data flow, tree-sitter               |
| [../binary/INTERNALS.md](../binary/INTERNALS.md) | Binary library internals: spec system, external references, format adapters, KEY/BIF     |
| [binary-editor-ui.md](binary-editor-ui.md)       | Binary editor UI: layout schema, render layer, screenshot review brief                   |
| [data-pipeline.md](data-pipeline.md)             | How engine data moves from external sources to runtime JSON, grammars and generated code |
| [todo.md](todo.md)                               | Roadmap / outstanding work                                                               |

## Languages and compilers

| Document                                                             | Contents                                                             |
| -------------------------------------------------------------------- | -------------------------------------------------------------------- |
| [../compilers/README.md](../compilers/README.md)                     | What each compiler is and how they relate                            |
| [../compilers/ssl/README.md](../compilers/ssl/README.md)             | Fallout SSL -> INT compiler; ships the `ssl` CLI                     |
| [../compilers/tssl/README.md](../compilers/tssl/README.md)           | TypeScript -> INT compiler, the `tssl` CLI, and the folib contract   |
| [../compilers/tssl/docs/](../compilers/tssl/docs/)                   | TSSL user guide, writing guide, and SSL-to-TSSL conversion guide     |
| [../compilers/bcs/README.md](../compilers/bcs/README.md)             | Infinity Engine BCS codec and BAF compiler (library only, no CLI)    |
| [../transpilers/README.md](../transpilers/README.md)                 | Transpile library, the `fgtp` CLI, and the transpiler package layout |
| [../transpilers/tbaf/docs/](../transpilers/tbaf/docs/)               | TBAF -> BAF user guide and writing guide                             |
| [../transpilers/td/docs/](../transpilers/td/docs/)                   | TD -> D user guide and writing guide                                 |
| [../plugins/tssl-plugin/README.md](../plugins/tssl-plugin/README.md) | TSSL tsserver plugin source                                          |
| [../plugins/td-plugin/README.md](../plugins/td-plugin/README.md)     | TD tsserver plugin source                                            |
| [../crates/engine-ie/SUBSET.md](../crates/engine-ie/SUBSET.md)       | The TypeScript subset the mod-script engine compiles                 |

## Libraries and packages

| Document                                                                 | Contents                                                                     |
| ------------------------------------------------------------------------ | ---------------------------------------------------------------------------- |
| [../server/README.md](../server/README.md)                               | The server as a published npm package                                        |
| [../binary/README.md](../binary/README.md)                               | Binary library and the `fgbin` CLI (Fallout PRO/MAP, IE ITM/SPL/EFF/CRE/DLG) |
| [../crates/fgimg-cli/README.md](../crates/fgimg-cli/README.md)           | Native image CLI and animation interchange commands                          |
| [../crates/fgtp-cli/README.md](../crates/fgtp-cli/README.md)             | Native TD/TBAF transpiler and its core-only language checks                  |
| [../format/README.md](../format/README.md)                               | Formatter library and the `fgfmt` CLI                                        |
| [../crates/image-core/README.md](../crates/image-core/README.md)         | Image core and host adapters: conversions, PNG/APNG import/export            |
| [../crates/image-ie/README.md](../crates/image-ie/README.md)             | IE images and animation sets: declarations, file layout, cycle bands, facets |
| [../crates/transform-core/README.md](../crates/transform-core/README.md) | Portable TypeScript parsing and asynchronous module snapshots                |
| [../transform-core/README.md](../transform-core/README.md)               | Shared TD/TBAF wasm transport for Node and browser hosts                     |

## Test harnesses

| Document                                                                                                 | Contents                                             |
| -------------------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| [../binary-editor/test/harness/README.md](../binary-editor/test/harness/README.md)                       | Binary-editor webview render harness and its drivers |
| [../binary-editor/test/fixtures/README.md](../binary-editor/test/fixtures/README.md)                     | Where the binary-editor fixtures come from           |
| [../crates/image-core/tests/fixtures/README.md](../crates/image-core/tests/fixtures/README.md)           | Independent PNG wire vector                          |
| [../crates/image-fallout/tests/fixtures/README.md](../crates/image-fallout/tests/fixtures/README.md)     | Independent Fallout image wire vectors               |
| [../crates/image-ie/tests/fixtures/README.md](../crates/image-ie/tests/fixtures/README.md)               | Independent BAM, BAMC and BMP wire vectors           |
| [../transpilers/test/fixtures/oracle/README.md](../transpilers/test/fixtures/oracle/README.md)           | Frozen TD/TBAF sources, results and module behavior  |
| [../client/src/dialog-editor/test/harness/README.md](../client/src/dialog-editor/test/harness/README.md) | Dialog-editor webview harness                        |

## Data, grammars, and assets

| Document                                                                     | Contents                                                         |
| ---------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| [../server/data/README.md](../server/data/README.md)                         | YAML engine-data format for completion and hover                 |
| [../grammars/README.md](../grammars/README.md)                               | Tree-sitter grammars: building, WASM, type generation            |
| [../grammars/](../grammars/)                                                 | `README.md` and `formatter.md` for each of the four LSP grammars |
| [../binary/data/README.md](../binary/data/README.md)                         | Where the generated Fallout 2 pid -> subType table comes from    |
| [../syntaxes/README.md](../syntaxes/README.md)                               | TextMate grammars (YAML source, compiled JSON)                   |
| [../themes/README.md](../themes/README.md)                                   | Color and icon theme sources                                     |
| [../language-configurations/README.md](../language-configurations/README.md) | Brackets, comments, and indentation rules per language           |

## Build, release, and CI

| Document                                       | Contents                                                                                                                                                                                   |
| ---------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [../scripts/README.md](../scripts/README.md)   | Build and test scripts reference                                                                                                                                                           |
| [../scripts/dev-web.md](../scripts/dev-web.md) | Running the extension in code-server (`pnpm dev:web`)                                                                                                                                      |
| [releasing.md](releasing.md)                   | Tag-driven release procedures per stream (extension, libraries, Action)                                                                                                                    |
| [dependencies.md](dependencies.md)             | Dependency bump policy, pinned version constraints and hold rationale                                                                                                                      |
| [ignore-files.md](ignore-files.md)             | What ships in the VSIX and npm tarballs, the oxfmt/oxlint exclusion asymmetry, and the lint rule policy                                                                                    |
| [supply-chain.md](supply-chain.md)             | SBOM/SLSA provenance, CodeQL + Scorecard, and two deliberate non-additions                                                                                                                 |
| [../actions/README.md](../actions/README.md)   | Reusable composite GitHub Actions: shared contract, plus one README each                                                                                                                   |
| [../actions/](../actions/)                     | The per-Action READMEs, and `development.md` for changing them                                                                                                                             |
| Per-package changelogs                         | [binary](../binary/CHANGELOG.md), [format](../format/CHANGELOG.md), [tssl](../compilers/tssl/CHANGELOG.md), [ssl](../compilers/ssl/CHANGELOG.md), [transpile](../transpilers/CHANGELOG.md) |

## Keeping this index complete

"The index of every document in the repo" is a promise, not a description:
`scripts/utils/test/doc-index-complete.test.ts` fails on any tracked `*.md` not listed above, not under a directory
listed above, and not in the test's exclusion map.
