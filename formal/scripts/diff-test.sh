#!/usr/bin/env bash
# Builds the Lean model and lets the program and the model take the same steps (agent/src/tests/model.rs).
# A test that is missing, or that compares nothing, is a failure.
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/env.sh"

TESTS=7

(cd "$FORMAL_DIR" && lake build --wfail verifactu-oracle)
export VERIFACTU_ORACLE="$FORMAL_DIR/.lake/build/bin/verifactu-oracle"
cd "$FORMAL_DIR/.."
out="$FORMAL_DIR/.lake/diff-test.log"
cargo test --locked -p verifactu tests::model -- --ignored --nocapture 2>&1 | tee "$out"

passed="$(sed -n 's/^test result: ok\. \([0-9]*\) passed; 0 failed.*/\1/p' "$out" | awk '{ n += $1 } END { print n + 0 }')"
reports="$(grep -c 'model cases: [1-9][0-9]*$' "$out" || true)"
if [ "$passed" -ne "$TESTS" ] || [ "$reports" -lt "$TESTS" ]; then
  echo "ERROR: expected $TESTS tests that each compare something; $passed passed, $reports compared" >&2
  exit 1
fi
echo "The program and the model agree: $(awk '/model cases: /{ n += $NF } END { print n }' "$out") comparisons in $passed tests"
