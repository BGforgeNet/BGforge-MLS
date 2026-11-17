#!/bin/bash

# Dev-loop test suite: static analysis, unit tests (no coverage), builds, smoke + sample + CLI tests,
# grammars, server integration, and the SSL corpus canary - every category the gate covers, at dev-loop
# depth, so none can break silently until close-out. The close-out gate (coverage thresholds, the
# external-corpus format sweep, the full SSL corpus sweeps, transpile-external) is test-all.sh, which
# drives this script with TEST_COVERAGE=1 / TEST_STOP_AFTER_BUILD=1.
# Uses parallel execution for independent stages to minimize wall time.
# Each parallel job logs to tmp/test-logs/ - silent on success, full output on failure.
set -eu -o pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

cd "$ROOT_DIR"

# Tools are called by bare name, not `pnpm exec`: `pnpm test` has already put node_modules/.bin on PATH, and
# each extra launcher pays the package manager's own startup before the tool runs. Run by path, nothing is on PATH.
command -v vitest >/dev/null || {
    echo "test.sh: node_modules/.bin is not on PATH - run it as 'pnpm test' (or 'pnpm test:all')" >&2
    exit 1
}

# shellcheck source=scripts/timing-lib.sh
source "$SCRIPT_DIR/timing-lib.sh"

LOG_DIR="$ROOT_DIR/tmp/test-logs"
rm -rf "$LOG_DIR"
mkdir -p "$LOG_DIR"

# shellcheck source=scripts/parallel-lib.sh
source "$SCRIPT_DIR/parallel-lib.sh"

# Binary unit tests read external/ fixtures; reset so local drift (e.g. editor
# saves against fixture files) doesn't fail them. Fast when already clean. It also clones a missing repo,
# and Phase 1's script tests read the IESDP checkout, so this one stays ahead of Phase 1.
if [[ "${BGFORGE_EXTERNAL_READONLY:-0}" == "1" ]]; then
    # shellcheck source=scripts/external-repos-lib.sh
    source "$SCRIPT_DIR/external-repos-lib.sh"
    step "Verifying External Repos"
    verify_external_repos "$ROOT_DIR/external"
else
    step "Resetting External Repos"
    "$SCRIPT_DIR/reset-external.sh"
fi

# --- Phase 1: Static analysis + dead code (all independent, run in parallel) ---
# First, so a lint or type error fails the run before any setup the later phases need. This is the only
# pre-push signal: the repository has no git hooks, and CI runs the same phase first.
# Coverage runs are deliberately NOT in this block - see Phase 1.5 for why.
# The webview Playwright harnesses are typechecked now that playwright is a pinned devDep (it resolves in
# CI): the dialog-editor harness under client/src is covered by "Typecheck client"; the binary-editor
# harness needs its own step because binary-editor's package tsconfig is DOM-less and excludes it (the
# harness needs a DOM lib for its in-browser page.evaluate callbacks - see the harness tsconfig). The
# harnesses are RUN in headless Chromium by the separate "Harness" workflow, not here.
# "Typecheck svelte" is this phase's pole, finishing well after everything else. Left as is (2026-09-21):
# scoping it to the components cut its time by under a tenth, because the cost is transpiling them and
# the graph the webviews import, not the .ts files `tsc` already checks; and while it runs alone the box
# does less work, so the wait costs wall time but no CPU.
step "Phase 1: Static Analysis + Dead Code"
parallel \
    "Shell lint" "./scripts/lint-shell.sh" \
    "Workflow lint" "./scripts/lint-workflows.sh" \
    "Typecheck client" "(cd client && tsc --noEmit)" \
    "Typecheck svelte" "pnpm typecheck:svelte" \
    "Typecheck plugins" "(cd plugins/tssl-plugin && tsc --noEmit) && (cd plugins/td-plugin && tsc --noEmit)" \
    "Typecheck server" "(cd server && tsc --noEmit)" \
    "Typecheck binary" "(cd binary && tsc --noEmit)" \
    "Typecheck binary-editor" "(cd binary-editor && tsc --noEmit)" \
    "Typecheck binary-editor harness" "tsc --project binary-editor/test/harness/tsconfig.json" \
    "Typecheck format" "(cd format && tsc --noEmit)" \
    "Typecheck transform transport" "tsc --project transform-core/tsconfig.json" \
    "Typecheck transpilers" "(cd transpilers && tsc --noEmit)" \
    "Typecheck bcs" "(cd compilers/bcs && tsc --noEmit)" \
    "Typecheck ssl" "(cd compilers/ssl && tsc --noEmit)" \
    "Typecheck tssl" "(cd compilers/tssl && tsc --noEmit)" \
    "Typecheck root configs" "tsc --project tsconfig.json" \
    "Oxlint" "oxlint" \
    "Type-aware lint" "pnpm lint:types" \
    "Test lint" "pnpm lint:tests" \
    "Lint scripts" "./scripts/lint-scripts.sh" \
    "Lint md-links" "pnpm lint:md-links" \
    "Format check" "pnpm lint:format" \
    "Script tests" "pnpm test:scripts" \
    "Knip" "knip" \
    "Knip prod" "pnpm knip:prod"

# Build the transpile library bundle before the unit tests so bundle.test.ts can load
# transpilers/out/index.js. The build is quick and must precede the parallel block.
step "Building transpile library bundle"
pnpm build:transpile

# Resolve WeiDU before the unit tests. No WeiDU-backed suite skips without a binary - each provisions one itself -
# so exporting it here lets the parallel phases reuse one path instead of each suite running the provisioning
# script. Cached after the first run.
WEIDU_BIN="$("$SCRIPT_DIR/ensure-weidu.sh")"
export WEIDU_BIN

# --- Phase 1.5: Unit tests ---
# Coverage instrumentation roughly triples the unit-test wall time, so the
# default run skips it for fast dev
# feedback. TEST_COVERAGE=1 (set by test-all.sh) enables it, which is where
# the coverage thresholds are enforced - the close-out/CI gate.
if [[ "${TEST_COVERAGE:-}" == "1" ]]; then
    # Vitest's V8 coverage `.tmp/coverage-N.json` shard race (vitest-dev/vitest
    # #4943, #5903) is scoped to a shared reportsDirectory: it reproduced
    # instantly when the two plugin configs both used the default `coverage`
    # dir, and vanished once every config set a distinct one. With distinct
    # dirs plus `coverage.clean: false` these runs parallelize cleanly
    # (verified over repeated runs); worker caps mirror the no-coverage block.
    # Caps are percentages of the cores (vitest rounds, and clamps to at least one worker): on the
    # 8-core box they were sized on, 38% / 25% / 13% are the 3 / 2 / 1 workers each suite measured
    # best at, and a plain count would oversubscribe a smaller runner instead of capping it.
    step "Phase 1.5: Unit tests + coverage (parallel)"
    parallel \
        "Coverage server" "(cd server && vitest run --coverage --maxWorkers=38%)" \
        "Coverage client" "vitest run --config client/vitest.config.mts --coverage --maxWorkers=25%" \
        "Coverage tssl-plugin" "vitest run --config plugins/tssl-plugin/vitest.config.mts --coverage --maxWorkers=13%" \
        "Coverage td-plugin" "vitest run --config plugins/td-plugin/vitest.config.mts --coverage --maxWorkers=13%" \
        "Coverage transpilers" "vitest run --config transpilers/vitest.config.ts --coverage --maxWorkers=25%" \
        "Coverage format" "vitest run --config format/vitest.config.ts --coverage --maxWorkers=13%" \
        "Coverage binary" "vitest run --config binary/vitest.config.ts --coverage --maxWorkers=38%" \
        "Coverage binary-editor" "vitest run --config binary-editor/vitest.config.ts --coverage --maxWorkers=25%" \
        "Coverage image" "vitest run --config binary-editor/vitest.image.config.ts --coverage --maxWorkers=25%" \
        "Coverage animation" "vitest run --config binary-editor/vitest.animation.config.ts --coverage --maxWorkers=25%" \
        "Coverage bcs" "vitest run --config compilers/bcs/vitest.config.ts --coverage --maxWorkers=13%" \
        "Coverage ssl" "vitest run --config compilers/ssl/vitest.config.ts --coverage --maxWorkers=13%" \
        "Coverage tssl" "vitest run --config compilers/tssl/vitest.config.ts --coverage --maxWorkers=13%" \
        "Coverage shared" "vitest run --config shared/vitest.config.ts --coverage --maxWorkers=13%"
else
    # Without coverage the .tmp shard race above does not apply, so the runs
    # parallelize; each is capped with --maxWorkers because ten uncapped
    # vitest worker pools oversubscribe the CPU badly enough to time out the
    # client worker-integration tests (spawned child workers starve). Caps are
    # sized to each suite's measured weight (binary and server are the heavy
    # ones); the small suites finish early and free their slots. Percentages
    # for the reason given in the coverage block above.
    step "Phase 1.5: Unit tests (parallel, no coverage)"
    parallel \
        "Unit server" "(cd server && vitest run --maxWorkers=38%)" \
        "Unit client" "vitest run --config client/vitest.config.mts --maxWorkers=25%" \
        "Unit tssl-plugin" "vitest run --config plugins/tssl-plugin/vitest.config.mts --maxWorkers=13%" \
        "Unit td-plugin" "vitest run --config plugins/td-plugin/vitest.config.mts --maxWorkers=13%" \
        "Unit transpilers" "vitest run --config transpilers/vitest.config.ts --maxWorkers=25%" \
        "Unit format" "vitest run --config format/vitest.config.ts --maxWorkers=13%" \
        "Unit binary" "vitest run --config binary/vitest.config.ts --maxWorkers=38%" \
        "Unit binary-editor" "vitest run --config binary-editor/vitest.config.ts --maxWorkers=25%" \
        "Unit image" "vitest run --config binary-editor/vitest.image.config.ts --maxWorkers=25%" \
        "Unit animation" "vitest run --config binary-editor/vitest.animation.config.ts --maxWorkers=25%" \
        "Unit bcs" "vitest run --config compilers/bcs/vitest.config.ts --maxWorkers=13%" \
        "Unit ssl" "vitest run --config compilers/ssl/vitest.config.ts --maxWorkers=13%" \
        "Unit tssl" "vitest run --config compilers/tssl/vitest.config.ts --maxWorkers=13%" \
        "Unit shared" "vitest run --config shared/vitest.config.ts --maxWorkers=13%"
fi

# --- Phase 2: Builds (server and CLIs in parallel, independent of each other) ---
step "Phase 2: Building Server + CLIs"
parallel \
    "Server bundle" "$SCRIPT_DIR/build-base-server.sh" \
    "Format CLI" "pnpm --filter @bgforge/format build" \
    "Binary CLI" "pnpm --filter @bgforge/binary build" \
    "SSL CLI" "pnpm --filter @bgforge/ssl build" \
    "TSSL CLI" "pnpm --filter @bgforge/tssl build"

# Writes external/, so it runs here: once the tssl CLI exists, and before Phase 3, whose jobs only read it.
step "Generating the mods' .ssl from .tssl"
"$SCRIPT_DIR/generate-external-ssl.sh"

# Support early exit for test-all.sh (runs its own Phase 3 with extended tests interleaved)
if [[ "${TEST_STOP_AFTER_BUILD:-}" == "1" ]]; then
    timing_summary "Phases 1-2 passed (build-only mode)"
    exit 0
fi

# --- Phase 3: Tests that need builds (all in parallel) ---
# Every category the close-out gate covers is represented here at dev-loop depth: grammars whole, server
# integration whole, and the SSL corpus as its 24-script canary, which states its own denominator so a
# green here cannot read as a swept corpus. Close-out keeps the full corpus sweeps and
# transpile-external, plus the format/idempotency sweep.
#
# Every job in this block READS external/ and none writes it, which is what lets them run together.
# transpile-external is the only suite that writes there, and it stays in test-all.sh, alone. Adding a
# job here that writes external/ breaks every other job in the block.
step "Phase 3: Smoke + Samples + CLI + Grammars + Integration + Corpus canary"
parallel \
    "Smoke test" "(cd server && vitest run --config vitest.smoke.config.mts)" \
    "Sample + CLI tests" "./server/test/td/test.sh && ./server/test/tbaf/test.sh && pnpm test:cli" \
    "Grammar tests" "SKIP_FORMAT_BUILD=1 ./scripts/test-grammars.sh" \
    "Server integration" "(cd server && vitest run --config vitest.integration.config.mts)" \
    "Corpus canary" "vitest run --config compilers/ssl/vitest.integration.config.ts corpus-smoke"

timing_summary "All tests passed"
