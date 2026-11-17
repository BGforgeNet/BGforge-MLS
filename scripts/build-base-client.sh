#!/bin/bash

set -eu -o pipefail

# shellcheck source=scripts/esbuild-lib.sh
source "$(dirname "$0")/esbuild-lib.sh"

# Node entry points share the module shipped with the standalone server's files.
core_flags=(--define:CORE_WASM_EXTERNAL=true --inject:./binary/src/core/node-bytes.ts)

# Build client extension bundle. Forwards args (--sourcemap, --minify, --watch) to esbuild.
# The __imu shim is needed because the compiled-script editor loads web-tree-sitter to compile a saved
# script, and its Emscripten glue resolves paths through import.meta.url - which esbuild's CJS output
# otherwise shims to an empty object, so the read is handed undefined and only fails at save time.
esbuild ./client/src/extension.ts \
    --bundle \
    --outfile=client/out/extension.js \
    --external:vscode \
    --format=cjs \
    --platform=node \
    --banner:js="$imu_banner" \
    "$imu_define" \
    "${core_flags[@]}" '--define:CORE_WASM_FILE="../../server/out/formats-ie.wasm"' \
    "$@"

# Binary-editor worker bundle (runs in the extension host via worker_threads).
# The worker reads the same installed core module as the extension host and server.
esbuild ./client/src/binary-editor/worker.ts \
    --bundle \
    --outfile=client/out/binary-editor/worker.js \
    --external:vscode \
    --format=cjs \
    --platform=node \
    "${core_flags[@]}" '--define:CORE_WASM_FILE="../../../server/out/formats-ie.wasm"' \
    "$@"

# Gallery worker bundle (thumbnail decode off the extension host, also via worker_threads).
esbuild ./client/src/gallery/worker.ts \
    --bundle \
    --outfile=client/out/gallery/worker.js \
    --external:vscode \
    --format=cjs \
    --platform=node \
    "${core_flags[@]}" '--define:CORE_WASM_FILE="../../../server/out/formats-ie.wasm"' \
    "$@"

# Browser transforms receive snapshots and wasm bytes from the host, with no Node imports.
esbuild ./client/src/transform/worker.ts \
    --bundle --outfile=client/out/transform/worker.mjs --format=esm --platform=browser "$@"
esbuild ./client/src/transform/index.ts \
    --bundle --outfile=client/out/transform/browser.mjs --format=esm --platform=browser "$@"

# Copy codicons font assets for webview usage
mkdir -p client/out/codicons
cp node_modules/@vscode/codicons/dist/codicon.css \
    node_modules/@vscode/codicons/dist/codicon.ttf \
    client/out/codicons/
