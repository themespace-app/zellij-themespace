#!/bin/sh
# Builds themespace.wasm, which people and the hub take as it is. With --check it only says whether
# the one that's here is what this makes.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd -P)
cd "$here"
# So that it's the same on every computer.
export RUSTFLAGS="--remap-path-prefix=$here=/themespace --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
cargo build --quiet --locked --release --target wasm32-wasip1
made="${CARGO_TARGET_DIR:-target}/wasm32-wasip1/release/themespace.wasm"
if [ "${1:-}" = --check ]; then cmp "$made" themespace.wasm; else cp "$made" themespace.wasm; fi
