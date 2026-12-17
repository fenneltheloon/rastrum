# Installation

## The command-line tool

Rastrum is written in Rust. Build the command-line tool from the repository:

```sh
cargo build --release -p rastrum-cli
# the binary is target/release/rastrum; copy it onto your PATH
rastrum --version
```

The binary contains everything it needs: the engraver, the Typst compiler, the
Rastrum Typst package, the Bravura music font and the Noto Serif and Noto Sans
text fonts. Fonts installed on your
system are available too, and `--font-path` adds fonts from a folder (see
[Text and fonts](../layout/text.md#your-own-fonts)).

### Using the Typst you already have

If Typst 0.15 or later is already installed, you can leave the Typst compiler
out of the binary, which makes it smaller and quicker to build:

```sh
cargo build --release -p rastrum-cli --no-default-features
# or, the same: --no-default-features --features system-typst
typst --version   # 0.15 or later
```

This rastrum runs the `typst` on your `PATH`. To use another one, pass
`--typst <path>` to any command or set `RASTRUM_TYPST`:

```sh
export RASTRUM_TYPST=~/bin/typst-0.15
rastrum compile score.ras
```

It still carries the engraver, the Rastrum Typst package, Bravura and the Noto
fonts: the package and the fonts are unpacked once into rastrum's cache folder
(`~/.cache/rastrum` on Linux, `~/Library/Caches/rastrum` on macOS,
`%LOCALAPPDATA%\rastrum` on Windows, or `RASTRUM_CACHE_DIR`) and handed to
Typst, so scores come out exactly as with the built-in compiler. `.typ`
documents find the package as `@local/rastrum:0.1.0` too. Your own `@local`
packages are not visible to them while rastrum compiles them; `@preview`
packages are.

What only the built-in compiler can do:

- **Click-to-source in the live preview**, and the preview following the
  editor's cursor. The preview itself works, and updates as you type.
- **Typst errors in a score's markup reported in the `.ras` file**
  (E0204): Typst's own message, pointing into the package, is shown instead,
  and `rastrum check` does not run Typst.
- **Incremental typesetting**: every compilation runs `typst` afresh, which
  takes a little longer in watch mode and the preview.

The full build also accepts `--typst` and `RASTRUM_TYPST`, to try a newer
Typst without rebuilding.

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
`rastrum compile paper.typ` works without installing anything, whichever Typst
it typesets with.

> **Fonts.** Scores use Noto Serif for all text, titles included, by default.
> The CLI embeds it. If you compile with the stock `typst` binary,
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
