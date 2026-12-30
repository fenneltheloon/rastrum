#!/usr/bin/env bash
# Engraves the pictures in the README, in docs/images/readme: the first from
# the README's own Rastrum code, the one of a Typst document from its Typst
# code, and the others from examples/.
#
#   scripts/readme-images.sh [RASTRUM]     # default: target/release/rastrum
set -euo pipefail
cd "$(dirname "$0")/.."
rastrum=$(realpath "${1:-target/release/rastrum}")
out=docs/images/readme
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

# The first code block of the README that a line opens.
block() { awk -v first="$1" -v last="$2" '!on && $0 == first { on = 1; next } on && $0 == last { exit } on' README.md; }

engrave() { "$rastrum" compile --ignore-system-fonts "$@"; }

block '```rastrum' '```' > "$work/minuet.ras"
engrave "$work/minuet.ras" --ppi 220 -o "$out/minuet.png"

{ echo '#set page(width: 150mm, height: auto, margin: 6mm)'
  echo '#set text(font: "Noto Serif")'
  block '````typst' '````'; } > "$work/article.typ"
engrave "$work/article.typ" --ppi 220 -o "$out/typst.png"

engrave examples/band.ras --ppi 144 -o "$out/band.png"
engrave examples/chorale.ras --ppi 144 -o "$out/chorale.png"
engrave examples/leadsheet.ras --set page.width=150mm --set page.height=auto --ppi 180 -o "$out/leadsheet.png"

# One page of the large score.
engrave examples/passacaglia/score.ras --ppi 120 -o "$work/page.png"
cp "$work/page-5.png" "$out/passacaglia.png"
