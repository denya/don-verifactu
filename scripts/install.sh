#!/bin/sh
# Installs the released «verifactu» for macOS or Linux into ~/.local/bin, after checking it against the release's SHA256SUMS.
# The sums come from the same release: they catch a broken or altered download, not a release that somebody else made.
#   sh scripts/install.sh                                the latest release
#   VERIFACTU_BIN_DIR=/some/dir sh scripts/install.sh    another folder
# It prints the path of the installed program.
set -eu

base="${VERIFACTU_BASE_URL:-https://github.com/denya/don-verifactu/releases/latest/download}"
bin="${VERIFACTU_BIN_DIR:-$HOME/.local/bin}"

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-musl ;;
  *)
    echo "no released build for $(uname -s) $(uname -m): build it with cargo (see AGENTS.md)" >&2
    exit 1
    ;;
esac
name="verifactu-$target.tar.gz"

dir=$(mktemp -d "${TMPDIR:-/tmp}/verifactu.XXXXXX")
trap 'rm -f "$dir/$name" "$dir/SHA256SUMS" "$dir/verifactu"; rmdir "$dir"' EXIT
if ! curl -fsSL --max-time 300 -o "$dir/$name" "$base/$name"; then
  echo "no release to download at $base: build it with cargo (see AGENTS.md)" >&2
  exit 1
fi
curl -fsSL --max-time 60 -o "$dir/SHA256SUMS" "$base/SHA256SUMS"

wanted=$(awk -v n="$name" '$2 == n || $2 == "*" n { print $1 }' "$dir/SHA256SUMS")
if command -v sha256sum >/dev/null 2>&1; then
  got=$(sha256sum "$dir/$name")
else
  got=$(shasum -a 256 "$dir/$name")
fi
if [ -z "$wanted" ] || [ "${got%% *}" != "$wanted" ]; then
  echo "the checksum of $name does not match SHA256SUMS: nothing installed" >&2
  exit 1
fi

tar -xzf "$dir/$name" -C "$dir" verifactu
mkdir -p "$bin"
chmod 755 "$dir/verifactu"
# A running «verifactu mcp» keeps the old file; the new one takes its name.
mv -f "$dir/verifactu" "$bin/verifactu"
echo "$bin/verifactu"
