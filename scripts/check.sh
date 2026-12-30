#!/usr/bin/env bash
# What a change must pass before it is pushed; the job «check» of the CI runs this same file.
#
#   scripts/check.sh          the traceability table, formatting, clippy, tests, licences and advisories
#   scripts/check.sh model    also the Lean proofs, and the program against the model
#
# CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 keep a laptop cool. The systems that you do not have are left to the CI.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# The Rust that Cargo.toml promises to support. Another one has other lints.
RUST="$(sed -n 's/^rust-version = "\(.*\)"$/\1/p' Cargo.toml)"
DENY=0.22.3

fail() { echo "ERROR: $*" >&2; exit 1; }
step() { echo "== $*" >&2; "$@"; }

case "${1:-}" in "" | model) ;; *) fail "unknown argument $1" ;; esac
for tool in python3 xmllint openssl pdftotext pdftoppm pdfimages pdffonts; do
  command -v "$tool" >/dev/null || fail "$tool is missing (those named pdf… come with poppler)"
done
export RUSTUP_TOOLCHAIN="$RUST"
{ cargo clippy --version && cargo fmt --version; } >/dev/null 2>&1 ||
  fail "Rust $RUST is missing: rustup toolchain install $RUST --profile minimal -c clippy,rustfmt"

# The released cargo-deny, if the download is the one that is written here: building it takes two minutes and a later Rust.
deny="${CARGO_TARGET_DIR:-target}/tools/cargo-deny-$DENY"
if [ ! -x "$deny" ]; then
  case "$(uname -sm)" in
    "Linux x86_64") name=x86_64-unknown-linux-musl sha256=f035cdae94653ba549241b4ef9e442b35649e9f7f5c1ee462381571763a9ff8c ;;
    "Linux aarch64") name=aarch64-unknown-linux-musl sha256=7058ed596d0c395c793f8b9da2a5f9c1701bcf80988bead0e3774b30fc15b68d ;;
    "Darwin arm64") name=aarch64-apple-darwin sha256=be9bf38764d7b87998a27cd1897e507161bd6ac18fca12609cb292b6853ba4c9 ;;
    *) fail "no checksum here for $(uname -sm): put cargo-deny $DENY at $deny" ;;
  esac
  mkdir -p "$deny.new"
  curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$deny.new/archive" \
    "https://github.com/EmbarkStudios/cargo-deny/releases/download/$DENY/cargo-deny-$DENY-$name.tar.gz"
  echo "$sha256  $deny.new/archive" | shasum -a 256 --check --strict >&2
  tar -xzf "$deny.new/archive" -C "$deny.new" --strip-components 1
  mv "$deny.new/cargo-deny" "$deny"
  rm -r "$deny.new"
fi

# The quickest first.
step python3 formal/scripts/traceability.py
step cargo fmt --check
step "$deny" --locked check
step cargo clippy --locked --all-targets
step cargo test --locked
if [ "${1:-}" = model ]; then
  [ -n "${LEAN_BIN:-}" ] || [ -d formal/.toolchain/lean/bin ] || step ./formal/scripts/toolchain.sh
  step ./formal/scripts/check-proofs.sh
  step ./formal/scripts/diff-test.sh
fi
echo "All checks passed" >&2
