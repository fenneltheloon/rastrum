#!/usr/bin/env bash
# The name of a system in the files of a release, for people to know theirs:
#
#   scripts/system-name.sh aarch64-apple-darwin     # macos-apple-silicon
set -euo pipefail
case "$1" in
  x86_64-pc-windows-msvc) echo windows-x64 ;;
  aarch64-pc-windows-msvc) echo windows-arm64 ;;
  aarch64-apple-darwin) echo macos-apple-silicon ;;
  x86_64-apple-darwin) echo macos-intel ;;
  x86_64-unknown-linux-gnu) echo linux-x64 ;;
  aarch64-unknown-linux-gnu) echo linux-arm64 ;;
  *) echo "no name for $1" >&2; exit 1 ;;
esac
