#!/usr/bin/env bash
# Builds the Lean 4 oracle and runs the Rust <-> Lean differential test suite (including negative controls).
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/env.sh"
ROOT_DIR="$(cd "$FORMAL_DIR/.." && pwd)"

cd "$FORMAL_DIR"
lake build verifactu-oracle

cd "$ROOT_DIR"
export VERIFACTU_ORACLE="$FORMAL_DIR/.lake/build/bin/verifactu-oracle"
exec cargo test --locked -p verifactu oracle_diff -- --ignored --nocapture
