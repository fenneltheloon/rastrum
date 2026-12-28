#!/bin/sh
# The Rastrum installer: builds and installs `rastrum`, installs the Typst
# package and the fonts you choose, and sets up your editors. It asks before changing anything.
#
#   ./install.sh                 interactive
#   ./install.sh --yes           no questions: build, Typst package, every editor found
#   ./install.sh --help          every option
set -e
cd "$(dirname "$0")"
if ! command -v cargo >/dev/null 2>&1; then
  echo "Rastrum is built with Rust's cargo, which was not found."
  echo "Install Rust from https://rustup.rs, open a new terminal, and run ./install.sh again."
  exit 1
fi
echo "Building the installer…"
exec cargo run --quiet --locked -p rastrum-install -- "$@"
