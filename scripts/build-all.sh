#!/usr/bin/env bash
# Single-command build & verification for McPhee's unified Rust core, WASM artifact,
# thin JS web shell, Node test suites, and self-contained Firefox add-on.
set -euo pipefail

ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
cd "$ROOT"

echo "=== 1. Rust mcphee-core tests (with harper feature) ==="
cargo test --release --features harper -p mcphee-core

echo "=== 2. Build mcphee_core.wasm (wasm32-unknown-unknown) ==="
sh "$ROOT/scripts/build-wasm.sh"

echo "=== 3. Build mcphee.js + Firefox add-on ==="
sh "$ROOT/personalize-spelling-mcphee/build.sh"

echo "=== 4. Verify bundle freshness, clean lexicon, and Node test suites ==="
npm test

echo "=== All mcphee Rust + WASM + Node checks passed ==="
