#!/bin/sh
# Builds the web (wasm) core and runs the wasm-bindgen CLI over it. See WEB.md.
# Output: nodejs -> src-tauri/target/web-pkg; web -> src-tauri/target/web-pkg-web, copied to ../static/wasm for the
# browser UI (git-ignored).
# Usage: web-tests/build.sh [nodejs|web]   (default nodejs, for the node smoke test)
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

cargo build --lib --target wasm32-unknown-unknown --no-default-features --features web --release

# The wasm-bindgen CLI must match the wasm-bindgen version in Cargo.lock.
WANT=$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | grep version | cut -d'"' -f2)
if ! command -v wasm-bindgen >/dev/null 2>&1 || ! wasm-bindgen --version | grep -q "$WANT"; then
  echo "Install the matching CLI: cargo install wasm-bindgen-cli --version $WANT" >&2
  exit 1
fi

OUT=target/web-pkg
[ "$TARGET" = web ] && OUT=target/web-pkg-web
rm -rf "$OUT"
wasm-bindgen --target "$TARGET" --out-dir "$OUT" target/wasm32-unknown-unknown/release/worldforge_lib.wasm
if [ "$TARGET" = nodejs ]; then
  # The repo's root package.json says "type": "module"; the nodejs glue is CommonJS.
  printf '{"type":"commonjs"}\n' > "$OUT/package.json"
fi
if [ "$TARGET" = web ]; then
  rm -rf ../static/wasm
  mkdir -p ../static/wasm
  cp "$OUT"/worldforge_lib.js "$OUT"/worldforge_lib_bg.wasm ../static/wasm/
  echo "Copied to static/wasm"
fi
ls -l "$OUT"/*.wasm
