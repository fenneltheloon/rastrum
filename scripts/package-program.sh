#!/usr/bin/env bash
# Puts a finished program in the archive that a release has it in, with the
# readme and the license:
#
#   scripts/package-program.sh NAME PROGRAM FILE DIST
#   scripts/package-program.sh rastrum-cli-0.2.0-linux-x64 target/release/rastrum rastrum dist
#
# FILE is the program's name in the archive. It is a zip file on Windows and a
# .tar.gz elsewhere. The installer and install.sh unpack them.
set -euo pipefail
name="$1"
program="$2"
file="$3"
mkdir -p "$4"
dist=$(cd "$4" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/$name"
cp "$(dirname "$0")/../README.md" "$(dirname "$0")/../LICENSE" "$work/$name/"
cp "$program" "$work/$name/$file"
cd "$work"
case "$file" in
  *.exe) 7z a -tzip "$name.zip" "$name" > /dev/null; mv "$name.zip" "$dist/" ;;
  *) tar czf "$name.tar.gz" "$name"; mv "$name.tar.gz" "$dist/" ;;
esac
