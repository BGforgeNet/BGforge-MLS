#!/bin/bash

set -eu -o pipefail

# Build server bundle
# --define replaces import.meta.url references with __imu (defined in --banner).
# Shebang is for npm bin entry; harmless when VSCode spawns via node
# (Node treats #! as a comment in CJS modules).
# See esbuild-lib.sh for rationale on the __imu shim.

# shellcheck source=scripts/esbuild-lib.sh
source "$(dirname "$0")/esbuild-lib.sh"

core_flags=(--define:CORE_WASM_EXTERNAL=true --inject:./binary/src/core/node-bytes.ts '--define:CORE_WASM_FILE="formats-ie.wasm"')

esbuild ./server/src/server.ts --bundle --outfile=server/out/server.js \
    --external:vscode --external:esbuild-wasm --format=cjs --platform=node \
    --banner:js="$imu_banner_with_shebang" \
    "$imu_define" \
    "${core_flags[@]}" \
    "$@"

# The SSL compile worker is a second entry point, not part of the server bundle: a worker thread is
# started from its own file, and it must sit beside server.js because that is where it is looked up.
# No shebang - it is loaded by the Worker constructor, never executed directly.
esbuild ./server/src/fallout-ssl/compile-worker.ts --bundle --outfile=server/out/compile-worker.js \
    --external:vscode --external:esbuild-wasm --format=cjs --platform=node \
    --banner:js="$imu_banner" \
    "$imu_define" \
    "${core_flags[@]}" \
    "$@"

# The shared ts-morph worker, a third entry point for the same reason: a worker thread is started from
# its own file, and it must sit beside server.js because that is where it is looked up. It serves the
# TSSL compiler and the TD/TBAF transpilers both, on two INSTANCES of the one bundle - see
# server/src/worker/ts-morph-worker.ts for why they stay two.
#
# One entry rather than two because ts-morph is ~90% of it either way, and two entries put it in the
# VSIX twice: 1,647,506 + 1,683,335 bytes compressed, a third of a 10.2 MB artifact.
#
# Externalising ts-morph to server/node_modules instead was measured and rejected: worth only ~0.87 MB,
# because these bundles are minified and deflate-compressed while the node_modules copy would ship
# unminified. It would also need package.sh to deref a dependency TREE (pnpm stores @ts-morph/common and
# code-block-writer as siblings of the symlink target, not inside it) and to stop deleting
# server/node_modules/@*/. If the VSIX needs to shrink further, esbuild-wasm's esbuild.wasm is
# 3,785,482 bytes compressed and is the next target.
esbuild ./server/src/worker/ts-morph-worker.ts --bundle --outfile=server/out/ts-morph-worker.js \
    --external:vscode --external:esbuild-wasm --format=cjs --platform=node \
    --banner:js="$imu_banner" \
    "$imu_define" \
    "${core_flags[@]}" \
    "$@"

# The WebAssembly compiler's wrapper. Copied rather than bundled: it is forked as a file. It must sit beside
# server.js, which is where ssl_compiler.ts looks for it - the same relative path that finds it next to the source.
cp server/src/sslc/sslc-wrapper.mjs server/out/

# The extension's Node bundles use this same file. It also travels in the standalone server package.
cp binary/wasm/formats-ie.wasm server/out/formats-ie.wasm

# The compiler itself, copied from its dev dependency into the bundle directory. It is a GitHub-release tarball,
# not a registry package, and pnpm refuses such a dependency inside an installed package by default, so the
# published server carries the files instead of declaring it.
rm -rf server/out/sslc-emscripten-noderawfs
mkdir -p server/out/sslc-emscripten-noderawfs
cp -L server/node_modules/sslc-emscripten-noderawfs/package.json server/node_modules/sslc-emscripten-noderawfs/sslc.mjs \
    server/node_modules/sslc-emscripten-noderawfs/sslc.wasm server/out/sslc-emscripten-noderawfs/

# Copy tree-sitter WASM files
copy_wasm_to server/out

# Diagnostics-only grammars (MSG/TRA): parsed by the server for parse-error
# diagnostics, but unused by the format CLI - so they ship to server/out only and
# are not part of the shared copy_wasm_to helper (which also feeds format/out).
cp grammars/fallout-msg/tree-sitter-fallout_msg.wasm server/out/
cp grammars/weidu-tra/tree-sitter-weidu_tra.wasm server/out/

# Copy TD runtime declarations (used by the TD TypeScript plugin)
cp transpilers/td/src/td-runtime.d.ts server/out/
