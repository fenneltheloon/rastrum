#!/usr/bin/env bash
# Engraves the main page's examples, website/main/examples/*.ras, colours their
# code, and makes its pictures of the large score. Run it after changing an
# example, the grammar or the way the engraver draws, and commit the result:
# the website is built without Rust.
#
#   scripts/website-examples.sh [RASTRUM]     # default: target/release/rastrum
set -euo pipefail
cd "$(dirname "$0")/.."
rastrum=$(realpath "${1:-target/release/rastrum}")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
engrave() { "$rastrum" compile --ignore-system-fonts "$@"; }

# The document's page is not part of what the main page shows.
typst=website/main/examples/typst
{ echo '#set page(width: 130mm, height: auto, margin: 6mm)'
  echo '#set text(font: "Noto Serif", size: 10pt)'
  cat "$typst/document.typ"; } > "$work/document.typ"
engrave "$work/document.typ" -o "$typst/document.svg"

for f in website/main/examples/*.ras "$typst"/*.ras; do
  engrave "$f" -o "${f%.ras}.svg"
done
npm install --prefix website --no-audit --no-fund --silent
node website/highlight.js website/main/examples/*.ras website/main/examples/typst/*.{ras,typ}

# A page of the full score, and the first page of a part score.
engrave examples/passacaglia/score.ras --ppi 120 -o "$work/score.png"
cp "$work/score-5.png" website/main/images/passacaglia-score.png
engrave examples/passacaglia/score.ras --part horn1 --ppi 120 -o "$work/horn.png"
cp "$work/horn.png" website/main/images/passacaglia-horn.png 2> /dev/null || cp "$work/horn-1.png" website/main/images/passacaglia-horn.png
