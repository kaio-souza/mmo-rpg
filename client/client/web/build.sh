#!/bin/sh
# Builds the browser client of a game: ./client/client/web/build.sh GAME_DIR OUT_DIR
# GAME_DIR holds content/ and assets/. OUT_DIR gets index.html, client.js,
# client_bg.wasm and game.bundle: serve it as static files (see docs/web.md).
# `mmo publish` does the same from a game folder.
set -eu
game=${1:?usage: build.sh GAME_DIR OUT_DIR}
out=${2:?usage: build.sh GAME_DIR OUT_DIR}
root=$(cd "$(dirname "$0")/../../.." && pwd)
"$root/client/client/web/build-kit.sh" "$out"
cargo run --manifest-path "$root/Cargo.toml" --locked -q --release -p client-files --bin web-bundle -- \
    "$game/content" "$game/assets" "$out/game.bundle"
