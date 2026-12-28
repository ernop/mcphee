#!/bin/sh
# Builds mcphee_core.wasm from Rust core/ + wasm/ (zero external wasm-pack dependency).
set -e
export PATH="$HOME/.cargo/bin:$PATH"
ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
cargo build --release --target wasm32-unknown-unknown -p mcphee-wasm
cp "$ROOT/target/wasm32-unknown-unknown/release/mcphee_wasm.wasm" "$ROOT/mcphee_core.wasm"
ls -lh "$ROOT/mcphee_core.wasm"
