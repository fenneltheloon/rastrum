#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Releasing")

Each release goes to crates.io, to #link("https://github.com/fenneltheloon/rastrum/releases")[GitHub releases],
and, for the Typst package, to #link("https://typst.app/universe")[Typst Universe].
Three crates go to crates.io, all with the workspace's version:

#table(
  columns: 2,
  table.header([Crate], [What it is]),
  [#link("https://crates.io/crates/rastrum-core")[`rastrum-core`]],
  [the parser and engraver],
  [#link("https://crates.io/crates/rastrum-ide")[`rastrum-ide`]],
  [completion, hover, outline and the rest of the editor intelligence],
  [#link("https://crates.io/crates/rastrum-cli")[`rastrum-cli`]],
  [the `rastrum` command (`cargo install rastrum-cli`)],
)

`rastrum-plugin` ships inside the Typst package as `rastrum.wasm`, and
`rastrum-install`, `rastrum-editor` and `rastrum-web` only make sense in a checkout or as
an installer, so none of them is published (`publish = false`).

= Files from outside the crates
<files-from-outside-the-crates>
`rastrum-core` builds its glyph table from Bravura (`assets/bravura`), and
`rastrum-cli` embeds the Noto fonts (`assets/fonts`) and the Typst package
(`typst/rastrum`). A published crate can only hold files from its own folder,
so `scripts/stage-crates.sh` copies them, with `LICENSE`, into each crate's
`bundled/` folder first. The build scripts use the repository's copies when
they are there and `bundled/` otherwise, so the staged copies only matter in
the published packages. Git ignores `bundled/`, so cargo calls the tree dirty:
publish with `--allow-dirty`.

```sh
scripts/stage-crates.sh                          # copy the files into bundled/
cargo publish --workspace --dry-run --allow-dirty  # package and build all three
scripts/stage-crates.sh --clean                  # remove them again
```

`rastrum.wasm` goes out as it is committed, so rebuild it
(`scripts/build-plugin.sh`) before a release if the engraver changed since.
crates.io takes at most 10 MB per crate; `rastrum-cli` is about 6.3 MB
compressed, most of it fonts.

= The README's pictures
<readme-pictures>
The README is the front page on GitHub and on crates.io. Its pictures, in
`docs/images/readme`, are engraved from the code it shows and from `examples/`.
Make them again after changing that code or the way the engraver draws:

```sh
cargo build --release -p rastrum-cli
scripts/readme-images.sh
```

If the README describes something that the latest release lacks, put a note in its
quick start, and remove it with the next release. The website's page of downloads says the same when a release
has no desktop editor (`website/build.py`).

= Making a release
<making-a-release>
+ Set the new version in `[workspace.package]` in `Cargo.toml`, and the same
  version in the `rastrum-core`, `rastrum-ide` and `rastrum-cli` entries of
  `[workspace.dependencies]`, and in `typst/rastrum/typst.toml`. Everything
  that shows how to import the package names its version too:
  `git grep "rastrum:0.2.0"` finds those places. The CLI needs no change: it
  takes the version from `typst.toml`.

+ Rehearse it: run the #emph[Release] workflow by hand from the Actions tab on the
  branch with the new version. Give the tag, such as `v0.2.0`, the branch as the
  commit, and turn on `rehearse`. It builds, installs and tests everything on all six
  systems, which nothing else does before a release, and makes no tag and no
  release. Run #emph[Publish to crates.io] on the branch too, for a dry run. A
  crate that is published cannot be replaced, so find mistakes here.

+ Merge that to `main`, then tag it: `git tag v0.2.0 && git push origin v0.2.0`.

+ The #emph[Publish to crates.io] workflow (`.github/workflows/publish.yml`)
  checks that the tag matches both versions, stages the files and runs
  `cargo publish --workspace`, which publishes the crates in dependency order.

+ The #emph[Release] workflow (`.github/workflows/release.yml`) checks that
  the tag matches the workspace version, builds `rastrum`
  with and without Typst, and the installer that `install.sh` downloads,
  for Linux (x86-64, ARM64), macOS (Intel, Apple silicon) and Windows
  (x86-64, ARM64), zips the Typst package, makes the desktop editor's
  #link(<the-desktop-editors-installers>)[installers] for the same systems, and creates the GitHub release for the
  tag with all of them and a `SHA256SUMS.txt`.

+ The #emph[Publish to Typst Universe] workflow (`.github/workflows/universe.yml`)
  checks the Typst package and opens a pull request for it at Typst Universe
  (see #link(<typst-universe>)[below]).

Running #emph[Publish to crates.io] by hand from the Actions tab does a dry run
instead. Running #emph[Release] by hand builds and releases a tag again (replacing
the release's files), or releases a commit that has no tag yet: give the tag
and the commit, and the workflow creates both the tag and the release. A tag
made that way does not start the two #emph[Publish] workflows.

+ The #emph[Website] workflow builds the #cross-link("/design/website.typ")[website] again, with the
  new release's downloads.

The release has everything or is not made: if one installer fails, the
workflow stops before creating it.

== Versions of the actions
<versions-of-the-actions>
The workflows name GitHub's own actions by major version: `actions/checkout@v7`,
`actions/setup-node@v7`, `actions/upload-artifact@v7` and
`actions/download-artifact@v8`, which run on Node.js 24. When GitHub retires a
Node.js version, the runs warn about each action that still needs it. Move that
action to a newer major version in every file of `.github/workflows` at once,
after reading its release notes.

== Names of the files
<names-of-the-files>
Each file is named after what it is, the version, the system and the
processor, with `scripts/system-name.sh` turning Rust's targets into names that
people know:

#table(
  columns: 2,
  table.header([File], [What it is]),
  [`rastrum-editor-0.2.0-macos-apple-silicon.dmg`], [an installer of the desktop editor],
  [`rastrum-cli-0.2.0-windows-x64.zip`], [the `rastrum` command],
  [`rastrum-cli-slim-0.2.0-windows-x64.zip`], [the command without Typst in it, for those who have their own],
  [`rastrum-install-0.2.0-windows-x64.zip`], [the installer that `install.sh` and `install.ps1` download],
  [`rastrum-typst-package-0.2.0.zip`], [the Typst package],
  [`rastrum-docs.tar.gz`], [this book. No version: `install.sh` downloads it from the latest release by this name],
)

The systems are `windows-x64`, `windows-arm64`, `macos-apple-silicon`,
`macos-intel`, `linux-x64` and `linux-arm64`. `scripts/github-release.sh` has the
list of all the files. It gives each one a label for the release page, such as
#emph[Desktop editor 0.2.0: macOS, Apple silicon (disk image)], and writes the tables
of links in the release notes. It fails if a file is missing or not in the
list, so a new file needs a line there. To see the labels and notes for a folder
of files without publishing them:

```sh
scripts/github-release.sh v0.2.0 dist --dry-run
```

`install.sh` and the installer find the files through the latest release's
`SHA256SUMS.txt`: it has their names, which hold the version, and the checksums.
So changing the names, or `scripts/system-name.sh`, needs the same change in
`install.sh`, `install.ps1`, `crates/rastrum-install/src/release.rs`,
`crates/rastrum-cli/src/versions.rs` and `website/build.py`.

Every Rastrum fetches the release that a project is
#cross-link("/guide/multi-file.typ", reference: <pinning-the-version>)[pinned to], older or newer than
itself, so what is out has to go on working for both:

- Never delete a release, or its `SHA256SUMS.txt` and `rastrum-cli-…` files, and never replace them with
  another program. Changing the names of these files leaves new releases out of reach of all older versions.
- The messages between the desktop editor and `rastrum session` (`crates/rastrum-cli/src/engine.rs`)
  may be added to, but none may change or go away.

`scripts/try-install.sh` makes such a release on your own computer out of what
`package.sh` built, and installs from it with cargo out of reach. It also
fetches a version from it, as for a #cross-link("/guide/multi-file.typ")[project pinned to one]. The
#emph[Desktop editor] workflow runs it: on each system for a release, and on
Linux for a pull request. The variable `RASTRUM_RELEASES` tells
the scripts and the installer to use another address than GitHub's.

Installers that are not from a release, such as a pull request's, have the
commit in their version: `0.2.0-dev-7fc5109`.

= The desktop editor's installers
<the-desktop-editors-installers>
The #emph[Desktop editor] workflow (`.github/workflows/desktop.yml`) makes
them for each release, and for each pull request that changes the editor, the
installer or their packaging, as artifacts of its run. A release gets them for
all six systems, and everything else, `main` included, for Linux (x86-64) only.
So a mistake that only shows on macOS or Windows is not found before the
release, unless the release is #link(<making-a-release>)[rehearsed]: its workflow then stops without making the release. On each system it tests the editor, makes the
installer with `crates/rastrum-editor/packaging/package.sh`, installs it, opens
a score and keeps a picture of it (`packaging/try.sh`). Only a release's are built with
link-time optimization, which makes them smaller. The others use
the #cross-link("/design/checks.typ", reference: <compiled-crates>)[crates that `main` compiled]. It still takes a while, so
a pull request that changes other Rust code only gets the
#emph[Desktop editor check] (`desktop-check.yml`), which builds and tests the
editor on Linux. Pull requests are checked
#cross-link("/design/checks.typ")[one at a time].

To make one on your own computer, with
#link("https://crates.io/crates/cargo-packager")[`cargo-packager`], shiroa and
npm installed:

```sh
crates/rastrum-editor/packaging/package.sh        # into target/installers/
```

An installer holds the editor and a folder, `rastrum-files`, with what its
setup window installs: the `rastrum` command with and without Typst, the Typst
package, the plugins for other editors with the VS Code extension built, and
this book. `rastrum-install` plans both installations: from a checkout it
downloads the programs of the latest release, or builds them if asked to (see #cross-link("/getting-started/installation.typ", reference: <what-gets-compiled>)[What gets compiled]), and from these files it copies. An option added there needs a place in
the terminal interface (`tui.rs`), and in the editor's `setup.rs` if it can
be done without a checkout.

The icons come from the logo, through `packaging/icon.py`. The macOS application is signed
without a developer's certificate and the Windows installer not at all, so
both systems warn about them.

= Typst Universe
<typst-universe>
Typst Universe takes packages as pull requests to
#link("https://github.com/typst/packages")[`typst/packages`]. For a tag, the
workflow:

+ stages the package with `scripts/stage-typst-package.sh`: `typst/rastrum`,
  with the licenses, and with the current version in the imports the package's
  README shows;

+ runs Typst Universe's own linter,
  #link("https://github.com/typst/package-check")[`typst-package-check`], on it.
  Warnings fail the run too. Pull requests that change the package get this
  check as well;

+ pushes it to the branch `rastrum-<version>` of a fork of `typst/packages`, and
  opens the pull request (`scripts/submit-to-universe.sh`).

The package is published once Typst's reviewers merge that pull request, usually
some days later, so `@preview/rastrum:<version>` appears after the rest of the
release. A published version cannot be changed or removed: a fix needs a new
version. To submit a tag again, for example after an expired token, run the
workflow by hand from the Actions tab and choose the tag. A pull request that is
still open is updated.

A tag from before this workflow, such as `v0.1.0`, does not have it. To submit
one, run the workflow on `main` and give the tag. The code is then the tag's; the
README, the manifest and the licenses come from `main`, without the functions in
the README's table that the release does not have. A change that a release needs
for Typst Universe goes in `scripts/universe/<tag>.patch`, which is applied to its
`lib.typ`: for `v0.1.0`, the one that sets text in the document's font.

== Setting it up
<universe-setup>
+ Fork #link("https://github.com/typst/packages/fork")[`typst/packages`], keeping
  the name `packages`.

+ Create a #link("https://github.com/settings/tokens/new?scopes=public_repo&description=rastrum%20Typst%20Universe")[classic personal access token]
  with the `public_repo` scope, from the account that owns the fork. A
  fine-grained token can't open pull requests in a repository that isn't yours.

+ Add it to this repository as the secret `TYPST_PACKAGES_TOKEN`, under
  #link("https://github.com/fenneltheloon/rastrum/settings/secrets/actions/new")[Settings → Secrets and variables → Actions].

The pull request for the first version has a checklist for its author, about the
package's name and how it was tested. So the first time, the workflow pushes the
branch and puts a link to the pull request form in the run's summary. Fill in the
checklist and open it. Later versions need nothing by hand. Typst's reviewers
expect every version to come from the same account.

= Trusted publishing
<trusted-publishing>
The workflow signs in to crates.io with
#link("https://crates.io/docs/trusted-publishing")[trusted publishing], so no token
is kept in the repository. crates.io only offers it for crates that already
exist, so the first release is published by hand:

```sh
cargo login                       # a token from crates.io → Account Settings → API Tokens
scripts/stage-crates.sh
cargo publish --workspace --allow-dirty
scripts/stage-crates.sh --clean
```

Then, for each of the three crates, open its #emph[Settings → Trusted Publishing]
on crates.io and add the GitHub repository `fenneltheloon/rastrum` with the
workflow file `publish.yml`. From then on, a tag is all it takes.
