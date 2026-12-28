#!/bin/sh
# Puts the Typst package, as it is published, into <folder>/rastrum/<version>:
# the files of typst/rastrum with the licenses, and with the package's own
# version in the imports its README and comments show, and in the README's
# links to the repository.
#
#   scripts/stage-typst-package.sh <folder> [<tag>]
#
# With a tag, the package's code is the tag's, for a release made before the
# package had a README and the rest: those come from this checkout, without
# the functions in the README's table that the release does not have. If
# scripts/universe/<tag>.patch exists, it is applied to the release's lib.typ.
#
# release.yml zips the result for the GitHub release, and universe.yml
# submits it to Typst Universe.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
src="$root/typst/rastrum"
out="${1:?usage: stage-typst-package.sh <folder> [<tag>]}"
tag="${2:-}"

# A code file of the package: `code <file>` prints it, from the tag if given.
code() {
  if [ -n "$tag" ]; then git -C "$root" show "refs/tags/$tag:typst/rastrum/$1"; else cat "$src/$1"; fi
}

manifest=$(code typst.toml)
version=$(printf '%s\n' "$manifest" | sed -n 's/^version *= *"\(.*\)"/\1/p')
dst="$out/rastrum/$version"
rm -rf "$dst"
mkdir -p "$dst/images"
code rastrum.wasm > "$dst/rastrum.wasm"
code lib.typ > "$dst/lib.typ"
if [ -n "$tag" ] && [ -f "$root/scripts/universe/$tag.patch" ]; then
  patch --quiet "$dst/lib.typ" "$root/scripts/universe/$tag.patch"
fi
if grep -q '"rastrum.sublime-syntax"' "$dst/lib.typ"; then code rastrum.sublime-syntax > "$dst/rastrum.sublime-syntax"; fi
sed "s/^version *=.*/version = \"$version\"/" "$src/typst.toml" > "$dst/typst.toml"
cp "$src/images/minuet.png" "$dst/images/"

# The README's table, a function to a row that starts "| `name", without the
# functions lib.typ does not define.
while IFS= read -r line; do
  name=$(printf '%s\n' "$line" | sed -n 's/^| `\([a-z-]*\).*/\1/p')
  if [ -z "$name" ] || grep -q "^#let $name(" "$dst/lib.typ"; then printf '%s\n' "$line"; fi
done < "$src/README.md" > "$dst/README.md"

for f in README.md lib.typ; do
  sed "s/@\(local\|preview\)\/rastrum:[0-9][0-9.]*[0-9]/@preview\/rastrum:$version/g; s/rastrum\/tree\/main\//rastrum\/tree\/v$version\//g" "$dst/$f" > "$dst/tmp"
  mv "$dst/tmp" "$dst/$f"
done
cp "$root/LICENSE" "$dst/LICENSE"
cp "$root/assets/bravura/OFL.txt" "$dst/OFL.txt"
echo "staged $dst"
