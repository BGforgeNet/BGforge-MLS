#!/bin/bash

# Build and publish the standalone LSP server package to npm.
# Usage: ./scripts/publish-server.sh [--dry-run | --build-only]
# Set SKIP_BUILD=1 to skip grammar/data/server build (CI uses this).
#
# Prerequisites:
#   - pnpm install
#   - pnpm login (or NPM_TOKEN set)
#   - @bgforge npm org must exist

set -eu -o pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

cd "$ROOT_DIR"

# shellcheck source=scripts/publish-lib.sh
source "$SCRIPT_DIR/publish-lib.sh"

# No @bgforge/* preflight: the server bundles @bgforge/format and the transpilers into
# server/out/server.js (esbuild externalizes only vscode and esbuild-wasm), and format is a
# devDependency, so the published manifest declares no @bgforge/* runtime dependency. A fresh
# `npm install @bgforge/mls-server` resolves nothing from this repo, so the server publishes
# independently of the library tags.

if [ "${SKIP_BUILD:-}" != "1" ]; then
    echo "=== Building grammars ==="
    pnpm build:grammar

    echo ""
    echo "=== Generating static data ==="
    pnpm generate-data

    echo ""
    echo "=== Building server ==="
    pnpm build:base:server --minify
fi

echo "=== Building the TypeScript language server launcher ==="
bash "$SCRIPT_DIR/build-typescript-server.sh" --minify

if [[ "${1:-}" == "--build-only" ]]; then
    exit 0
fi

do_publish "@bgforge/mls-server" server "$@"
