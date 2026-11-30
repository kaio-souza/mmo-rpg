#!/bin/sh
# Builds the kit's browser client, the same for every game:
#   ./client/client/web/build-kit.sh [OUT_DIR]   (default target/release/web)
# OUT_DIR gets index.html, client.js and client_bg.wasm; `mmo publish` adds
# a game's game.bundle beside them. Installs the wasm32 target and
# wasm-bindgen-cli (the version in Cargo.lock) when missing.
set -eu
root=$(cd "$(dirname "$0")/../../.." && pwd)
web=$(cd "$(dirname "$0")" && pwd)
out=${1:-$root/target/release/web}
if ! rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
    echo "installing the wasm32 target..."
    rustup target add wasm32-unknown-unknown
fi
want=$(grep -A1 '^name = "wasm-bindgen"$' "$root/Cargo.lock" | sed -n 's/^version = "\(.*\)"/\1/p')
if ! wasm-bindgen --version 2>/dev/null | grep -q "$want"; then
    echo "installing wasm-bindgen-cli $want (a few minutes the first time)..."
    cargo install wasm-bindgen-cli --version "$want" --locked
fi
mkdir -p "$out"
cargo build --manifest-path "$root/Cargo.toml" --locked --release -p client --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir "$out" "$root/target/wasm32-unknown-unknown/release/client.wasm"
cp "$web/index.html" "$out/"
