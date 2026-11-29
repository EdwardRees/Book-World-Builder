#!/bin/sh
# Builds the web (wasm) core and runs the wasm-bindgen CLI over it. See WEB.md.
# Output: nodejs -> src-tauri/target/web-pkg; web -> src-tauri/target/web-pkg-web, optimised with wasm-opt when it is
# available, then copied to ../static/wasm under content-hashed names (git-ignored) by scripts/wasm-finish.mjs.
# Usage: web-tests/build.sh [nodejs|web]   (default nodejs, for the node smoke test)
#   WASM_OPT=skip  do not run wasm-opt even if it is installed
set -eu
cd "$(dirname "$0")/.."

TARGET="${1:-nodejs}"
LLVM="${LLVM_PREFIX:-/opt/homebrew/opt/llvm}"
if [ ! -x "$LLVM/bin/clang" ]; then
  echo "A wasm-capable clang is required: brew install llvm (looked in $LLVM/bin/clang)" >&2
  exit 1
fi
export CC_wasm32_unknown_unknown="$LLVM/bin/clang"
export AR_wasm32_unknown_unknown="$LLVM/bin/llvm-ar"

# The web profile (Cargo.toml) is the release profile tuned for size. The nodejs build is only for tests and uses it too,
# so the smoke test runs the same code that ships.
cargo build --lib --target wasm32-unknown-unknown --no-default-features --features web --profile web

# Tools may be on PATH or in wasm-pack's cache (~/Library/Caches/.wasm-pack on macOS, ~/.cache/.wasm-pack on Linux).
for d in "$HOME"/Library/Caches/.wasm-pack/* "$HOME"/.cache/.wasm-pack/*; do
  [ -d "$d" ] || continue
  case "$d" in
    */wasm-bindgen-*) command -v wasm-bindgen >/dev/null 2>&1 || PATH="$PATH:$d" ;;
    */wasm-opt-*) command -v wasm-opt >/dev/null 2>&1 || { [ -x "$d/bin/wasm-opt" ] && PATH="$PATH:$d/bin"; } ;;
  esac
done

# The wasm-bindgen CLI must match the wasm-bindgen version in Cargo.lock.
WANT=$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | grep version | cut -d'"' -f2)
if ! command -v wasm-bindgen >/dev/null 2>&1 || ! wasm-bindgen --version | grep -q "$WANT"; then
  echo "Install the matching CLI: cargo install wasm-bindgen-cli --version $WANT" >&2
  exit 1
fi

OUT=target/web-pkg
[ "$TARGET" = web ] && OUT=target/web-pkg-web
rm -rf "$OUT"
wasm-bindgen --target "$TARGET" --out-dir "$OUT" target/wasm32-unknown-unknown/web/worldforge_lib.wasm
if [ "$TARGET" = nodejs ]; then
  # The repo's root package.json says "type": "module"; the nodejs glue is CommonJS.
  printf '{"type":"commonjs"}\n' > "$OUT/package.json"
fi
if [ "$TARGET" = web ]; then
  WASM="$OUT/worldforge_lib_bg.wasm"
  if [ "${WASM_OPT:-}" = skip ]; then
    echo "wasm-opt skipped (WASM_OPT=skip)"
  elif command -v wasm-opt >/dev/null 2>&1; then
    BEFORE=$(wc -c < "$WASM")
    wasm-opt -Os --all-features "$WASM" -o "$WASM.opt" && mv "$WASM.opt" "$WASM"
    echo "wasm-opt: $BEFORE -> $(wc -c < "$WASM") bytes"
  else
    echo "wasm-opt not found: the wasm is not optimised (about 1.5% larger). Install binaryen (brew install binaryen) or run wasm-pack once to cache it." >&2
  fi
  node ../scripts/wasm-finish.mjs "$OUT" ../static/wasm
fi
ls -l "$OUT"/*.wasm
