#!/bin/bash

set -eu -o pipefail

# Build a TypeScript Language Service Plugin.
# Usage: build-ts-plugin.sh <plugin-name>
#   plugin-name: e.g. tssl-plugin or td-plugin
#
# For VSCode: installs as a local node_modules package so tsserver can load it.
# For npm: bundled into @bgforge/mls-server by publish-server.sh.
# Source lives in plugins/<plugin-name>/src/.

plugin="${1:?Usage: build-ts-plugin.sh <plugin-name>}"

mkdir -p "node_modules/bgforge-${plugin}"
echo "{\"name\":\"bgforge-${plugin}\",\"main\":\"index.js\"}" >"node_modules/bgforge-${plugin}/package.json"

esbuild "./plugins/${plugin}/src/index.ts" \
    --bundle \
    --outfile="node_modules/bgforge-${plugin}/index.js" \
    --format=cjs \
    --platform=node \
    "${@:2}"

if [[ "$plugin" == td-plugin ]]; then
    pnpm exec tsx plugins/td-plugin/build.mts
    cp "node_modules/bgforge-${plugin}/index.js" plugins/td-plugin/dist/index.cjs
    cp transpilers/td/src/td-runtime.d.ts plugins/td-plugin/dist/td-runtime.d.ts
    echo '{"name":"bgforge-td-plugin","main":"index.js","browser":"browser.mjs","exports":{".":{"browser":"./browser.mjs","default":"./index.js"},"./browser":"./browser.mjs"}}' >"node_modules/bgforge-${plugin}/package.json"
fi
