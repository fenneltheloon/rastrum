#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Installation")

= From crates.io
<from-cratesio>
The quickest way to get the `rastrum` command is from
#link("https://crates.io/crates/rastrum-cli")[crates.io], with
#link("https://rustup.rs")[Rust] (`cargo`):

```sh
cargo install rastrum-cli          # installs `rastrum` into ~/.cargo/bin
rastrum --version
```

The crate is called `rastrum-cli`; the command it installs is `rastrum`.
Add `--no-default-features` to leave the Typst compiler out and use the
`typst` you already have (see #link(<using-the-typst-you-already-have>)[Using the Typst you already have]).
`cargo install rastrum-cli` again updates it to the newest release.

This installs the command only. For editor support, use the installer below
from a checkout of the repository (it can skip building `rastrum` with
`--no-build`), or set up your editor by hand (see #cross-link("/integration/editors.typ")[Editors]).

= Pre-built binaries
<pre-built-binaries>
Each #link("https://github.com/fenneltheloon/rastrum/releases")[GitHub release]
has `rastrum` built for Linux (x86-64 and ARM64), macOS (Intel and Apple
silicon) and Windows (x86-64 and ARM64). Download the archive for your system, unpack
it, and put `rastrum` (`rastrum.exe` on Windows) somewhere on your `PATH`. No
Rust is needed. The binaries have the Typst compiler built in. The release
also has the Typst package as a zip (see #link(<the-typst-package>)[The Typst package]),
and `SHA256SUMS.txt` to check the downloads against.

On macOS the binaries are not signed, so the first run may be blocked; allow
it under #emph[System Settings → Privacy & Security], or run
`xattr -d com.apple.quarantine rastrum`.

= The installer
<the-installer>
Rastrum is written in Rust, so you need #link("https://rustup.rs")[Rust] (`cargo`).
From a checkout of the repository, run the installer:

```sh
./install.sh        # Linux and macOS
.\install.ps1       # Windows (PowerShell)
```

It opens an interactive installer in the terminal that walks through three
screens and then shows its progress:

+ #strong[What to install.] Building and installing the `rastrum` command (with
  `cargo install`, into `~/.cargo/bin`); which Typst compiler it uses (see
  below); installing the #link(<the-typst-package>)[Typst package] as
  `@local/rastrum`; and rebuilding the engraver plugin, which you only need
  after changing the engraver's code.
+ #strong[Editors.] Every editor the installer knows, with the ones found on your
  computer already ticked. What it does for each is in the table below.
+ #strong[Review.] Every step, with each file it will write or change. Nothing
  changes until you press Enter here.

When it is done, it lists what is left for you to do by hand (some editors
only install extensions from their own windows), and prints the same list
in the terminal when you leave.

Keys: #kbd[↑] #kbd[↓] move, #kbd[Space] ticks and unticks,
#kbd[Enter] goes on, #kbd[Esc] goes back, #kbd[q] quits.

== Built-in or your own Typst
<built-in-or-your-own-typst>
The `rastrum` binary normally has the Typst compiler built in, so it needs
nothing else. If you already have Typst (0.15 or later) installed, the
installer offers #emph[my Typst] instead: a much smaller `rastrum` (about a quarter
of the size) that runs your `typst`. The output is the same, but the live
preview and watch mode are slower, since every edit starts `typst` afresh
instead of reusing the built-in compiler's work in memory (see #link(<using-the-typst-you-already-have>)[Using the Typst you already have]).
The choice is greyed out when no suitable `typst` is on your `PATH`.

== What it sets up in each editor
<what-it-sets-up-in-each-editor>
#table(
  columns: 3,
  table.header([Editor], [The installer], [Left for you]),
  [VS Code, VSCodium, Cursor],
  [builds the extension, packages it and installs it with `code --install-extension` (for each of them it finds)],
  [reload the window],
  [Neovim],
  [links `editors/nvim` as a package (`site/pack/rastrum/start`) and writes `plugin/rastrum-setup.lua`, which calls `require("rastrum").setup()`],
  [`:TSInstall rastrum` with nvim-treesitter],
  [Vim],
  [links the syntax and file type plugin as a package (`~/.vim/pack/rastrum`)],
  [a language server client (see #cross-link("/integration/editors.typ", reference: <vim>)[Editors])],
  [Emacs],
  [adds `rastrum-mode` with Eglot to your init file],
  [`M-x rastrum-install-grammar` for tree-sitter],
  [Zed],
  [copies the preview and export tasks to your user `tasks.json`],
  [#emph[Install Dev Extension] from Zed],
  [JetBrains IDEs],
  [adds #emph[Tools → External Tools → Rastrum] (preview, export to PDF and MusicXML, profile) to each IDE],
  [the TextMate bundle and the LSP4IJ template],
  [Helix],
  [adds Rastrum to `languages.toml`, links the queries and builds the grammar],
  [—],
  [Notepad++ (Windows)],
  [installs the user-defined language],
  [the NppLspClient plugin],
)

The installer links to the files in your checkout rather than copying them,
so a `git pull` updates your editors too: keep the checkout where it is. (On
Windows without Developer Mode, it copies instead; run it again after
updating.) It never overwrites settings you wrote: a file it changes, such
as `init.el` or `languages.toml`, gets a section between
`>>> rastrum` and `<<< rastrum` comments that a later run replaces, and the
old file is kept with a `.rastrum-backup` ending. If you already set Rastrum
up in that file by hand, it leaves the file alone.

== Without the interactive screens
<without-the-interactive-screens>
`--yes` installs without asking: it builds `rastrum`, installs the Typst
package and sets up every editor it finds. Other options narrow that down:

```sh
./install.sh --yes --editors nvim,vscode     # only these editors
./install.sh --yes --no-build --editors all  # editors only
./install.sh --yes --typst system            # use your own Typst
./install.sh --dry-run                       # print the steps; change nothing
./install.sh --list-editors                  # which editors it finds
```

#table(
  columns: 2,
  table.header([Option], []),
  [`-y`, `--yes`],
  [install without the interactive screens],
  [`--dry-run`],
  [print every step and what it would change, then stop],
  [`--editors LIST`],
  [`vscode`, `nvim`, `vim`, `emacs`, `zed`, `jetbrains`, `helix`, `notepad++`, separated by commas; or `detected` (the default), `all`, `none`],
  [`--no-build`],
  [do not build and install `rastrum`],
  [`--typst embedded|system`],
  [the built-in Typst (default) or the `typst` you have installed],
  [`--root DIR`],
  [install `rastrum` to `DIR/bin` instead of `~/.cargo/bin`],
  [`--no-typst-package`],
  [do not install the Typst package],
  [`--rebuild-plugin`],
  [rebuild the engraver's WebAssembly plugin first],
  [`--list-editors`],
  [list the editors found, and stop],
)

The installer is the `rastrum-install` crate; `cargo run -p rastrum-install -- --help` runs it without the script.

= The command-line tool by hand
<the-command-line-tool-by-hand>
Without the installer, build the command-line tool from the repository:

```sh
cargo build --release -p rastrum-cli
# the binary is target/release/rastrum; copy it onto your PATH
rastrum --version
```

The binary contains everything it needs: the engraver, the Typst compiler, the
Rastrum Typst package, the Bravura music font, the Noto Serif and Noto Sans
text fonts, and Noto Music for music symbols in text (♩, ♭, 𝄞). Fonts installed on your
system are available too, and `--font-path` adds fonts from a folder (see
#cross-link("/layout/text.typ", reference: <your-own-fonts>)[Text and fonts]).

== Using the Typst you already have
<using-the-typst-you-already-have>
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
Typst, so scores come out exactly as with the built-in compiler. Everything
else works the same too: the live preview with click-to-source, and Typst
errors in a score's markup reported at their place in the `.ras` file
(E0204), from `compile` and from `check`.

`.typ` documents find the package as `@local/rastrum:0.1.0`, and, unlike with
the built-in compiler, your other packages as well: your own `@local` ones
(from `TYPST_PACKAGE_PATH`, or Typst's usual package folder) and `@preview`
ones. Rastrum keeps a folder of links to your packages and its own in its
cache folder, and passes it to Typst.

The one difference is speed: every compilation runs `typst` afresh, without
the built-in compiler's in-memory caches, so the live preview and watch mode
take longer after each edit (tens of milliseconds where the built-in compiler
takes a few). To keep that down, a score whose fonts are all rastrum's own
(the bundled Noto fonts and your font paths), with no character they lack,
is typeset without Typst scanning the system's fonts, which with many fonts
installed is most of its time. Anything else, such as another font, a
character only a system font has, or markup with math or code that could
name a font, gets the system's fonts as usual, so the output never changes.

The full build also accepts `--typst` and `RASTRUM_TYPST`, to try a newer
Typst without rebuilding.

= Editor support
<editor-support>
The same binary is the language server, `rastrum lsp`, with the live preview
built in. #cross-link("/integration/editors.typ")[Editors] sets up VS Code, Neovim, Vim,
Emacs, Zed, JetBrains IDEs, Helix and Notepad++.

= The Typst package
<the-typst-package>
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

#blockquote[
#strong[Fonts.] Scores use Noto Serif for all text, titles included, by default.
The CLI embeds it, and Noto Music for music symbols in text (♩, ♭, 𝄞).
If you compile with the stock `typst` binary,
install them or choose other fonts with `#set text(font: …)`.
]

= Rebuilding the engraver plugin
<rebuilding-the-engraver-plugin>
After you change the Rust code, rebuild the WebAssembly plugin and then the CLI,
which embeds it:

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-plugin.sh
cargo build --release -p rastrum-cli
```

= Building this documentation
<building-this-documentation>
The book is written in Typst and built with
#link("https://github.com/Myriad-Dreamin/shiroa")[shiroa] 0.4. Install shiroa
from its #link("https://github.com/Myriad-Dreamin/shiroa/releases")[releases],
then, from the repository's root:

```sh
shiroa serve --root . --mode static-html --font-path assets/fonts docs
```

and open #link("http://localhost:25520")[localhost:25520]. `shiroa build` with
the same arguments writes the site to `docs/book/`. `--root .` lets the pages
import the Typst package in `typst/rastrum`, which engraves the examples, so
the book always shows the engraver as it is in the source: rebuild the plugin
(`scripts/build-plugin.sh`) after changing the engraver. Examples and reference
tables always match the code (see
#cross-link("/integration/mdbook.typ", reference: <this-book>)[This book]).
`cargo test` engraves every example of the book too, without building it.
