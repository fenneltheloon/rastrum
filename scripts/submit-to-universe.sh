#!/bin/sh
# Submits a staged Typst package to Typst Universe, which takes packages as
# pull requests to github.com/typst/packages: pushes the package to a branch
# of your fork of that repository, then opens the pull request.
#
#   scripts/stage-typst-package.sh pkg
#   GH_TOKEN=... scripts/submit-to-universe.sh pkg
#
# The first version of a package is not submitted by the script: its pull
# request has a checklist for the author, so the script pushes the branch and
# prints a link that opens the pull request form. Run again for the same
# version, it updates the branch, and with it the open pull request.
#
# GH_TOKEN is a classic personal access token with the public_repo scope
# (fine-grained tokens cannot open pull requests in other people's
# repositories). The fork is <owner of the token>/packages; set UNIVERSE_FORK
# if it has another name. See docs/design/releasing.typ.
set -eu
upstream=typst/packages
dir=$(cd "${1:?usage: submit-to-universe.sh <folder>}" && pwd)
version=$(ls "$dir/rastrum")
branch="rastrum-$version"
path="packages/preview/rastrum/$version"
release="https://github.com/fenneltheloon/rastrum/releases/tag/v$version"

# To the log, and to the run's summary page on GitHub Actions.
say() {
  echo "$1"
  if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then echo "$1" >> "$GITHUB_STEP_SUMMARY"; fi
}

# Whether a folder exists in typst/packages. Anything but yes or "not found"
# stops the script, so a network error is not taken for a new package.
published() {
  if out=$(gh api "repos/$upstream/contents/$1" --silent 2>&1); then return 0; fi
  case "$out" in *"HTTP 404"*) return 1 ;; esac
  echo "cannot look up $1 in $upstream: $out" >&2
  exit 1
}

if published "$path"; then
  say "rastrum $version is already on Typst Universe."
  exit 0
fi

login=$(gh api user --jq .login)
id=$(gh api user --jq .id)
fork="${UNIVERSE_FORK:-$login/packages}"
owner="${fork%%/*}"
if [ "$(gh api "repos/$fork" --jq .parent.full_name)" != "$upstream" ]; then
  echo "$fork is not a fork of $upstream" >&2
  exit 1
fi

# The branch starts from the fork's own main. It only adds a folder, so it
# does not matter if that main is behind typst/packages.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git() { command git -c credential.helper= -c credential.helper='!gh auth git-credential' "$@"; }
git clone --quiet --depth 1 --no-checkout --filter=tree:0 "https://github.com/$fork" "$work"
cd "$work"
git sparse-checkout set packages/preview/rastrum
git checkout --quiet -B "$branch"
rm -rf "$path"
mkdir -p "$(dirname "$path")"
cp -R "$dir/rastrum/$version" "$path"
git add --force "$path"
git -c user.name="$login" -c user.email="$id+$login@users.noreply.github.com" \
  commit --quiet -m "rastrum:$version"
git push --quiet --force origin "HEAD:refs/heads/$branch"
say "Pushed rastrum $version to the branch \`$branch\` of $fork."

title="rastrum:$version"
open=$(gh api -X GET "repos/$upstream/pulls" -f state=open -f head="$owner:$branch" --jq '.[0].html_url // empty')
if [ -n "$open" ]; then
  say "Updated the open pull request: $open"
  exit 0
fi

form="https://github.com/$upstream/compare/main...$owner:$branch?expand=1&title=$title"
if ! published packages/preview/rastrum; then
  say "This is the first version for Typst Universe. Fill in the checklist and open its pull request here: $form"
  exit 0
fi

body="Update of \`rastrum\`, which engraves sheet music from a text markup, to $version.

What changed: $release"
if url=$(gh api "repos/$upstream/pulls" -f title="$title" -f head="$owner:$branch" -f base=main -f body="$body" --jq .html_url); then
  say "Opened the pull request: $url"
else
  say "GitHub did not let the token open the pull request. Open it here: $form"
  exit 1
fi
