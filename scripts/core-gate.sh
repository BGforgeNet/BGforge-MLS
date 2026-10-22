#!/bin/bash

# Gate for the Rust workspace under crates/: format, lints (native and wasm), tests, docs, dependency policy,
# unused dependencies, then the TypeScript guards that pin the generated spec exports.
set -eu -o pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR/.."

# The BAF grammar's generated parser.c is gitignored; once a crate compiles it, build the grammar first:
# pnpm build:grammar

cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p formats-ie-wasm --target wasm32-unknown-unknown --locked -- -D warnings
# The Node-API addon is a cdylib whose test harness cannot link outside Node: excluded from `cargo test` only,
# by name (with `--workspace`, a default-members exclusion would be overridden).
cargo test --workspace --exclude core-node --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo deny check
cargo machete
pnpm test:scripts
