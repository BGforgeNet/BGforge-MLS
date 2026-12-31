#!/bin/bash

set -eu -o pipefail

cd "$(dirname "$0")/.."

# This launcher and its plugins ship with the standalone server package.
pnpm exec esbuild ./server/src/typescript-server.ts --bundle --format=cjs --platform=node \
    --outfile=server/out/typescript-server.js --external:typescript --external:typescript-language-server \
    --banner:js='#!/usr/bin/env node' "$@"
chmod +x server/out/typescript-server.js

pnpm exec esbuild ./plugins/td-plugin/src/index.ts --bundle --format=cjs --platform=node \
    --outfile=server/out/td-plugin.js "$@"
pnpm exec esbuild ./plugins/tssl-plugin/src/index.ts --bundle --format=cjs --platform=node \
    --outfile=server/out/tssl-plugin.js "$@"
