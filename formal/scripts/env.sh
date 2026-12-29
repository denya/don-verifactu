# Source this before using lake or lean: `. formal/scripts/env.sh`
# It takes LEAN_BIN if set, then the Lean of toolchain.sh if it is there, then PATH.
if [ -n "${BASH_SOURCE:-}" ]; then _self="${BASH_SOURCE[0]}"; else _self="$0"; fi
FORMAL_DIR="$(cd "$(dirname "$_self")/.." && pwd)"
export FORMAL_DIR
if [ -n "${LEAN_BIN:-}" ]; then
  export PATH="$LEAN_BIN:$PATH"
elif [ -d "$FORMAL_DIR/.toolchain/lean/bin" ]; then
  export PATH="$FORMAL_DIR/.toolchain/lean/bin:$PATH"
fi
unset _self
