#!/bin/bash

# Gate for the Rust workspace under crates/: format, lints (native and wasm), the wasm module's build and its smoke
# test against the host boundary, tests, docs, dependency policy, unused dependencies, the guard that pins the spec
# exports under crates/*/spec/ and the generated API to the TypeScript specs, the Node-API addon's build, typecheck
# and tests, then the repo-wide script guards.
set -eu -o pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR/.."

# The pinned toolchain (rust-toolchain.toml) decides the verdict: an environment override would make it depend on
# where the gate runs.
unset RUSTUP_TOOLCHAIN

# The BAF grammar's generated parser.c is gitignored, and scripts-ie compiles it.
pnpm build:grammar
cargo fmt --all --check
cargo build -p scripts-ie --no-default-features --locked
cargo clippy -p scripts-ie --all-targets --no-default-features --locked -- -D warnings
cargo test -p scripts-ie --no-default-features --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p formats-ie-wasm --target wasm32-unknown-unknown --locked -- -D warnings
# Link a script consumer: checking libraries alone misses unresolved grammar scanner symbols.
cargo build --release -p fginstall --locked
# The smoke test skips without the module it loads; the strict flag makes a missing module a failure here.
./scripts/build-core-wasm.sh
MLS_REQUIRE_BUILT_ARTIFACTS=1 pnpm test:project binary-lib core/exports
# The Node-API addon is a cdylib whose test harness cannot link outside Node: excluded from `cargo test` only,
# by name (with `--workspace`, a default-members exclusion would be overridden).
cargo test --workspace --exclude core-node --locked
cargo build -p transform-core --examples --locked
pnpm exec tsc --project transform-core/tsconfig.json
pnpm test:project transform-transport
pnpm exec tsc --project crates/transform-core/tsconfig.json
pnpm test:project transform-core
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo deny check
cargo machete
pnpm test:project binary-lib spec-export
# The addon's TypeScript and its tests need the built addon.
./scripts/build-core-node.sh
pnpm exec tsc --project crates/core-node/tsconfig.json
pnpm exec tsc --project mods/tsconfig.json
pnpm exec tsc --project scripts/parity/tsconfig.json
pnpm test:project core-node
pnpm test:project mods
pnpm test:scripts
