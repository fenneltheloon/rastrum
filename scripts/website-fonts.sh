#!/usr/bin/env bash
# Makes the website's fonts, website/shared/fonts, from assets/fonts: only the
# characters of Latin text and a few signs, as woff2, with every weight in one
# file. Needs Python with `pip install fonttools brotli`.
set -euo pipefail
cd "$(dirname "$0")/.."
out=website/shared/fonts
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"
# Latin, punctuation, arrows, and the flat, natural and sharp signs.
characters="U+0000-017F,U+0218-021B,U+02C6-02DD,U+0394,U+03A9,U+2000-206F,U+20AC,U+2116,U+2122,U+2190-2193,U+2212,U+2260-2265,U+266D-266F"
for name in noto-serif/NotoSerif noto-sans/NotoSans noto-sans-mono/NotoSansMono; do
  file=${name##*/}
  # The subset first: the whole font takes the instancer a lot of memory.
  pyftsubset "assets/fonts/$name[wdth,wght].ttf" --unicodes="$characters" --layout-features='*' --output-file="$work/$file.ttf"
  fonttools varLib.instancer --quiet "$work/$file.ttf" wdth=100 -o "$work/$file-weights.ttf"
  fonttools ttLib.woff2 compress --quiet -o "$out/$file.woff2" "$work/$file-weights.ttf" 2> /dev/null
  cp "assets/fonts/${name%/*}/OFL.txt" "$out/$file-OFL.txt"
done
ls -l "$out"
