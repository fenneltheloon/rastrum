#!/usr/bin/env bash
# Checks that install.sh (install.ps1 on Windows) installs finished programs:
# makes a release on this computer out of what package.sh built, and installs
# the command, with and without Typst, and the desktop editor from it. Then it
# fetches a version as for a project that is pinned to it.
#
#   scripts/try-install.sh TRIPLE [INSTALLER]
#
# INSTALLER is the rastrum-install to put in the release. For the machines
# that build the installers: on macOS and Windows it installs the editor.
set -euxo pipefail
cd "$(dirname "$0")/.."
target="$1"
exe=""
case "$target" in *windows*) exe=.exe ;; esac
installer="${2:-target/$target/release/rastrum-install$exe}"
system=$(scripts/system-name.sh "$target")
version=9.9.9-test

work=$(mktemp -d)
server=""
trap '[ -z "$server" ] || kill "$server"; rm -rf "$work"' EXIT
files="$work/releases/download/v$version"
mkdir -p "$files" "$work/releases/latest/download"
scripts/package-program.sh "rastrum-install-$version-$system" "$installer" "rastrum-install$exe" "$files"
scripts/package-program.sh "rastrum-cli-$version-$system" "target/rastrum-files/bin/rastrum$exe" "rastrum$exe" "$files"
scripts/package-program.sh "rastrum-cli-slim-$version-$system" "target/rastrum-files/bin/rastrum-slim$exe" "rastrum$exe" "$files"
for f in target/installers/*; do
  case "$f" in
    *-setup.exe) cp "$f" "$files/rastrum-editor-$version-$system-setup.exe" ;;
    *.dmg | *.AppImage) cp "$f" "$files/rastrum-editor-$version-$system.${f##*.}" ;;
  esac
done
sums="$work/releases/latest/download/SHA256SUMS.txt"
(cd "$files" && if command -v sha256sum > /dev/null; then sha256sum -- *; else shasum -a 256 -- *; fi) > "$sums"
cat "$sums"

python=$(command -v python3 || command -v python)
port=8765
"$python" -m http.server "$port" --bind 127.0.0.1 --directory "$work" > "$work/server.log" 2>&1 &
server=$!
for _ in $(seq 30); do curl -sf "http://127.0.0.1:$port/" > /dev/null && break; sleep 1; done
export RASTRUM_RELEASES="http://127.0.0.1:$port/releases"
# Nothing may be compiled: these are found first and fail.
mkdir "$work/no-rust"
for p in cargo rustc rustup; do
  printf '#!/bin/sh\necho "%s was run" >&2\nexit 1\n' "$p" > "$work/no-rust/$p"
  chmod +x "$work/no-rust/$p"
done
export PATH="$work/no-rust:$PATH"

root="$work/root"
install() {
  if [ -n "$exe" ]; then
    powershell -NoProfile -ExecutionPolicy Bypass -File install.ps1 --yes --editors none --no-typst-package --root "$(cygpath -w "$root")" "$@"
  else
    ./install.sh --yes --editors none --no-typst-package --root "$root" "$@"
  fi
}
if [ "$(uname -s)" = Linux ]; then export XDG_DATA_HOME="$work/data"; fi

install --desktop-editor
"$root/bin/rastrum$exe" --version
"$root/bin/rastrum$exe" compile examples/minuet.ras -o "$work/minuet.pdf"
test -s "$work/minuet.pdf"
case "$(uname -s)" in
  Linux)
    test -f "$(dirname "$(readlink "$root/bin/rastrum-editor")")/usr/lib/rastrum-editor/rastrum-files/docs/index.html"
    # Many systems lack these, and the editor does not start without them.
    for lib in libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
      [ -n "$(find -L "$XDG_DATA_HOME/rastrum/desktop-editor/usr/lib" -name "$lib")" ]
    done
    test -f "$XDG_DATA_HOME/applications/rastrum-editor.desktop"
    ;;
  Darwin)
    codesign --verify --verbose /Applications/Rastrum.app
    test -f /Applications/Rastrum.app/Contents/Resources/rastrum-files/docs/index.html
    ;;
  *) test -f "$(cygpath "$LOCALAPPDATA")/Rastrum/rastrum-editor.exe" ;;
esac

# The version that a project is pinned to is fetched, and engraves its score.
own=$("$root/bin/rastrum$exe" --version)
own="${own#rastrum }"
own="${own%$'\r'}"
pinned="$work/releases/download/v$own"
mkdir -p "$pinned"
scripts/package-program.sh "rastrum-cli-$own-$system" "target/rastrum-files/bin/rastrum$exe" "rastrum$exe" "$pinned"
(cd "$pinned" && if command -v sha256sum > /dev/null; then sha256sum -- rastrum-cli-*; else shasum -a 256 -- rastrum-cli-*; fi) > "$work/pinned.txt"
mv "$work/pinned.txt" "$pinned/SHA256SUMS.txt"
export RASTRUM_VERSIONS="$work/versions"
if [ -n "$exe" ]; then RASTRUM_VERSIONS=$(cygpath -w "$RASTRUM_VERSIONS"); fi
"$root/bin/rastrum$exe" versions fetch "$own"
"$work/versions/$own/rastrum$exe" compile examples/minuet.ras -o "$work/pinned.pdf"
test -s "$work/pinned.pdf"

# Again, over the first: the smaller command replaces it, and is what it says.
full=$(wc -c < "$root/bin/rastrum$exe")
if [ -z "$exe" ]; then
  # Enough of a Typst for the installer to find.
  printf '#!/bin/sh\necho "typst 0.15.0"\n' > "$work/no-rust/typst"
  chmod +x "$work/no-rust/typst"
  install --typst system
  [ "$(wc -c < "$root/bin/rastrum$exe")" -lt "$full" ]
fi

# A damaged file is refused, and what is installed stays.
before=$(wc -c < "$root/bin/rastrum$exe")
for f in "$files"/rastrum-cli-*; do echo damaged >> "$f"; done
if install; then echo "a damaged download was installed" >&2; exit 1; fi
[ "$(wc -c < "$root/bin/rastrum$exe")" = "$before" ]
echo "install.sh works"
