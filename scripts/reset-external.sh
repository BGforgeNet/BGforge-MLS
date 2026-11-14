#!/bin/bash

# Reset all external repos to their committed state (git checkout .).
# If repos don't exist, clone them first.
# Used before tests that read external files, and for manual cleanup.

set -eu -o pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

# A shared corpus can be read through a symlink, but its tracked files are not owned by this worktree.
if [[ "${BGFORGE_EXTERNAL_READONLY:-0}" == "1" ]]; then
    checked=0
    for dir in "$ROOT_DIR"/external/fallout/*/ "$ROOT_DIR"/external/infinity-engine/*/; do
        if [[ -e "$dir/.git" ]]; then
            if ! git --no-optional-locks -C "$dir" diff --no-ext-diff --no-textconv --quiet HEAD --; then
                echo "External fixture has tracked changes: ${dir#"$ROOT_DIR"/}" >&2
                exit 1
            fi
            git --no-optional-locks -C "$dir" submodule foreach --recursive --quiet 'git --no-optional-locks diff --no-ext-diff --no-textconv --quiet HEAD --'
            checked=$((checked + 1))
        fi
    done
    if [[ "$checked" == "0" ]]; then
        echo "No external repositories are available for read-only verification" >&2
        exit 1
    fi
    echo "External repositories verified read-only"
    exit 0
fi

physical_root="$(cd "$ROOT_DIR" && pwd -P)"
for dir in "$ROOT_DIR"/external/fallout "$ROOT_DIR"/external/infinity-engine "$ROOT_DIR"/external/fallout/*/ "$ROOT_DIR"/external/infinity-engine/*/; do
    if [[ -d "$dir" ]]; then
        physical_dir="$(cd "$dir" && pwd -P)"
        case "$physical_dir" in
            "$physical_root"/*) ;;
            *)
                echo "Refusing to reset external fixtures outside this worktree; use BGFORGE_EXTERNAL_READONLY=1" >&2
                exit 1
                ;;
        esac
    fi
done

# shellcheck source=scripts/external-repos-lib.sh
source "$SCRIPT_DIR/external-repos-lib.sh"

# Clone missing repos first
if [[ -f "$ROOT_DIR/external/fallout.txt" ]]; then
    echo "Cloning missing external repos..."
    clone_repos "$ROOT_DIR/external/fallout.txt" "$ROOT_DIR/external/fallout"
    clone_repos "$ROOT_DIR/external/infinity-engine.txt" "$ROOT_DIR/external/infinity-engine"
fi

# Reset existing repos to clean state
for dir in "$ROOT_DIR"/external/fallout/*/ "$ROOT_DIR"/external/infinity-engine/*/; do
    if [[ -d "$dir/.git" ]]; then
        git -C "$dir" checkout . 2>/dev/null || true
        # Submodule worktrees are separate repos; the checkout above does not
        # touch them, so reset each initialised one as well.
        git -C "$dir" submodule foreach --recursive --quiet 'git checkout . 2>/dev/null || true' 2>/dev/null || true
    fi
done

echo "External repos reset"
