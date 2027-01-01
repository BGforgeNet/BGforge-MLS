#!/bin/bash

# TSSL transpiler golden tests.
# 1. TypeScript typecheck (source validity)
# 2. Emit SSL and compare it with the expected files (or refresh them with --update-expected)
#
# Layout note: this harness lives one level deeper than the sibling td/tbaf harnesses because
# test/tssl/ already holds the TSSL dialog fixtures, so ROOT walks up four dirs, not three.

set -eu -o pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"
ROOT="$(cd ../../../../ && pwd)"
CLI="$ROOT/compilers/tssl/out/cli.js"

if [[ ! -f "$CLI" ]]; then
    echo "Missing TSSL CLI bundle: $CLI. Run pnpm build:tssl." >&2
    exit 1
fi

# --- Phase 1: TypeScript typecheck ---
echo "=== TSSL TypeScript Check ==="
./typecheck-samples.sh

# --- Phase 2: Transpile and diff ---
echo ""
echo "=== TSSL Transpile Tests ==="

fail=0
pass=0

mkdir -p "$ROOT/tmp"
tmpdir=$(mktemp -d "$ROOT/tmp/server-test-tssl.XXXXXX")
trap 'rm -rf "$tmpdir"' EXIT
samples=(samples/*.tssl)
cp "${samples[@]}" "$tmpdir/"

# The separate TypeScript check above already validates the fixtures against their stubs.
node --no-warnings "$CLI" "$tmpdir" -r --ssl --no-int --no-typecheck -q

if [[ ${1:-} == --update-expected ]]; then
    outputs=()
    for sample in "${samples[@]}"; do
        name=$(basename "$sample" .tssl)
        outputs+=("$tmpdir/${name}.ssl")
        if [[ ! -f "$tmpdir/${name}.ssl" ]]; then
            echo "FAIL: $name (no output produced)" >&2
            exit 1
        fi
    done
    mkdir -p samples-expected
    cp "${outputs[@]}" samples-expected/
    echo "Updated ${#outputs[@]} expected files"
    exit 0
fi

for sample in "${samples[@]}"; do
    name=$(basename "$sample" .tssl)
    expected="samples-expected/${name}.ssl"
    actual="$tmpdir/${name}.ssl"

    if [[ ! -f "$expected" ]]; then
        echo "FAIL: $name (no expected file)"
        fail=$((fail + 1))
        continue
    fi

    if [[ ! -f "$actual" ]]; then
        echo "FAIL: $name (no output produced)"
        fail=$((fail + 1))
        continue
    fi

    # Check output matches expected
    if ! diff -q "$expected" "$actual" >/dev/null 2>&1; then
        echo "FAIL: $name (output mismatch)"
        diff "$expected" "$actual" || true
        fail=$((fail + 1))
        continue
    fi

    echo "PASS: $name"
    pass=$((pass + 1))
done

echo ""
echo "TSSL tests: $pass passed, $fail failed"

if [[ $fail -gt 0 ]]; then
    exit 1
fi
