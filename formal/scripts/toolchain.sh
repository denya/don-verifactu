#!/usr/bin/env bash
# Puts the Lean of formal/lean-toolchain under formal/.toolchain, if the download is the one that is written here.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
VERSION=4.37.1
[ "$(cat lean-toolchain)" = "leanprover/lean4:v$VERSION" ] || { echo "ERROR: lean-toolchain asks for another version" >&2; exit 1; }
case "$(uname -sm)" in
  "Linux x86_64") name="lean-$VERSION-linux"; sha256=dd354d8f12414de3ca9c53290c70c38f4272bd6d6c9b659da24fd3438873bea1 ;;
  "Linux aarch64") name="lean-$VERSION-linux_aarch64"; sha256=58a922df91f3ffb084639f0cacc2cf370716c520a41d26c2a4da7e22fc31078f ;;
  "Darwin arm64") name="lean-$VERSION-darwin_aarch64"; sha256=0df6123af7fc756bd9f5688afebf700f1bf6412d997e581b27e341afb45c8a75 ;;
  *) echo "ERROR: no checksum here for $(uname -sm): install Lean $VERSION and set LEAN_BIN" >&2; exit 1 ;;
esac
mkdir -p .toolchain
archive=".toolchain/$name.tar.zst"
curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$archive" \
  "https://github.com/leanprover/lean4/releases/download/v$VERSION/$name.tar.zst"
echo "$sha256  $archive" | shasum -a 256 --check --strict
tar --zstd -xf "$archive" -C .toolchain
ln -sfn "$name" .toolchain/lean
.toolchain/lean/bin/lean --version
