#!/bin/sh
# Build the Typst WebAssembly plugin and copy it into the Typst package.
set -e
cd "$(dirname "$0")/.."
cargo build -p rastrum-plugin --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/rastrum_plugin.wasm typst/rastrum/rastrum.wasm
echo "typst/rastrum/rastrum.wasm updated ($(wc -c < typst/rastrum/rastrum.wasm) bytes)"
