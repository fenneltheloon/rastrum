#!/usr/bin/env bash
# Makes the desktop editor's installers for this system, in target/installers:
#
#   crates/rastrum-editor/packaging/package.sh [--target TRIPLE] [FORMAT...]
#
# The formats are those of cargo-packager: dmg on macOS, deb and appimage on
# Linux, nsis on Windows, unless you name others. It needs cargo-packager
# (`cargo install cargo-packager --locked`), shiroa for the offline
# documentation and npm for the VS Code extension; docs/book and
# editors/rastrum.vsix are used as they are when they are already built.
set -euo pipefail
cd "$(dirname "$0")/../../.."

target=""
formats=()
while [ $# -gt 0 ]; do
  case "$1" in
    --target) target="$2"; shift 2 ;;
    *) formats+=("$1"); shift ;;
  esac
done
exe=""
case "$(uname -s)" in
  Darwin) default=(dmg) ;;
  Linux) default=(deb appimage) ;;
  *) default=(nsis); exe=".exe" ;;
esac
[ ${#formats[@]} -gt 0 ] || formats=("${default[@]}")
args=()
out=target/release
if [ -n "$target" ]; then
  args=(--target "$target")
  out="target/$target/release"
fi

files=target/rastrum-files
rm -rf "$files"
mkdir -p "$files/bin" "$files/typst/rastrum" "$files/editors"

# The rastrum command, without and with Typst in it. The second is built along
# with the editor: on its own, it would have Typst compiled once more.
cargo build --release --locked -p rastrum-cli --no-default-features ${args[@]+"${args[@]}"}
cp "$out/rastrum$exe" "$files/bin/rastrum-slim$exe"
cargo build --release --locked -p rastrum-cli -p rastrum-editor ${args[@]+"${args[@]}"}
cp "$out/rastrum$exe" "$files/bin/rastrum$exe"

# The Typst package and the plugins for other editors.
scripts/stage-typst-package.sh target/typst-package-staged > /dev/null
cp -R target/typst-package-staged/rastrum/*/. "$files/typst/rastrum/"
git archive HEAD editors | tar -x -C "$files"
if [ ! -f editors/rastrum.vsix ]; then
  (cd editors/vscode && npm install --no-audit --no-fund && npm run compile && npx --yes @vscode/vsce@3 package --skip-license --out ../rastrum.vsix)
fi
cp editors/rastrum.vsix "$files/editors/"

# The book.
[ -f docs/book/index.html ] || shiroa build --root . --mode static-html --font-path assets/fonts docs
cp -R docs/book "$files/docs"

cp LICENSE "$files/"

# cargo-packager downloads the AppImage's AppRun as a file that only its owner
# can run, which appimagetool now refuses. A file already there is kept.
case " ${formats[*]} " in
  *" appimage "*)
    arch="${target%%-*}"
    arch="${arch:-$(uname -m)}"
    tools="${XDG_CACHE_HOME:-$HOME/.cache}/.cargo-packager/AppImage"
    mkdir -p "$tools"
    [ -f "$tools/AppRun-$arch" ] || curl -sSfL -o "$tools/AppRun-$arch" "https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-$arch"
    chmod 755 "$tools/AppRun-$arch"
    ;;
esac

formats_list=$(IFS=,; echo "${formats[*]}")
cd crates/rastrum-editor
cargo packager --release --formats "$formats_list" ${args[@]+"${args[@]}"}
ls -l ../../target/installers
