#!/bin/sh
# One command from a clone to a test invoice and its PDF, with made-up data: no certificate, no window, nothing sent.
# For any machine, a cloud one included. It keeps everything under target/trial and touches no installation of yours.
set -eu
cd "$(dirname "$0")/.."

cargo build --release --locked -p verifactu
program="${CARGO_TARGET_DIR:-target}/release/verifactu"

export VERIFACTU_HOME="$PWD/target/trial"
unset VERIFACTU_CERTIFICATE_FROM_ENV
# A second run finds it set up already.
"$program" setup <contracts/setup.example.json >/dev/null || true
"$program" issue --no-send <contracts/issue.example.json
