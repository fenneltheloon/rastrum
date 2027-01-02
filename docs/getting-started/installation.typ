#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Installation")

= The desktop editor
<the-desktop-editor>
The #cross-link("/integration/desktop-editor.typ")[desktop editor] has your
files, the source and a live preview in one window. It needs nothing else to be installed, and has
this documentation for reading offline. Download its installer from the #link("https://rastrum-engraver.org/download/")[website] or the
#link("https://github.com/fenneltheloon/rastrum/releases/latest")[latest release],
which lists them by system. The names say the version, the system and the processor:

#table(
  columns: 3,
  table.header([System], [File], [To install]),
  [Windows],
  [`rastrum-editor-0.2.0-windows-x64-setup.exe` \ (`windows-arm64` for ARM)],
  [run it; it installs for your user, without administrator rights],
  [macOS 11 or later],
  [`rastrum-editor-0.2.0-macos-apple-silicon.dmg` for M1 and later \ (`macos-intel` for Intel)],
  [open it and drag Rastrum to Applications],
  [Debian, Ubuntu],
  [`rastrum-editor-0.2.0-linux-x64.deb` \ (`linux-arm64` for ARM)],
  [`sudo apt install ./rastrum-editor-*.deb`],
  [Other Linux],
  [`rastrum-editor-0.2.0-linux-x64.AppImage` \ (`linux-arm64` for ARM)],
  [make it executable and run it],
)

The installers are not signed with a certificate yet, so your system warns about them the first time. On Windows, choose
#emph[More info → Run anyway]. On macOS, open Rastrum once, then allow it
under #emph[System Settings → Privacy & Security].

== Setting up the rest
<setting-up-the-rest>
The first time it runs, the editor offers what the
#link(<the-installer>)[terminal installer] does. #emph[Help → Set Up Rastrum…]
opens it again:

- #strong[The `rastrum` command], for the terminal and other editors, in the
  folder you choose, and the Typst it uses: built in, or
  #link(<built-in-or-your-own-typst>)[your own].
- #strong[The Typst package], as `@local/rastrum`.
- #strong[Other editors.] The ones on your computer are ticked; see
  #link(<what-it-sets-up-in-each-editor>)[what it sets up in each].
- #strong[Fonts] for #link(<fonts-the-installer-downloads>)[music and
  languages], which it downloads.

Nothing has to be built, so this needs neither Rust nor Node.js. The files that other
editors and Typst use are copied to your own data folder
(`~/.local/share/rastrum` on Linux, `~/Library/Application Support/rastrum` on
macOS, `%LOCALAPPDATA%\rastrum` on Windows). After updating the editor, run
the setup again to update them.

= From crates.io
<from-cratesio>
The quickest way to get the `rastrum` command is from
#link("https://crates.io/crates/rastrum-cli")[crates.io], with
#link("https://rustup.rs")[Rust] (`cargo`).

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
`--no-build`), or set up your editor by hand (see #cross-link("/integration/editors.typ")[Other editors]).

= Pre-built binaries
<pre-built-binaries>
Each #link("https://github.com/fenneltheloon/rastrum/releases")[GitHub release]
has `rastrum` built for Linux (x86-64 and ARM64), macOS (Intel and Apple
silicon) and Windows (x86-64 and ARM64). Download the archive for your system,
such as `rastrum-cli-0.2.0-macos-apple-silicon.tar.gz` (`x64` is an Intel or AMD
processor), unpack it, and put `rastrum` (`rastrum.exe` on Windows) somewhere on your `PATH`. No
Rust is needed. The binaries have the Typst compiler built in. The release
also has the Typst package as a zip (see #link(<the-typst-package>)[The Typst package]),
and `SHA256SUMS.txt` to check the downloads against.

On macOS the binaries are not signed, so the first run may be blocked; allow
it under #emph[System Settings → Privacy & Security], or run
`xattr -d com.apple.quarantine rastrum`.

= The installer
<the-installer>
The installer installs the `rastrum` command and the desktop editor, and sets up
your other editors. From a checkout of the repository, run:

```sh
./install.sh        # Linux and macOS
.\install.ps1       # Windows (PowerShell)
```

The script first asks how you want to install Rastrum:

+ #strong[Download the latest release.] The programs come finished from the
  #link("https://github.com/fenneltheloon/rastrum/releases/latest")[latest release].
  Nothing is compiled, and you do not need Rust.
+ #strong[Compile this checkout.] For what changed since that release, or for
  your own changes. This needs Rust; see
  #link(<compiling-instead>)[Compiling instead].

To download, the script gets the installer from the release too, on Linux and macOS
with `curl` or `wget`. Releases before 0.2.0 do not have it. If there is none for
your system, the script says so and asks whether to compile instead.

Then it opens an interactive installer in the terminal that walks through five
screens and then shows its progress:

+ #strong[What to install.] The `rastrum` command; whether to download the
  programs or #link(<compiling-instead>)[compile them], as you answered (you can
  still change it); which Typst compiler
  the command uses (see below); installing the #link(<the-typst-package>)[Typst package] as
  `@local/rastrum`; and rebuilding the engraver plugin, which you only need
  after changing the engraver's code. Two more are off until you tick them: the
  #cross-link("/integration/desktop-editor.typ")[desktop editor], and this
  documentation for reading offline.
+ #strong[Languages.] The languages your scores have words in, for the ones whose
  script the built-in fonts lack. The installer downloads the
  Noto font for each. The language your computer is set to is already ticked. See
  #link(<fonts-the-installer-downloads>)[Fonts] below.
+ #strong[Music fonts.] Fonts to draw the music in besides Bravura, which is built
  in: Leland, Petaluma, Finale Maestro and others.
+ #strong[Editors.] Every editor the installer knows, with the ones found on your
  computer already ticked. What it does for each is in the table below.
+ #strong[Review.] Every step, with each file it will write or change. Nothing
  changes until you press Enter here.

When it is done, it lists what is left for you to do by hand (some editors
only install extensions from their own windows), and prints the same list
in the terminal when you leave.

Keys: #kbd[↑] #kbd[↓] move, #kbd[Space] ticks and unticks,
#kbd[Enter] goes on, #kbd[Esc] goes back, #kbd[q] quits.

== Where the programs go
<where-the-programs-go>
If you have a `rastrum` in a folder in your home, the installer replaces that one,
so that your terminal and editors run the new version. Otherwise the command goes to
cargo's folder, `~/.cargo/bin`, if you have Rust,
since that is on your `PATH`. Without Rust, it goes to `~/.local/bin`, or
`%LOCALAPPDATA%\rastrum\bin` on Windows. `--root` names another place. If the
folder is not on your `PATH`, the installer adds it on Windows, and elsewhere
says what to add.

A computer can have several copies of `rastrum`, for example one from
`cargo install` and one from the desktop editor's setup. The first on your `PATH` runs, even if
it is the oldest. The installer ends with a list of the other copies and
their versions, so that you can delete them; `which -a rastrum` (`where rastrum` on Windows)
lists those on your `PATH` at any time.

The desktop editor becomes an application:

#table(
  columns: 2,
  table.header([System], [The desktop editor]),
  [Windows], [the release's installer runs without its windows, and adds Rastrum to the Start menu],
  [macOS], [`/Applications/Rastrum.app`, or `~/Applications` if you may not write to the first],
  [Linux], [unpacked in `~/.local/share/rastrum/desktop-editor`, with a `rastrum-editor` command next to `rastrum` and an entry in the applications menu],
)

Each download is checked against the release's SHA-256 checksums, and what you
had stays if anything goes wrong. Run the installer again to update to a newer
release.

== Built-in or your own Typst
<built-in-or-your-own-typst>
The `rastrum` binary normally has the Typst compiler built in, so it needs
nothing else. If you already have Typst (0.15 or later) installed, the
installer offers #emph[my Typst] instead: a much smaller `rastrum` (about a quarter
of the size) that runs your `typst`. The output is the same, but the live
preview and watch mode are slower, since every edit starts `typst` afresh
instead of reusing the built-in compiler's work in memory (see #link(<using-the-typst-you-already-have>)[Using the Typst you already have]).
The choice is greyed out when no suitable `typst` is on your `PATH`.

== Fonts
<fonts-the-installer-downloads>
Bravura, for the music, and Noto Serif, for text in the Latin, Greek and
Cyrillic scripts, are in the `rastrum` binary, with Noto Sans, Noto Music and two fonts for code and equations. The
font screens show them at the top as #emph[built in], with nothing to choose. The installer downloads others
if you choose them, and needs `curl` (part of Windows and macOS) or
`wget` for that. To add fonts later, run `rastrum fonts install` with the names of languages and
music fonts, such as `rastrum fonts install ja leland` (see
#cross-link("/integration/cli.typ", reference: <rastrum-fonts>)[`rastrum fonts`]).

#strong[Languages.] Each language gets the Noto font of its script, the serif design where
there is one, to match Noto Serif. Rastrum then uses it by itself for the
characters Noto Serif lacks. Most are under 1 MB; the Chinese, Japanese and
Korean ones are 14 to 25 MB each.

#table(
  columns: 2,
  table.header([Font], [Languages]),
  [Noto Naskh Arabic], [Arabic, Kurdish (Sorani), Pashto, Persian, Sindhi, Uyghur],
  [Noto Nastaliq Urdu], [Urdu],
  [Noto Sans Canadian Aboriginal], [Inuktitut],
  [Noto Sans Cherokee], [Cherokee],
  [Noto Sans NKo], [N'Ko],
  [Noto Sans Syriac], [Syriac],
  [Noto Sans Thaana], [Dhivehi],
  [Noto Sans Tifinagh], [Tamazight],
  [Noto Serif Armenian], [Armenian],
  [Noto Serif Bengali], [Assamese, Bengali],
  [Noto Serif Devanagari], [Hindi, Marathi, Nepali, Sanskrit],
  [Noto Serif Ethiopic], [Amharic, Tigrinya],
  [Noto Serif Georgian], [Georgian],
  [Noto Serif Gujarati], [Gujarati],
  [Noto Serif Gurmukhi], [Punjabi],
  [Noto Serif HK], [Cantonese],
  [Noto Serif Hebrew], [Hebrew, Yiddish],
  [Noto Serif JP], [Japanese],
  [Noto Serif KR], [Korean],
  [Noto Serif Kannada], [Kannada],
  [Noto Serif Khmer], [Khmer],
  [Noto Serif Lao], [Lao],
  [Noto Serif Malayalam], [Malayalam],
  [Noto Serif Myanmar], [Burmese],
  [Noto Serif Oriya], [Odia],
  [Noto Serif SC], [Chinese (Simplified)],
  [Noto Serif Sinhala], [Sinhala],
  [Noto Serif TC], [Chinese (Traditional)],
  [Noto Serif Tamil], [Tamil],
  [Noto Serif Telugu], [Telugu],
  [Noto Serif Thai], [Thai],
  [Noto Serif Tibetan], [Tibetan],
)

Chinese, Japanese and Korean share many characters but draw some of them
differently. If you install more than one of these fonts, name the one a score should
use: `#set text(font: "Noto Serif JP")`.

#strong[Music fonts.] Each comes with its SMuFL metadata, so stems and flags attach
where the font's designer put them.

#table(
  columns: 3,
  table.header([Font], [`--music-fonts`], [Style]),
  [Leland], [`leland`], [MuseScore's default, after Leland Smith's SCORE; with Edwin, its text font],
  [Petaluma], [`petaluma`], [handwritten, after the Real Book; with Petaluma Script for the text],
  [Emmentaler], [`emmentaler`], [LilyPond's font, in MuseScore's SMuFL version, called MScore],
  [Finale Maestro], [`finale-maestro`], [the classic Finale look],
  [Finale Broadway], [`finale-broadway`], [handwritten Broadway copyist style; with Finale Broadway Text],
  [MuseJazz], [`musejazz`], [handwritten jazz charts; with MuseJazz Text],
  [Leipzig], [`leipzig`], [Verovio's default, a traditional engraved look],
  [Sebastian], [`sebastian`], [a traditional engraved look],
  [Gootville], [`gootville`], [rounded and bold, after LilyPond's Gonville],
)

LilyPond's own Emmentaler files are not SMuFL fonts, so the installer gets the
version MuseScore converted. Its family name is MScore, so a score asks for it with
`#set music(font: "MScore")`.

Most of these fonts have fewer symbols than Bravura. Rastrum draws the ones a
font lacks from Bravura, with a warning.

Installing a music font does not change your scores: name it in the score
(see #cross-link("/layout/text.typ", reference: <the-music-font>)[The music font]),
with its text font if you like:

#example(render: false, ```rastrum
#set music(font: "Petaluma")
#set text(font: "Petaluma Script")
```)

The fonts go to your own font folder, where other programs find them
too: `~/.local/share/fonts/rastrum` on Linux, `~/Library/Fonts` on macOS and
`%LOCALAPPDATA%\Microsoft\Windows\Fonts` on Windows. The metadata goes to
the standard SMuFL folder, `~/.local/share/SMuFL/Fonts` on Linux (see
#cross-link("/layout/text.typ", reference: <the-music-font>)[The music font] for
the others). To remove a font, delete its files.

They come from the projects that publish them (Google Fonts, MuseScore,
Steinberg, RISM and Sebastian's authors), under the SIL Open Font
License, except MScore, which is under the GNU GPL with an exception for
documents that use the font: your scores are not affected. The installer fetches one fixed version of each and checks its SHA-256,
and leaves alone a font that is already there. If a download fails, the
rest of the installation goes on; get that font afterwards with `rastrum fonts install`.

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
  [a language server client (see #cross-link("/integration/editors.typ", reference: <vim>)[Other editors])],
  [Emacs],
  [adds `rastrum-mode` with Eglot to your init file],
  [`M-x rastrum-install-grammar` for tree-sitter],
  [Zed],
  [copies the preview and export tasks to your user `tasks.json`],
  [#emph[Install Dev Extension] from Zed],
  [JetBrains IDEs],
  [adds #emph[Tools → External Tools → Rastrum] (preview, export to PDF, MusicXML and MIDI, profile) to each IDE],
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
`--yes` installs without asking: it downloads `rastrum`, installs the Typst
package and sets up every editor it finds. It downloads no fonts unless you
name them. Other options change that:

```sh
./install.sh --yes --editors nvim,vscode     # only these editors
./install.sh --yes --no-build --editors all  # editors only
./install.sh --yes --typst system            # use your own Typst
./install.sh --yes --compile                 # compile this checkout
./install.sh --yes --languages ja,ar --music-fonts leland,petaluma
./install.sh --list-fonts                    # languages and music fonts, with sizes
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
  [`--languages LIST`],
  [languages to download Noto fonts for, as tags or names (`ja`, `Japanese`), separated by commas; or `detected` (the languages your computer is set to), `all`, `none`. Default: `detected` in the interactive installer, `none` with `--yes`],
  [`--music-fonts LIST`],
  [music fonts to download: `leland`, `petaluma`, `emmentaler`, `finale-maestro`, `finale-broadway`, `musejazz`, `leipzig`, `sebastian`, `gootville`, separated by commas; or `all`, `none` (the default)],
  [`--list-fonts`],
  [list the languages and music fonts, and stop],
  [`--compile`],
  [compile the programs from the checkout instead of downloading them],
  [`--no-build`],
  [do not install the `rastrum` command],
  [`--typst embedded|system`],
  [the built-in Typst (default) or the `typst` you have installed],
  [`--root DIR`],
  [install `rastrum` to `DIR/bin` instead of #link(<where-the-programs-go>)[the usual place]],
  [`--no-typst-package`],
  [do not install the Typst package],
  [`--rebuild-plugin`],
  [rebuild the engraver's WebAssembly plugin first; implies `--compile`],
  [`--desktop-editor`],
  [also install the desktop editor],
  [`--offline-docs`],
  [also install this documentation for reading offline, from the latest release; with `--compile` and `shiroa` installed, built from the checkout],
  [`--list-editors`],
  [list the editors found, and stop],
)

The installer is the `rastrum-install` crate; `cargo run -p rastrum-install -- --help` compiles and runs it without the script.

== Compiling instead
<compiling-instead>
The latest release does not have what changed in the checkout since. To install
exactly what is in the checkout, for example after changing Rastrum's code or
to try something new, compile it. This needs
#link("https://rustup.rs")[Rust] (`cargo`).

Choose #emph[Compile this checkout] when the script asks, or give the option,
which skips the question:

```sh
./install.sh --compile
```

The script then compiles the installer too. A system that releases have
no programs for, such as Linux on another processor or with musl, has to
compile as well.

Some editors need a tool of their own either way: setting up VS Code from a
checkout packages the extension with Node.js (`npm`), and Helix builds the
grammar with a C compiler.

== What gets compiled
<what-gets-compiled>
Without `--compile`, nothing. With it, the first build takes a few minutes, most of it for the libraries Rastrum
uses, such as Typst. The installer builds the `rastrum` command and the
desktop editor so that both use the same compiled libraries: the editor
compiles only its window library and itself, whether you install the two
together or add the editor later. Everything compiled stays in the checkout's
`target` folder (or the one your cargo settings name), so running the
installer again after `git pull` compiles only what changed. Deleting that
folder is safe, and makes the next build start over.

If you chose #emph[my Typst], the command is a different build without Typst in
it. The editor always has Typst built in, so it compiles that itself.

The installer copies the programs into place itself, so `cargo install --list`
does not show them. To switch to the `rastrum` from crates.io later, run
`cargo install rastrum-cli --force`.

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

`.typ` documents find the package as `@local/rastrum:0.2.0`, and, unlike with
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

= The desktop editor by hand
<the-desktop-editor-by-hand>
The desktop editor is the `rastrum-editor` crate. `cargo build` leaves it out
unless you name it, since its window library takes a while to build:

```sh
cargo run --release -p rastrum-editor -- examples/minuet.ras
```

To build the command as well without compiling Typst and the engraver twice,
name both packages in each build. `--bin` still picks the one to make:

```sh
cargo build --release -p rastrum-cli -p rastrum-editor --bin rastrum
cargo build --release -p rastrum-cli -p rastrum-editor --bin rastrum-editor
```

Cargo chooses the features of shared libraries for the packages it is given.
With `-p rastrum-cli` alone it chooses fewer, and the editor cannot use the result.

On Linux it uses `libxkbcommon` (and `libxkbcommon-x11` under X11), which
desktops have. #cross-link("/design/releasing.typ", reference: <the-desktop-editors-installers>)[Releasing]
tells how its installers are made.

= Editor support
<editor-support>
The same binary is the language server, `rastrum lsp`, with the live preview
built in. #cross-link("/integration/editors.typ")[Other editors] sets up VS Code, Neovim, Vim,
Emacs, Zed, JetBrains IDEs, Helix and Notepad++.

= The Typst package
<the-typst-package>
Each release is submitted to #link("https://typst.app/universe")[Typst Universe].
A version that is listed there needs no installation: import it as
`@preview/rastrum:<version>`, and Typst downloads it.

For a version that is not listed, or to use your own checkout, install it as a
local package. It lives in `typst/rastrum` (`lib.typ` and the compiled engraver,
`rastrum.wasm`):

```sh
# macOS
mkdir -p ~/Library/Application\ Support/typst/packages/local/rastrum
ln -s "$PWD/typst/rastrum" ~/Library/Application\ Support/typst/packages/local/rastrum/0.2.0
# Linux
mkdir -p ~/.local/share/typst/packages/local/rastrum
ln -s "$PWD/typst/rastrum" ~/.local/share/typst/packages/local/rastrum/0.2.0
```

Then import it in any document:

```typst
#import "@local/rastrum:0.2.0": score
```

The `rastrum` CLI also compiles `.typ` files. It bundles the package, so
`rastrum compile paper.typ` works without installing anything, whichever Typst
it typesets with.

#blockquote[
#strong[Fonts.] Scores compiled with `rastrum` use Noto Serif for all text, titles
included, by default. The CLI embeds it, and Noto Music for music symbols in text
(♩, ♭, 𝄞). Scores in a Typst document use the document's font, so the package needs
no fonts of its own.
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
