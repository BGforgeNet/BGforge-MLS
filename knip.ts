import type { KnipConfig } from "knip";

// knip is held at ~6.25.0: 6.26.0 regressed its .svelte import parsing and
// false-flags genuinely-used deps imported only from .svelte files
// (@xyflow/svelte, bits-ui) as unused. Re-test .svelte dependency detection
// before moving past 6.25.x. Still reproduces on 6.35.1 (re-tested 2026-09-17),
// so the hold is not a stale pin - the two reports are the whole reason for it,
// and silencing them via ignoreDependencies would blind the check for real.
// The range is a TILDE, not a caret: a caret leaves the hold resting on whatever
// the lockfile happens to say, and the next `pnpm update` walks straight past it.

const isProductionKnip = process.argv.includes("--production");

// The published CLIs bundle @bgforge/shared's source, and tsdown leaves its imports of these packages external
// because the bundling package declares them - so that package must keep declaring them, though none of its own
// files import them, and knip reads each workspace's own imports only.
const sharedCliDependencies = ["cac", "diff"];

const config: KnipConfig = {
    rules: {
        types: "error",
        // Knip can't trace enum member access (e.g. DeclarationKind.Set) as usage
        enumMembers: "off",
    },
    // Types reachable only through tsdown-emitted .d.ts surfaces (inferred return
    // types of `arraySpec(...)` in spec modules) must be exported for the
    // published `@bgforge/binary` typings to compile, but knip's per-workspace
    // static analysis can't see them used in source. Mark such exports with a
    // `@public` JSDoc tag and knip treats them as used.
    tags: ["+public"],
    workspaces: {
        ".": {
            // Maintenance scripts started by path - from a shell script under scripts/ or by hand
            // through `pnpm exec tsx` - so nothing imports them and knip cannot derive them from
            // package.json. Listing them individually rather than ignoring scripts/** keeps
            // unused-export detection on everything they reach, scripts/utils/src included.
            entry: [
                "scripts/build-webviews.mjs",
                "scripts/verify-vsix-runtime-deps.mjs",
                "scripts/fallout-update/src/fallout-update.ts",
                "scripts/ie-binary-update/src/main.ts",
                "scripts/ie-update/src/iesdp-update.ts",
                "scripts/utils/src/check-editor-captures.ts",
                "scripts/utils/src/extract-engine-proc-docs.ts",
                "scripts/utils/src/generate-editor-queries.ts",
                "scripts/utils/src/update-ssl-engine-arity.ts",
                // The Node-API addon's TypeScript side, run by scripts/core-gate.sh.
                "crates/core-node/test/*.test.ts",
                // The install comparer, run by hand and by the proof flows.
                "scripts/parity/install-compare.ts",
                "scripts/parity/scripts-dump.ts",
                // The runner imports a mod by the path it is given.
                "mods/run-mod.ts",
                "mods/*/main.ts",
                "mods/test/*.test.ts",
            ],
            // Run only as `pnpm vsce package` inside scripts/package.sh, and knip does not read shell scripts.
            ignoreDependencies: ["@vscode/vsce"],
        },
        client: {
            entry: [
                // esbuild entry points (moved from package.json to scripts/*.sh)
                "src/extension.ts",
                "src/binary-editor/worker.ts",
                "src/gallery/worker.ts",
                "src/binary-editor/webview/main.ts",
                "src/dialog-editor/webview/main.ts",
                "src/image-editor/webview/main.ts",
                "src/gallery/webview/main.ts",
                // test entry points for @vscode/test-electron
                "src/test/runTest.ts",
                "src/test/index.ts",
                "src/test/*.test.ts",
                // vitest unit tests (run via client/vitest.config.mts)
                "test/**/*.test.ts",
                // The dialog-editor render harness: drivers run by path (scripts/test-harness.sh), and the
                // page entry its build.mts hands esbuild as a path. Entries rather than ignored, so the
                // Playwright and esbuild dependencies it alone imports count as used. gen-real-model.ts
                // regenerates real-model.ts and is run by hand.
                "src/dialog-editor/test/harness/*.mts",
                "src/dialog-editor/test/harness/harness-main.ts",
                "src/dialog-editor/test/harness/gen-real-model.ts",
            ],
        },
        server: {
            // vitest.mutation.config.mts is no longer what Stryker drives - the mutation scope moved to
            // binary/ (see stryker.conf.json and the mutation workflow's header for why). It is kept, and
            // kept listed here, so re-pointing the scope back is a one-line config swap rather than a
            // rewrite; without the entry knip reports it as an unused file.
            // src/server.ts has to be listed: knip derives the default entry from the tsconfig, and the
            // explicit `rootDir` there (added so tsgolint can build a program - see that comment) stops
            // the derivation, which drops server.ts and every handler it reaches.
            // Test files are explicit entries because
            // knip's vitest plugin cannot derive them from the config's absolute
            // path.resolve(import.meta.dirname, ...) include globs (made absolute for cwd-independence).
            // ts-morph-worker.ts and fallout-ssl/compile-worker.ts are bundle entries of their own,
            // started by path from the matching client rather than imported, so nothing references them
            // in source. tssl/compile-worker.ts is NOT one: it is reached through ts-morph-worker.ts,
            // which serves it and the transpilers from a single bundle.
            // sslc-wrapper.mjs is the same shape one step further out: the build copies it beside the
            // server bundle and ssl_compiler.ts forks it by path, so it is never imported at all.
            entry: [
                "src/server.ts",
                "vitest.mutation.config.mts",
                "test/**/*.test.ts",
                // Production mode does not read package.json scripts, so the `lsp-probe` script's
                // reference to this file is invisible there and it reports as an unused file. The
                // default run resolves it through that script, where listing it is redundant.
                ...(isProductionKnip ? ["scripts/lsp-probe.mts"] : []),
                "src/fallout-ssl/compile-worker.ts",
                "src/worker/ts-morph-worker.ts",
                "src/sslc/sslc-wrapper.mjs",
            ],
            // Created at runtime by enum-transform.test.ts, may exist during parallel Knip runs
            ignore: [
                "**/*.d.ts",
                // Built JS bundles (knip 6.6+ reports these as unused files otherwise).
                // Pattern is only present when build has run; knip hints "Remove from ignore"
                // before build, but the ignore is still required after build.
                "out/**",
                // Bench files invoked explicitly; not reachable from server.ts entry
                "test/perf/**",
                // Started as a worker thread by path from the worker-client tests, never imported.
                "test/worker/fixtures/**",
                // In production mode test files are not entries, so any non-.test.ts helper under test/
                // (assertion helpers, fixtures) would be reported as an unused file - the whole test tree
                // is irrelevant to production analysis.
                ...(isProductionKnip ? ["src/**", "vitest.integration.config.mts", "test/**"] : []),
            ],
            // esbuild-wasm is required at runtime: the server bundle imports
            // transpilers/common/bundle.ts via filesystem path and externalises
            // esbuild-wasm in scripts/build-base-server.sh, so the dep must be
            // declared directly in server's package.json for strict-pnpm consumers
            // to resolve `require("esbuild-wasm")` from server's node_modules at
            // runtime. Knip's per-workspace static analysis can't see the import
            // chain through the bundled-in non-workspace source.
            // sslc-emscripten-noderawfs is imported by path, never by name: build-base-server.sh copies it into
            // out/ and ssl_compiler.ts hands the forked wrapper its entry.
            ignoreDependencies: ["esbuild-wasm", "sslc-emscripten-noderawfs"],
        },
        "plugins/tssl-plugin": {
            entry: ["src/index.ts", "test/*.test.ts"],
        },
        "plugins/td-plugin": {
            entry: ["src/index.ts", "test/*.test.ts"],
        },
        "compilers/tssl": {
            // The tests are entry points of their own; nothing in src imports them. The CLI needs no
            // entry - knip reads it from the package's `bin`.
            entry: ["test/*.test.ts"],
            // Bench files invoked explicitly; not reachable from any declared entry point.
            ignore: ["test/perf/**"],
            ignoreDependencies: sharedCliDependencies,
        },
        "transpilers/tbaf": {
            entry: ["src/index.ts"],
        },
        "transpilers/td": {
            entry: ["src/index.ts"],
        },
        "transpilers/common": {
            entry: [],
        },
        transpilers: {
            entry: ["test/**/*.test.ts"],
            // esbuild-wasm is listed as a runtime dependency so the published bundle can
            // resolve it from node_modules (it refuses to be inlined - see tsdown.config.ts).
            // Knip sees no TS import within this workspace because the import lives in
            // transpilers/common (a separate workspace); ignoreDependencies suppresses the
            // false-positive "unused dependency" report.
            ignoreDependencies: ["esbuild-wasm", ...sharedCliDependencies],
            // test/fixtures holds bundler inputs, which the tests hand to esbuild as file PATHS rather
            // than importing - so no TS import reaches them and knip reads them as unused files.
            ignore: ["test/fixtures/**"],
        },
        format: {
            entry: ["test/**/*.test.ts"],
            // quick-lru on the same terms, through the shared parser factory.
            ignoreDependencies: [...sharedCliDependencies, "quick-lru"],
        },
        binary: {
            // vitest.mutation.config.ts is referenced from stryker.conf.json (vitest.configFile);
            // knip's Stryker plugin resolves runner/checker package names but not vitest configFile
            // paths, so list it explicitly - same treatment the server's copy had while the mutation
            // scope lived there.
            // test/tools/ holds the spec exporter, run through the root `spec-export` script.
            entry: ["vitest.mutation.config.ts", "test/**/*.test.ts", "test/tools/*.ts"],
            ignoreDependencies: sharedCliDependencies,
        },
        image: {
            entry: ["test/**/*.test.ts"],
        },
        shared: {
            entry: ["**/test/**/*.test.ts"],
            // Spawned as a child process by the --jobs fan-out tests, never imported.
            ignore: ["cli/test/fixtures/**"],
        },
        animation: {
            // The table generator is run by hand via `pnpm exec tsx` against a real install; nothing
            // imports it, and it regenerates checked-in data rather than taking part in the build.
            entry: ["test/**/*.test.ts", "test/tools/*.ts"],
        },
        "compilers/bcs": {
            entry: ["test/**/*.test.ts"],
        },
        "compilers/ssl": {
            // Both suites, since the gcc differential runs from its own config in the close-out phase.
            // The `scripts/*.mts` probes are run by hand through the root scripts of the same name, so
            // nothing imports them.
            entry: ["test/**/*.test.ts", "test/integration/**/*.test.ts", "scripts/*.mts"],
            // gcc is the differential's reference preprocessor - an environment prerequisite for that
            // suite (which skips without it), not a dependency this package can declare.
            ignoreBinaries: ["gcc"],
            // The reference SSL compiler is resolved from the server package rather than declared here,
            // and deliberately so: the codegen differential must run against the compiler the extension
            // actually ships. A second pin in this package could drift from the server's, leaving the
            // differential green against a compiler no user has. The test skips when it is absent.
            ignoreDependencies: ["sslc-emscripten-noderawfs"],
        },
        "binary-editor": {
            // The render harness's drivers run by path (scripts/test-harness.sh), and build.mts hands esbuild
            // its page entries as paths. Entries rather than ignored, so the Playwright, esbuild and Svelte
            // dependencies only the harness imports count as used.
            entry: ["test/**/*.test.ts", "test/harness/*.mts", "test/harness/*-main.ts"],
            // Bench files invoked explicitly; not reachable from any declared entry point. test/fixtures
            // holds fixture data plus standalone generators run via `pnpm exec tsx`, not imported by tests.
            ignore: ["test/perf/**", "test/fixtures/**"],
        },
    },
    ignore: [
        // tree-sitter grammars, not TypeScript
        "grammars/**",
        // external repositories cloned for testing
        "external/**",
        // ambient declarations for the sibling esbuild plugin .mjs files, read by tsc only
        "scripts/*.d.mts",
    ],
    // Host binaries the scripts and their tests spawn: xmllint validates the generated Geany and
    // Notepad++ editor definitions, strings reads capture names out of a Zed binary. Both are
    // environment prerequisites of a hand-run tool, not declarable dependencies.
    ignoreBinaries: ["xmllint", "strings"],
    ignoreDependencies: [
        // icon font used via CSS classes in the dialog-editor webview (e.g. "codicon codicon-references")
        "@vscode/codicons",
        // loaded by remark CLI via --use in package.json scripts, not statically imported
        "remark-validate-links",
    ],
};

export default config;
