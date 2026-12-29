#!/usr/bin/env bash
# Builds the model and checks what its proofs rest on and what they say (scripts/Check.lean).
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/env.sh"
cd "$FORMAL_DIR"
lake build --wfail
lake env lean -DwarningAsError=true scripts/Check.lean
