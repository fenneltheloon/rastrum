#!/usr/bin/env bash
# Builds the website into target/website, a folder for each address:
#
#   main     rastrum-engraver.org          website/main
#   docs     docs.rastrum-engraver.org     the book, docs/
#   sketch   sketch.rastrum-engraver.org   scripts/build-sketch.sh
#
#   scripts/build-website.sh [main] [docs] [sketch]     # default: all of them
#
# main needs only Python, docs needs shiroa 0.4. Options for website/build.py,
# such as another address for the documentation, go in WEBSITE_OPTIONS.
# See docs/design/website.typ.
set -euo pipefail
cd "$(dirname "$0")/.."
out=target/website
mkdir -p "$out"

for site in "${@:-main docs sketch}"; do
  for name in $site; do
    case "$name" in
      main)
        # shellcheck disable=SC2086
        python3 website/build.py "$out/main" ${WEBSITE_OPTIONS:-} ;;
      docs)
        shiroa build --root . --mode static-html --font-path assets/fonts docs
        rm -rf "$out/docs"
        cp -R docs/book "$out/docs"
        # The notice about cookies, only in the website's copy of the book.
        cp website/shared/cookies.css website/shared/cookies.js "$out/docs"
        find "$out/docs" -name '*.html' -exec \
          perl -0pi -e 's|</head>|<link rel="stylesheet" href="/cookies.css"><script src="/cookies.js"></script></head>|' {} + ;;
      sketch)
        if [ -x scripts/build-sketch.sh ]; then
          scripts/build-sketch.sh
        else
          echo "no playground yet: scripts/build-sketch.sh is missing"
          continue
        fi ;;
      *) echo "no such part of the website: $name" >&2; exit 1 ;;
    esac
    # Compressed once, here, and not again for each visitor.
    find "$out/$name" -type f -size +1k \( -name '*.html' -o -name '*.css' -o -name '*.js' -o -name '*.json' -o -name '*.svg' -o -name '*.wasm' -o -name '*.ttf' -o -name '*.otf' \) -print0 |
      xargs -0 -r -P 4 -n 50 gzip -9 -k -f
    echo "built $out/$name ($(du -sh "$out/$name" | cut -f1))"
  done
done
