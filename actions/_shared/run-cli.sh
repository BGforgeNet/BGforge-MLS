#!/bin/bash

# Run the action's CLI on each path in LIST. CHECK_MODE="true" picks --check
# (verify-only, exit non-zero on the first offending file); anything else picks
# --save (write the result). Shared by the binary, format and transpile actions.
# Inputs (env): CLI (fgbin|fgfmt|fgtp), LIST, COUNT, CHECK_MODE, optional TYPECHECK for fgtp
set -euo pipefail

if [[ "$COUNT" == "0" ]]; then
    echo "No files to process."
    exit 0
fi

flag="--save"
if [[ "$CHECK_MODE" == "true" ]]; then
    flag="--check"
fi

args=("$flag")
if [[ "$CLI" == "fgtp" && "${TYPECHECK:-true}" == "false" ]]; then
    args+=(--no-typecheck)
fi

while IFS= read -r f; do
    [[ -z "$f" ]] && continue
    "$CLI" "$f" "${args[@]}"
done <"$LIST"
