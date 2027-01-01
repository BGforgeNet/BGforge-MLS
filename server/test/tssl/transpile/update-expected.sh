#!/bin/bash

# Regenerate expected .ssl output files from the TSSL golden samples.
# Run after an intentional emitter change to refresh the baselines, then review the diff.

set -eu -o pipefail

exec bash "$(dirname "$0")/test.sh" --update-expected
