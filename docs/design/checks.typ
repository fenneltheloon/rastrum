#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Pull request checks")

GitHub Actions checks one pull request at a time: the open one with the lowest
number. A merge changes `main`, and every other pull request then has to take
that change in and be checked again, so checking them all at once is mostly
wasted work.

= Waiting in line
<waiting-in-line>
A pull request that is not the first in line has a pending status,
#emph[Pull request queue], that names the one it waits for. Its checks are
listed as skipped, apart from the short `turn` job that held them back. Skipped
does not mean passed: nothing has been built or tested yet.

When the first pull request is merged or closed, the checks of the next one
start by themselves, on its merge with the newest `main`, and its status turns
green. That status only says that it is its turn; the checks beside it say
whether it is good. A push to the first in line checks it again as usual.

A draft is an open pull request too, and keeps its place. To let the others
pass one that is stuck, close it; reopened, it has its old place again. Checks
that are already running are not stopped then.

Pushes to `main`, tags and workflows run by hand never wait. To make
the desktop editor's installers for a branch before its turn, run
#emph[Desktop editor] by hand from the Actions tab and choose the branch.

= Compiled crates
<compiled-crates>
Typst and the other crates that Rastrum uses take minutes to compile, and
rarely change. So the checks that compile Rust
(#link("https://github.com/Swatinem/rust-cache")[`rust-cache`]) save those
crates and compile only Rastrum's own:

- Only runs on `main` save them, and every pull request starts from what `main`
  saved. GitHub lets a pull request read `main`'s caches, but not those of
  another pull request, and keeps 10 GB for the whole repository. One set for
  all the checks is about 5 GB, so pull requests that saved their own would
  push out the shared one.
- They are only found by a build with the same settings: every `CARGO_`
  variable is part of the key. A setting that differs between `main` and pull
  requests, as link-time optimization once did, makes every pull request
  compile everything.
- A run that fails saves nothing. A cache is not replaced until `Cargo.lock`, a
  `Cargo.toml` or Rust changes, so one with half of the crates would stay.

A pull request that adds or updates a crate compiles that crate on each push,
until it is merged. Everything is compiled again when a new version of Rust
comes out, about every six weeks, and when no run used the cache for a week,
until the next run on `main`. To save the desktop editor's crates again at once, run
#emph[Desktop editor] by hand on `main`.

Releases always compile everything. They are built with link-time optimization,
so they cannot use the crates of the checks, and a cache of their own would be
gone before the next release.

A new job that compiles Rust needs this after it installs Rust:

```yaml
- uses: Swatinem/rust-cache@v2
  with:
    save-if: ${{ github.ref == 'refs/heads/main' }}
```

= How it works
<how-it-works>
- `.github/workflows/pr-turn.yml` looks up the open pull request with the lowest
  number. Each workflow that checks pull requests calls it as its first job.
- `.github/workflows/pr-queue.yml` runs `scripts/pr-queue.sh` whenever a pull
  request is opened, pushed to, closed or reopened, on each push to `main`, and
  every hour. The script sets the statuses and starts the held runs of the first
  in line again. It also runs after each #emph[Desktop editor] run: if GitHub had
  no machine to spare for a system, which happens with Apple silicon, it asks
  again, a few times at most. To do that at once, run this workflow by hand from the Actions
  tab.

GitHub gives a pull request from a fork no write access, and starts nothing for
one that conflicts with `main`. So the status of the first, and the turn after
closing the second, can take until the next push to `main` or the hourly run.

A new workflow that checks pull requests needs the same start, and
`needs: turn` with the condition on each job that does not already need one
that has it:

```yaml
jobs:
  turn:
    uses: ./.github/workflows/pr-turn.yml

  test:
    needs: turn
    if: needs.turn.outputs.mine == 'true'
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
        with:
          ref: ${{ needs.turn.outputs.ref }}
```
