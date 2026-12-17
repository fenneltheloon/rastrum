# Installation

## The command-line tool

Rastrum is written in Rust. Build the command-line tool from the repository:

```sh
cargo build --release -p rastrum-cli
# the binary is target/release/rastrum; copy it onto your PATH
rastrum --version
```

The binary contains everything it needs: the engraver, the Typst compiler, the
Rastrum Typst package, the Bravura music font, the Noto Serif and Noto Sans
text fonts, and Noto Music for music symbols in text (♩, ♭, 𝄞). Fonts installed on your
system are available too, and `--font-path` adds fonts from a folder (see
[Text and fonts](../layout/text.md#your-own-fonts)).

## Editor support

The same binary is the language server, `rastrum lsp`, with the live preview
built in. [Editors](../integration/editors.md) sets up VS Code, Neovim, Vim,
Emacs, Zed, JetBrains IDEs, Helix and Notepad++.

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

> **Fonts.** Scores use Noto Serif for all text, titles included, by default.
> The CLI embeds it, and Noto Music for music symbols in text (♩, ♭, 𝄞).
> If you compile with the stock `typst` binary,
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
