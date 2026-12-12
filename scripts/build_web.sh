#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

PROFILE="${INARI_WASM_PROFILE:-desktop}"
OUT_DIR="app/web/pkg"

# The wasm-bindgen CLI must match the wasm-bindgen crate in Cargo.lock exactly.
WANT="$(cargo metadata --locked --format-version 1 \
  | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "wasm-bindgen"))')"
HAVE="$(wasm-bindgen --version 2>/dev/null | awk '{print $2}' || true)"
if [ "$HAVE" != "$WANT" ]; then
  echo "wasm-bindgen CLI ${HAVE:-not found}, need $WANT: cargo install wasm-bindgen-cli --version $WANT --locked" >&2
  exit 1
fi

# Enable WebAssembly 128-bit SIMD (supported by all modern browsers) to speed up
# neural-network inference and MCTS evaluation.
RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+simd128" \
  cargo build --locked -p inari --profile "$PROFILE" --target wasm32-unknown-unknown

WASM="target/wasm32-unknown-unknown/$PROFILE/inari.wasm"
rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

wasm-bindgen \
  --target web \
  --no-typescript \
  --out-dir "$OUT_DIR" \
  "$WASM"

# Change the worker whenever any offline file changes. The browser installs
# the new cache alongside the old one until the last old tab closes.
VERSION=$(sha256sum app/web/index.html app/web/manifest.webmanifest app/web/icon-*.png \
  "$OUT_DIR/inari.js" "$OUT_DIR/inari_bg.wasm" scripts/service_worker.js | sha256sum | cut -c1-16)
echo "$VERSION" > "$OUT_DIR/version.txt"
sed "s/__VERSION__/$VERSION/g" scripts/service_worker.js > app/web/sw.js

echo "Built web bundle in $OUT_DIR:"
ls -lh "$OUT_DIR"
