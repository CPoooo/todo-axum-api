#!/usr/bin/env bash
# Builds the page into browser/dist. It needs the wasm32-unknown-unknown target
# and a wasm-bindgen-cli of the same version as in browser/Cargo.toml.
set -euo pipefail
cd "$(dirname "$0")"

cargo build --locked --package todo-axum-browser --profile browser \
    --target wasm32-unknown-unknown
rm -rf dist
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir dist --out-name api \
    ../target/wasm32-unknown-unknown/browser/todo_axum_browser.wasm
cp page/* dist/
echo "Built browser/dist: $(wc -c < dist/api_bg.wasm) bytes of WebAssembly," \
    "$(gzip -9c dist/api_bg.wasm | wc -c) when compressed"
