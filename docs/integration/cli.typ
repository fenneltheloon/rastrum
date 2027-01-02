#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Command line")

#cli-help()

Every command has its own help, with all of its options: `rastrum compile --help`,
or `rastrum help compile`. The options of a command can come before or after
its input file, and `--color`, `--font-path`, `--ignore-system-fonts` and
`--typst` work with any command. A mistyped option or value is reported with the nearest
correct one, and the exit status is 2.

= `rastrum compile`
<rastrum-compile>
Engraves a `.ras` file (with everything it includes) and typesets it with the
built-in Typst compiler. The output format follows the extension of `-o`, or
`-f`. A multi-page PNG or SVG output writes one file per page (`score-1.png`,
`score-2.png`, …). `-o score.musicxml` or `-o score.mxl` writes
#cross-link("/integration/musicxml.typ")[MusicXML] for other notation programs, and
`-o score.mid` a #cross-link("/integration/midi.typ")[MIDI] file.

`compile` also accepts `.typ` documents. The Rastrum package is available to
them as `@local/rastrum:0.2.0`. `--root` sets the project root for Typst's file
access.

```sh
rastrum compile score.ras                              # score.pdf, the page fitted to the music
rastrum compile score.ras --paper a4                   # on A4, over as many pages as it takes
rastrum compile score.ras --paper letter --landscape
rastrum compile score.ras --paper auto -o score.svg     # one long system, whatever paper the score sets
rastrum compile score.ras --condensed --staff-space 1.3
rastrum compile score.ras --set spacing.factor=1.2 --set text.font="EB Garamond"
rastrum compile score.ras -o score.musicxml            # for other notation programs
rastrum compile score.ras -o score.mid                 # as it sounds
rastrum compile article.typ
```

`--part horn1` engraves the part score of the part labelled `horn1` instead
of the full score, `--layout flutes` the #cross-link("/layout/parts.typ", reference: <layouts>)[layout]
that the project's `rastrum.toml` defines under `[layouts.flutes]` (into `score-flutes.pdf`), and `--only oboe --only horn1` a full score of just those
parts. `--template parts`, `--template lead-sheet` or `--template blank` engraves the input with
that #cross-link("/layout/templates.typ")[template], and `--template score` as a full
score, whatever the file's `#set layout(template: …)` says. In a work with #cross-link("/guide/movements.typ")[movements], `--movement adagio`
or `--movement 2` (repeatable, on `compile`, `build` and `parts`) engraves only
those movements.

#details(summary: [`rastrum compile --help`])[
{{#rastrum cli-help compile}}
]

= `rastrum watch` and `rastrum preview`
<rastrum-watch-and-rastrum-preview>
`rastrum watch score.ras` compiles, then compiles again whenever a file of the
project is saved (it is `compile --watch`). `rastrum preview score.ras` shows
the score in the browser and updates it as you edit. Both are incremental: a
recompilation reuses everything an edit did not change, so it takes a fraction
of a full compile. See #cross-link("/integration/live-preview.typ")[Live preview].

```sh
rastrum watch score.ras
rastrum preview score.ras --open
rastrum preview article.typ --root .
rastrum preview score.ras --jump "code -g {file}:{line}:{column}"
```

`--jump <command>` runs the command when you click a note, or anything else
written in the score (a dynamic, a slur, a clef, a barline, …), in the
preview, with `{file}`, `{line}` and `{column}` filled in, so the click opens
its source in your editor.

`--watch` (`-w`) on `compile`, `build` and `parts` rebuilds whenever any file
of the project changes, until you stop it with Ctrl-C:

```sh
rastrum build --watch
```

= `rastrum new`
<rastrum-new>
Creates a starting file for the given instruments:

```sh
rastrum new quartet.ras --instruments violin,violin,viola,cello
```

or for an ensemble in the #cross-link("/guide/ensembles.typ")[shorthand of orchestras, bands and choirs]:

```sh
rastrum new overture.ras --ensemble "2.2.2.2 - 2.2.0.0 - timp - strings"
rastrum new carol.ras --ensemble SATB.pf
```

With `--movements`, it creates a project folder for a work in several
movements, with `rastrum.toml`, a main file, and one file
per movement (`--layout by-movement`, the default) or per player and movement
(`--layout by-player`):

```sh
rastrum new quartet --instruments violin,violin,viola,cello --movements "Allegro,Adagio,Presto"
```

`--layout by-player` alone creates a folder with a file for every player.

= `rastrum check`
<rastrum-check>
Parses and builds the score without engraving. It prints every error, warning and piece of information
as the Rust compiler does: a code, the file, line and column, the source line
with the problem marked, and help with the fix (see
#cross-link("/reference/diagnostics.typ")[Diagnostics]). It also checks the Typst markup of
staff and system text. The exit status is non-zero if there are errors, which
makes it useful in CI and editor integrations; `--json` prints the diagnostics
as JSON instead, with their suggested fixes.

Diagnostics are in colour on a terminal; `--color never` (or the `NO_COLOR`
environment variable) turns that off and `--color always` forces it.

= `rastrum build`
<rastrum-build>
In a project that lists #cross-link("/layout/parts.typ", reference: <layouts>)[layouts] in `rastrum.toml`, writes
those: scores as `score-<layout>.pdf`, the one called `score` as `score.pdf`, and part scores in
`score.parts/`. `--layout flutes` writes only that one.

Otherwise, writes the full score and every part score: `score.pdf`, and
`score.parts/<label>.pdf` for each part. With `-o out/score.pdf` the part scores
go to `out/score.parts/`. See #cross-link("/layout/parts.typ")[Full score and part scores].
`-f musicxml` writes them all as #cross-link("/integration/musicxml.typ")[MusicXML],
and `-f mid` as #cross-link("/integration/midi.typ")[MIDI].

= `rastrum layouts`
<rastrum-layouts>
Lists what `rastrum build` writes, without engraving anything: each layout with its template,
its players and its file. `--json` prints the list as JSON.

= `rastrum parts`
<rastrum-parts>
Writes the part scores only: those that `build` writes, one file each, into a folder (default
`<score>.parts/`, or `-o <dir>`). Each file is named after the part's label.
`--part` (repeatable) picks which parts.

= `rastrum import`
<rastrum-import>
Reads files of other programs as Rastrum source:
#cross-link("/integration/musicxml.typ", reference: <musicxml-import>)[MusicXML] (`.musicxml`, `.xml`, `.mxl`)
and #cross-link("/integration/midi.typ", reference: <midi-import>)[MIDI] (`.mid`, `.midi`).

```sh
rastrum import quartet.mxl                # writes quartet.ras beside it
rastrum import quartet.mxl -o q.ras       # or where you say
rastrum import old/*.musicxml -o new      # many files, into a folder
rastrum import song.mid -o -              # to standard output
```

It lists what a file has that its score does not. A score that exists is written over only with `--force`.

#details(summary: [`rastrum import --help`])[
{{#rastrum cli-help import}}
]

= Projects
<projects>
In a folder with a `rastrum.toml` (or below one), `compile`, `build`, `parts`,
`check`, `migrate`, `engrave` and `svg` need no input file: they use the main file it
names. Compiling a file that the main file includes engraves it in context,
as that movement or that part of that movement. `[layouts.<name>]` tables define
the scores and part scores that `build` writes and `--layout` picks from. `rastrum = "0.2.0"`
#cross-link("/guide/multi-file.typ", reference: <pinning-the-version>)[pins the version]: another
`rastrum` fetches that one and has it run the command, unless given `--any-version`. `build` and `parts` write to
the project's `output` folder. See
#cross-link("/guide/multi-file.typ", reference: <the-project-file>)[Multi-file projects].

= Style flags
<style-flags>
The dedicated flags are shorthands for style settings and can be mixed with
`--set`. They are applied in the order given, so when two of them set the same
setting the later one wins: `--paper letter --set page.size=a3` engraves on A3.

#table(
  columns: 2,
  table.header([Flag], [Setting]),
  [`--paper <size>`],
  [`page.size`],
  [`--landscape`],
  [`page.orientation: landscape`],
  [`--staff-space <mm>`],
  [`page.staff-space`],
  [`--condensed`],
  [`condense.enabled: true`],
  [`--font <name>`],
  [`text.font`],
  [`--music-font <name or file>`],
  [`music.font`],
  [`--set key=value`],
  [any setting; the value is read as JSON when it parses (`0.6`, `true`, `["a","b"]`), else as text],
)

= Fonts
<fonts>
`--font-path <folder or file>` (repeatable) loads fonts from a folder, searched
with its subfolders, or from one font file: text fonts for `#set text(font: …)`
and SMuFL music fonts for `#set music(font: …)`. `RASTRUM_FONT_PATHS` and
`[fonts] paths` in `rastrum.toml` add more. `--ignore-system-fonts` (or
`ignore-system = true` under `[fonts]`) uses only the bundled fonts and the
font paths. See #cross-link("/layout/text.typ", reference: <your-own-fonts>)[Text and fonts].

= `rastrum style`, `rastrum commands`, `rastrum instruments`
<rastrum-style-rastrum-commands-rastrum-instruments>
Search the built-in tables. Add `--json` to `style` and `commands` for
machine-readable output.

= `rastrum explain`
<rastrum-explain>
`rastrum explain E0006` explains a diagnostic code, with an example of the
problem and its fix, as `rustc --explain` does. Without a code it lists every
code.

= `rastrum svg`
<rastrum-svg>
Writes all systems stacked into one standalone SVG with embedded text. No page
is involved: this is the quickest way to get an image of some music.

= `rastrum fonts`
<rastrum-fonts>
Downloads fonts for languages whose script the bundled fonts lack, and music fonts to use besides Bravura.

```sh
rastrum fonts                        # list them, with what is installed
rastrum fonts install ja             # a language, by its tag or name
rastrum fonts install hebrew leland  # several, languages and music fonts alike
```

They go to your own font folder, where rastrum and other programs find them, and a font that is
there already is left alone. These are the fonts that the installer offers:
#cross-link("/getting-started/installation.typ", reference: <fonts-the-installer-downloads>)[Fonts]
lists them and says where they go and come from. The download needs `curl` or `wget`, and each file is
checked against its SHA-256.

= `rastrum versions`
<rastrum-versions>
The versions fetched for projects that are #cross-link("/guide/multi-file.typ", reference: <pinning-the-version>)[pinned] to them.

```sh
rastrum versions                  # list them
rastrum versions fetch            # the one this folder's project asks for
rastrum versions fetch 0.2        # the newest 0.2, even if there is one already
rastrum versions remove 0.2.0
```

They are fetched when they are needed; `fetch` does it ahead, before working without a network. Each
is a folder in `~/.local/share/rastrum/versions` on Linux,
`~/Library/Application Support/rastrum/versions` on macOS and
`%LOCALAPPDATA%\rastrum\versions` on Windows, or in the folder that `RASTRUM_VERSIONS` names. The
download needs `curl` or `wget` and is checked against the release's checksums.

`new`, `migrate`, `mdbook`, `versions` and `fonts` always run in the version you call. Every other
command, `rastrum style` and `rastrum explain` included, runs in the version that the project asks
for.

= `rastrum migrate`
<rastrum-migrate>
In a project that is pinned to an older version, moves it to this one: the pin, and what no longer
works with it. `--dry-run` shows the changes. See
#cross-link("/guide/multi-file.typ", reference: <moving-to-a-newer-version>)[Moving to a newer version].

Given a Typst document, it does the same with the document and the scores in it:

```sh
rastrum migrate notes.typ --dry-run   # show what would change
rastrum migrate notes.typ             # rewrite notes.typ and the files it uses
```

#cross-link("/integration/typst.typ", reference: <moving-a-document>)[Moving a document to a newer version]
says what it finds.

Without a pin, it converts the notes of a very old score.
Note names follow the key signature (see
#cross-link("/guide/pitch.typ")[Pitch, octaves and accidentals]). Before that, a letter on
its own was always natural. `rastrum migrate` converts a score written the old
way, in place, so that it engraves exactly as before:

```sh
rastrum migrate old.ras --dry-run     # count the notes that would change
rastrum migrate old.ras               # rewrite old.ras and the files it includes
rastrum migrate                       # in a project: the main file and its includes
```

In D major an old `f` becomes `fn`, an old `f#` becomes `f` (the key already
gives it), and an old `fn`, which always printed its natural sign, becomes
`fn!`. Notes in the full score and in the part scores are converted. A note in
a variable that is played in several keys keeps its accidental written out, so
that it means the same in each; where that accidental is the key's own, it now
prints a cautionary (`cautionary.written`). Run it #strong[once] per score: a converted file is read the new way, so
converting it again would change it.

In a Typst document the notes stay as they are unless you ask, because every published version of
the package already reads them the new way. For a document that is older, add `--old-notes`, once:

```sh
rastrum migrate notes.typ --old-notes
```

It converts the scores written in the document and the `.ras` files it reads. If a score has an
error, no notes are converted in any of them.

= Typst
<typst>
`--typst <path>` (or `RASTRUM_TYPST`) typesets with an installed Typst, 0.15
or later, instead of the compiler built into rastrum. A rastrum built without
it (`cargo build -p rastrum-cli --no-default-features`) always does, running
`typst` from `PATH` unless told otherwise. The output is the same. See
#cross-link("/getting-started/installation.typ", reference: <using-the-typst-you-already-have>)[Using the Typst you already have].

= `rastrum profile`
<rastrum-profile>
Compiles once from cold caches and prints how long each phase took (parse,
evaluate, layout, typeset, PDF export), then how long a recompilation with
nothing changed takes. The editors' #strong[Profile] button shows the same table.

```sh
rastrum profile score.ras
```

= `rastrum lsp`
<rastrum-lsp>
The language server, over standard input and output: diagnostics,
completion, hovers, inlay hints, the live preview with click-to-source, and
export commands, for any editor. See #cross-link("/integration/editors.typ")[Other editors] and
#cross-link("/integration/language-server.typ")[Language server].

= `rastrum engrave`
<rastrum-engrave>
Prints the raw engraving as JSON: systems (SVG and text items), header, parts,
page geometry, the resolved style and diagnostics. The format is described in
#cross-link("/integration/rust.typ", reference: <the-output>)[Rust library].

= `rastrum mdbook`
<rastrum-mdbook>
The documentation preprocessor. See #cross-link("/integration/mdbook.typ")[Documentation preprocessor].
