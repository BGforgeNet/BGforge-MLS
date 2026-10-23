#!/bin/bash

# Builds the Node-API addon (crates/core-node) and copies it to crates/core-node/core-node.node, the path its
# TypeScript loader requires. The copy is gitignored and built locally.
set -eu -o pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR/.."

cargo build --release -p core-node --locked
case "$(uname -s)" in
    Darwin) lib=target/release/libcore_node.dylib ;;
    *) lib=target/release/libcore_node.so ;;
esac
cp "$lib" crates/core-node/core-node.node
