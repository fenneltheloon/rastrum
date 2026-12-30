#!/bin/sh
# Build the web playground (sketch.rastrum-engraver.org) into
# target/website/sketch: static files, for any web server.
set -e
cd "$(dirname "$0")/.."
out=target/website/sketch
# Scores can nest deeply: 8 MB of stack, as the command has.
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="-C link-arg=-zstack-size=8388608" \
  cargo build --locked -p rastrum-web --profile web --target wasm32-unknown-unknown
rm -rf "$out"
mkdir -p "$out/examples"
cp website/sketch/*.html website/sketch/*.css website/sketch/*.js "$out"
cp -r website/shared "$out/shared"
cp assets/logo/rastrum-icon.svg "$out/icon.svg"
cp assets/logo/rastrum-logo-compact.svg "$out/logo.svg"
cp assets/logo/rastrum-logo-compact-dark.svg "$out/logo-dark.svg"
for score in $(sed -n 's/.*data-example="\([a-z]*\)".*/\1/p' website/sketch/index.html); do
  cp "examples/$score.ras" "$out/examples"
done
# (Binaryen's wasm-opt makes this 1% smaller to download: not worth its time.)
cp "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/web/rastrum_web.wasm" "$out/rastrum.wasm"
# For servers that send files compressed beforehand (scripts/build-website.sh
# adds the .gz).
if command -v brotli > /dev/null; then
  brotli -f --best "$out/rastrum.wasm"
fi
ls -l "$out" | awk '/rastrum.wasm/ { print $NF ": " $5 " bytes" }'
