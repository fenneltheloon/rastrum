#!/bin/sh
# Copies the files that rastrum-core and rastrum-cli build from, but that live
# outside their crate directories, into each crate's `bundled/` folder, so
# that `cargo package` and `cargo publish` can put them in the .crate files.
#
#   rastrum-core/bundled/bravura         <- assets/bravura
#   rastrum-cli/bundled/fonts            <- assets/fonts
#   rastrum-cli/bundled/typst-package    <- typst/rastrum
#   rastrum-{core,ide,cli}/bundled/LICENSE  <- LICENSE
#
# The build scripts prefer the repository's own copies, so the `bundled/`
# folders (ignored by git) only matter in the published packages.
#
#   scripts/stage-crates.sh           stage the files
#   scripts/stage-crates.sh --clean   remove them again
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
core="$root/crates/rastrum-core/bundled"
ide="$root/crates/rastrum-ide/bundled"
cli="$root/crates/rastrum-cli/bundled"
rm -rf "$core" "$ide" "$cli"
[ "${1:-}" = "--clean" ] && exit 0
mkdir -p "$core" "$ide" "$cli/typst-package"
for d in "$core" "$ide" "$cli"; do cp "$root/LICENSE" "$d/"; done
cp -R "$root/assets/bravura" "$core/bravura"
cp -R "$root/assets/fonts" "$cli/fonts"
for f in lib.typ typst.toml rastrum.wasm rastrum.sublime-syntax; do cp "$root/typst/rastrum/$f" "$cli/typst-package/"; done
echo "staged crates/rastrum-{core,ide,cli}/bundled"
