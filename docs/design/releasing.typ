#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Releasing")

Each release goes to crates.io and to #link("https://github.com/fenneltheloon/rastrum/releases")[GitHub releases].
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
`rastrum-install` only makes sense in a checkout, so neither is published
(`publish = false`).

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

= Making a release
<making-a-release>
+ Set the new version in `[workspace.package]` in `Cargo.toml`, and the same
  version in the `rastrum-core` and `rastrum-ide` entries of
  `[workspace.dependencies]`, and in `typst/rastrum/typst.toml` if the Typst
  package changed.

+ Merge that to `main`, then tag it: `git tag v0.2.0 && git push origin v0.2.0`.

+ The #emph[Publish to crates.io] workflow (`.github/workflows/publish.yml`)
  checks that the tag matches the version, stages the files and runs
  `cargo publish --workspace`, which publishes the crates in dependency order.

+ The #emph[Release] workflow (`.github/workflows/release.yml`) builds `rastrum`
  for Linux (x86-64, ARM64), macOS (Intel, Apple silicon) and Windows
  (x86-64, ARM64), zips the Typst package, and creates the GitHub release for the
  tag with all of them and a `SHA256SUMS.txt`.

Running #emph[Publish to crates.io] by hand from the Actions tab does a dry run
instead. Running #emph[Release] by hand builds and releases a tag again (replacing
the release's files), or releases a commit that has no tag yet: give the tag
and the commit, and the workflow creates both the tag and the release. A tag
made that way does not start #emph[Publish to crates.io].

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
workflow file `publish.yml`. From then on, a tag is all a release takes.
