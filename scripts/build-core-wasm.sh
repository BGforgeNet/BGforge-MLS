#!/bin/bash

# Builds the Rust core for wasm32 (crates/formats-ie-wasm) with the configured wasm profile and copies the module to
# binary/wasm/formats-ie.wasm, where the TypeScript hosts and the smoke test load it. The copy is gitignored and
# built locally.
set -eu -o pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR/.."

cargo build --target wasm32-unknown-unknown --profile wasm-size -p formats-ie-wasm --locked
mkdir -p binary/wasm
cp target/wasm32-unknown-unknown/wasm-size/formats_ie_wasm.wasm binary/wasm/formats-ie.wasm
pnpm exec tsx scripts/embed-core.mts
