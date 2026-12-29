#!/usr/bin/env bash
# Builds Verifactu and verifies that every theorem uses only Lean's standard axioms
# (propext, Classical.choice, Quot.sound) and no `sorry`, `axiom`, `unsafe`, or `partial`.
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/env.sh"
cd "$FORMAL_DIR"

set +e
grep -rnE '^[[:space:]]*((private|protected|noncomputable)[[:space:]]+)*(axiom|unsafe|partial)[[:space:]]' \
  --include='*.lean' Verifactu.lean Verifactu
grep_rc=$?
set -e
if [ "$grep_rc" -eq 0 ]; then
  echo "ERROR: axiom, unsafe, or partial found in Verifactu sources above" >&2
  exit 1
elif [ "$grep_rc" -ne 1 ]; then
  echo "ERROR: grep failed with exit code $grep_rc" >&2
  exit "$grep_rc"
fi

lake build Verifactu
exec lake env lean scripts/Axioms.lean
