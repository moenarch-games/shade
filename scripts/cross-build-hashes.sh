#!/usr/bin/env bash
# Checks that native and `wasm32` builds forge the same rooms and play them alike: runs shade-sim's
# `forge hashes` natively and as wasm32-wasip1 under Node's WASI (scripts/wasi-run.mjs) and fails at
# the first room or state that differs.
#
#   scripts/cross-build-hashes.sh [FROM TO]    rooms of the store, at every level
#
# Needs Node 20+ and the wasm32-wasip1 target (added here when rustup is there).
set -euo pipefail
cd "$(dirname "$0")/.."

from="${1:-1}"
to="${2:-4}"
out="target/cross-build-hashes"
mkdir -p "$out"

if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx wasm32-wasip1; then
  rustup target add wasm32-wasip1
fi

cargo build --release -p shade-sim --example forge --locked
cargo build --release -p shade-sim --example forge --locked --target wasm32-wasip1

target/release/examples/forge hashes "$from" "$to" >"$out/native.txt"
node --no-warnings scripts/wasi-run.mjs \
  target/wasm32-wasip1/release/examples/forge.wasm hashes "$from" "$to" >"$out/wasm32.txt"
if ! cmp -s "$out/native.txt" "$out/wasm32.txt"; then
  echo "native and wasm32 differ, first at:"
  diff "$out/native.txt" "$out/wasm32.txt" | head -4
  exit 1
fi
echo "native and wasm32 agree on $(wc -l <"$out/native.txt") rooms and their solutions"
