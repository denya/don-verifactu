# Source this before using lake or lean: `. formal/scripts/env.sh`
# Uses LEAN_BIN if set, then a repo-local formal/.toolchain/elan/bin if present, then PATH.
if [ -n "${BASH_SOURCE:-}" ]; then _self="${BASH_SOURCE[0]}"; else _self="$0"; fi
FORMAL_DIR="$(cd "$(dirname "$_self")/.." && pwd)"
export FORMAL_DIR
if [ -n "${LEAN_BIN:-}" ]; then
  export PATH="$LEAN_BIN:$PATH"
elif [ -d "$FORMAL_DIR/.toolchain/elan/bin" ]; then
  export ELAN_HOME="$FORMAL_DIR/.toolchain/elan"
  export LAKE_CACHE_DIR="$FORMAL_DIR/.toolchain/lake-cache"
  export PATH="$ELAN_HOME/bin:$PATH"
fi
unset _self
