#!/bin/sh
# The Rastrum installer: installs `rastrum`, the Typst package and the fonts
# you choose, and sets up your editors. It asks before changing anything, and
# first of all whether to download the latest release, where everything is
# finished, this installer included, or to compile this checkout.
#
#   ./install.sh                 interactive
#   ./install.sh --yes           no questions: rastrum, Typst package, every editor found
#   ./install.sh --compile       compile this checkout, without asking (needs Rust)
#   ./install.sh --help          every option
set -e
cd "$(dirname "$0")"
RASTRUM_REPO=$PWD
export RASTRUM_REPO
releases=${RASTRUM_RELEASES:-https://github.com/fenneltheloon/rastrum/releases}

compile() {
  if ! command -v cargo >/dev/null 2>&1; then
    echo "Compiling Rastrum needs Rust's cargo, which was not found." >&2
    echo "Install Rust from https://rustup.rs, open a new terminal, and run ./install.sh --compile again." >&2
    exit 1
  fi
  echo "Building the installer…"
  exec cargo run --quiet --locked -p rastrum-install -- "$@"
}

# The names of scripts/system-name.sh.
system_name() {
  case "$(uname -s)" in
    Darwin)
      # An Intel shell on Apple silicon says x86_64.
      if [ "$(uname -m)" = arm64 ] || [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then
        echo macos-apple-silicon
      else
        echo macos-intel
      fi ;;
    Linux)
      case "$(uname -m)" in
        x86_64 | amd64) echo linux-x64 ;;
        aarch64 | arm64) echo linux-arm64 ;;
      esac ;;
  esac
}

fetch() {
  if command -v curl >/dev/null 2>&1; then
    curl --fail --location --silent --show-error --retry 3 --connect-timeout 30 --output "$2" "$1"
  elif command -v wget >/dev/null 2>&1; then
    wget -nv -t 3 -T 30 -O "$2" "$1"
  else
    echo "Downloading needs curl or wget, and neither was found." >&2
    return 1
  fi
}

checksum() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}

# Puts the latest release's installer in $work; says why if it cannot.
download() {
  system=$(system_name)
  if [ -z "$system" ]; then
    echo "Releases have no finished programs for this system ($(uname -s), $(uname -m))." >&2
    return 1
  fi
  fetch "$releases/latest/download/SHA256SUMS.txt" "$work/sums" || return 1
  line=$(grep -E "^[0-9a-f]{64} [ *]rastrum-install-[0-9][0-9A-Za-z.+-]*-$system\.tar\.gz\$" "$work/sums" | head -n 1)
  if [ -z "$line" ]; then
    echo "The latest release has no finished installer for this system." >&2
    return 1
  fi
  file=${line#* }
  file=${file#?}
  folder=${file%.tar.gz}
  version=${folder#rastrum-install-}
  version=${version%"-$system"}
  fetch "$releases/download/v$version/$file" "$work/$file" || return 1
  if [ "$(checksum "$work/$file")" != "${line%% *}" ]; then
    echo "The download of $file is damaged (its checksum is wrong): try again." >&2
    return 1
  fi
  tar -xzf "$work/$file" -C "$work" || return 1
  installer=$work/$folder/rastrum-install
  if ! "$installer" --version >/dev/null 2>&1; then
    echo "The release's programs do not run on this system." >&2
    return 1
  fi
}

# Only the interactive installer asks: these options run without it.
ask=
if [ -t 0 ] && [ -t 1 ]; then ask=yes; fi
for arg in "$@"; do
  case "$arg" in
    --compile) compile "$@" ;;
    -y | --yes | --dry-run | --list-* | -h | --help | -V | --version) ask= ;;
  esac
done
if [ -n "$ask" ]; then
  echo "How do you want to install Rastrum?"
  echo "  1) Download the latest release (nothing to compile)"
  if command -v cargo >/dev/null 2>&1; then
    echo "  2) Compile this checkout (takes a few minutes the first time)"
  else
    echo "  2) Compile this checkout (needs Rust, which was not found: https://rustup.rs)"
  fi
  while :; do
    printf "Choose 1 or 2 [1]: "
    read -r answer || exit 1
    case "$answer" in
      "" | 1) break ;;
      2) compile --compile "$@" ;;
    esac
  done
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
echo "Downloading the installer…"
if download; then
  "$installer" "$@"
  exit
fi
echo
if [ -n "$ask" ]; then
  printf "Compile Rastrum from this checkout instead? It needs Rust and takes a few minutes. [y/N] "
  read -r answer || answer=
  case "$answer" in
    [yY]*) rm -rf "$work"; compile --compile "$@" ;;
  esac
else
  echo "To compile Rastrum from this checkout instead, add --compile (needs Rust)." >&2
fi
exit 1
