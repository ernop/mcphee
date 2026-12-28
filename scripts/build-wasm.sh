#!/bin/sh
# Builds mcphee_core.wasm from Rust core/ + wasm/ (zero external wasm-pack dependency).
set -eu
export PATH="$HOME/.cargo/bin:$PATH"
ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"
RUSTUP_HOME_DIR="${RUSTUP_HOME:-$HOME/.rustup}"
export RUSTFLAGS="--remap-path-prefix=$ROOT=/src --remap-path-prefix=$CARGO_HOME_DIR=/cargo --remap-path-prefix=$RUSTUP_HOME_DIR=/rustup --remap-path-prefix=$HOME=/home/builder"

cargo build --locked --release --target wasm32-unknown-unknown -p mcphee-wasm
install -m 0644 "$ROOT/target/wasm32-unknown-unknown/release/mcphee_wasm.wasm" "$ROOT/mcphee_core.wasm"

if grep -aF "$HOME" "$ROOT/mcphee_core.wasm" >/dev/null 2>&1; then
  echo "ERROR: host home path ($HOME) leaked into mcphee_core.wasm!" >&2
  exit 1
fi

ls -lh "$ROOT/mcphee_core.wasm"
