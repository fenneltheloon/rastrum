#!/usr/bin/env bash
# Creates the GitHub release for a tag from the files that release.yml built,
# or replaces the files of one that exists:
#
#   scripts/github-release.sh v0.2.0 DIST [--dry-run]
#
# Every file gets a label that says what it is and which system it is for,
# which the release page shows in place of the file's name. It stops if a
# file is missing, or if there is one that it does not know. --dry-run
# prints the labels and the notes, and publishes nothing.
set -euo pipefail
tag="$1"
dist="$2"
dry="${3:-}"
version="${tag#v}"
repo="${GITHUB_REPOSITORY:-fenneltheloon/rastrum}"
url="https://github.com/$repo/releases/download/$tag"

files=()
labels=()
add() {
  files+=("$1")
  labels+=("$2")
}
editor="rastrum-editor-$version"
cli="rastrum-cli-$version"
add "$editor-windows-x64-setup.exe" "Desktop editor $version: Windows, Intel or AMD (installer)"
add "$editor-windows-arm64-setup.exe" "Desktop editor $version: Windows on ARM (installer)"
add "$editor-macos-apple-silicon.dmg" "Desktop editor $version: macOS, Apple silicon (disk image)"
add "$editor-macos-intel.dmg" "Desktop editor $version: macOS, Intel (disk image)"
add "$editor-linux-x64.deb" "Desktop editor $version: Debian and Ubuntu, Intel or AMD (.deb)"
add "$editor-linux-arm64.deb" "Desktop editor $version: Debian and Ubuntu, ARM (.deb)"
add "$editor-linux-x64.AppImage" "Desktop editor $version: any Linux, Intel or AMD (AppImage)"
add "$editor-linux-arm64.AppImage" "Desktop editor $version: any Linux, ARM (AppImage)"
add "$cli-windows-x64.zip" "rastrum command $version: Windows, Intel or AMD"
add "$cli-windows-arm64.zip" "rastrum command $version: Windows on ARM"
add "$cli-macos-apple-silicon.tar.gz" "rastrum command $version: macOS, Apple silicon"
add "$cli-macos-intel.tar.gz" "rastrum command $version: macOS, Intel"
add "$cli-linux-x64.tar.gz" "rastrum command $version: Linux, Intel or AMD"
add "$cli-linux-arm64.tar.gz" "rastrum command $version: Linux, ARM"
slim="rastrum-cli-slim-$version"
add "$slim-windows-x64.zip" "rastrum command $version, using your Typst: Windows, Intel or AMD"
add "$slim-windows-arm64.zip" "rastrum command $version, using your Typst: Windows on ARM"
add "$slim-macos-apple-silicon.tar.gz" "rastrum command $version, using your Typst: macOS, Apple silicon"
add "$slim-macos-intel.tar.gz" "rastrum command $version, using your Typst: macOS, Intel"
add "$slim-linux-x64.tar.gz" "rastrum command $version, using your Typst: Linux, Intel or AMD"
add "$slim-linux-arm64.tar.gz" "rastrum command $version, using your Typst: Linux, ARM"
# install.sh and install.ps1 find these, and the ones above, by their names in
# SHA256SUMS.txt.
install="rastrum-install-$version"
add "$install-windows-x64.zip" "For install.ps1 $version: Windows, Intel or AMD"
add "$install-windows-arm64.zip" "For install.ps1 $version: Windows on ARM"
add "$install-macos-apple-silicon.tar.gz" "For install.sh $version: macOS, Apple silicon"
add "$install-macos-intel.tar.gz" "For install.sh $version: macOS, Intel"
add "$install-linux-x64.tar.gz" "For install.sh $version: Linux, Intel or AMD"
add "$install-linux-arm64.tar.gz" "For install.sh $version: Linux, ARM"
add "rastrum-typst-package-$version.zip" "Typst package $version"
# install.sh downloads this one from the latest release, by this name.
add "rastrum-docs.tar.gz" "Documentation $version, for reading offline"

bad=0
for f in "${files[@]}"; do
  [ -f "$dist/$f" ] || { echo "missing: $f" >&2; bad=1; }
done
for f in "$dist"/*; do
  f="${f##*/}"
  case " ${files[*]} SHA256SUMS.txt " in
    *" $f "*) ;;
    *) echo "unknown: $f" >&2; bad=1 ;;
  esac
done
[ "$bad" = 0 ] || exit 1

(cd "$dist" && sha256sum "${files[@]}" > SHA256SUMS.txt)
add SHA256SUMS.txt "Checksums (SHA-256) of the files above"

assets=()
for i in "${!files[@]}"; do
  assets+=("$dist/${files[$i]}#${labels[$i]}")
done

link() { echo "[$1]($url/$2)"; }
notes=$(mktemp)
cat > "$notes" <<NOTES
## Desktop editor

Your files, the source and live previews in one window, with the documentation for reading offline.

| System | Download |
| --- | --- |
| Windows | $(link "Intel or AMD" "$editor-windows-x64-setup.exe") (most computers) · $(link "ARM" "$editor-windows-arm64-setup.exe") |
| macOS 11 or later | $(link "Apple silicon" "$editor-macos-apple-silicon.dmg") (M1 and later) · $(link "Intel" "$editor-macos-intel.dmg") |
| Debian, Ubuntu | $(link "Intel or AMD" "$editor-linux-x64.deb") (most computers) · $(link "ARM" "$editor-linux-arm64.deb") |
| Other Linux (AppImage) | $(link "Intel or AMD" "$editor-linux-x64.AppImage") (most computers) · $(link "ARM" "$editor-linux-arm64.AppImage") |

The first time it runs, it offers to install the \`rastrum\` command, the Typst package, fonts and the plugins for other editors too. The installers are not signed yet, so Windows and macOS warn about them: on Windows, choose *More info → Run anyway*; on macOS, open Rastrum once, then allow it under *System Settings → Privacy & Security*.

## \`rastrum\` command

| System | Download |
| --- | --- |
| Windows | $(link "Intel or AMD" "$cli-windows-x64.zip") · $(link "ARM" "$cli-windows-arm64.zip") |
| macOS | $(link "Apple silicon" "$cli-macos-apple-silicon.tar.gz") · $(link "Intel" "$cli-macos-intel.tar.gz") |
| Linux | $(link "Intel or AMD" "$cli-linux-x64.tar.gz") · $(link "ARM" "$cli-linux-arm64.tar.gz") |

Unpack it and put \`rastrum\` (\`rastrum.exe\` on Windows) on your \`PATH\`. The Typst compiler, the Typst package and the fonts are built in. The \`$slim-…\` files are about a quarter of the size and run the Typst (0.15 or later) you have installed. Or install it with Rust: \`cargo install rastrum-cli@$version\`.

From a checkout of the repository, \`./install.sh\` (\`.\\install.ps1\` on Windows) downloads these for you and sets up your other editors.

## Typst package

$(link "rastrum-typst-package-$version.zip" "rastrum-typst-package-$version.zip"), to unpack into your Typst packages folder as \`local/rastrum/$version\`.
NOTES

if [ "$dry" = --dry-run ]; then
  for i in "${!files[@]}"; do echo "${files[$i]}  =>  ${labels[$i]}"; done
  echo
  cat "$notes"
elif gh release view "$tag" > /dev/null 2>&1; then
  gh release upload "$tag" "${assets[@]}" --clobber
else
  gh release create "$tag" "${assets[@]}" --target "$(git rev-parse HEAD)" \
    --title "Rastrum $version" --notes-file "$notes" --generate-notes
fi
