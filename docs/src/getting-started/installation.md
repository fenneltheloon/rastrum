# Installation

## The command-line tool

Rastrum is written in Rust. Build the command-line tool from the repository:

```sh
cargo build --release -p rastrum-cli
# the binary is target/release/rastrum; copy it onto your PATH
rastrum --version
```

The binary contains everything it needs: the engraver, the Typst compiler, the
Rastrum Typst package, the Bravura music font and the Noto Serif, Noto Serif
Display, Noto Sans and Noto Sans Display text fonts. Fonts installed on your
system are available too, and `--font-path` adds fonts from a folder (see
[Text and fonts](../layout/text.md#your-own-fonts)).

## The Typst package

The package lives in `typst/rastrum` (`lib.typ` and the compiled engraver,
`rastrum.wasm`). Install it as a local package:

```sh
# macOS
mkdir -p ~/Library/Application\ Support/typst/packages/local/rastrum
ln -s "$PWD/typst/rastrum" ~/Library/Application\ Support/typst/packages/local/rastrum/0.1.0
# Linux
mkdir -p ~/.local/share/typst/packages/local/rastrum
ln -s "$PWD/typst/rastrum" ~/.local/share/typst/packages/local/rastrum/0.1.0
```

Then import it in any document:

```typst
#import "@local/rastrum:0.1.0": score
```

The `rastrum` CLI also compiles `.typ` files. It bundles the package, so
`rastrum compile paper.typ` works without installing anything.

> **Fonts.** Scores use Noto Serif, with Noto Serif Display for titles, by
> default. The CLI embeds them. If you compile with the stock `typst` binary,
> install them or choose other fonts with `#set text(font: …)`.

## Rebuilding the engraver plugin

After you change the Rust code, rebuild the WebAssembly plugin and then the CLI,
which embeds it:

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-plugin.sh
cargo build --release -p rastrum-cli
```

## Building this documentation

```sh
cargo install mdbook
cd docs && mdbook serve
```

The book uses Rastrum's own preprocessor (see
[Documentation preprocessor](../integration/mdbook.md)). It is built from the
current source each time, so examples and reference tables always match the code.
