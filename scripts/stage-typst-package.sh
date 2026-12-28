#!/bin/sh
# Puts the Typst package, as it is published, into <folder>/rastrum/<version>:
# the files of typst/rastrum with the licenses, and with the package's own
# version in the imports its README and comments show, and in the README's
# links to the repository.
#
#   scripts/stage-typst-package.sh <folder>
#
# release.yml zips the result for the GitHub release, and universe.yml
# submits it to Typst Universe.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
src="$root/typst/rastrum"
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$src/typst.toml")
dst="${1:?usage: stage-typst-package.sh <folder>}/rastrum/$version"
rm -rf "$dst"
mkdir -p "$dst/images"
for f in typst.toml rastrum.wasm rastrum.sublime-syntax images/minuet.png; do cp "$src/$f" "$dst/$f"; done
chmod 644 "$dst/rastrum.wasm"
for f in README.md lib.typ; do
  sed "s/@\(local\|preview\)\/rastrum:[0-9][0-9.]*[0-9]/@preview\/rastrum:$version/g; s/rastrum\/tree\/main\//rastrum\/tree\/v$version\//g" "$src/$f" > "$dst/$f"
done
cp "$root/LICENSE" "$dst/LICENSE"
cp "$root/assets/bravura/OFL.txt" "$dst/OFL.txt"
echo "staged $dst"
