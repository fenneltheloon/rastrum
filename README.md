# Rastrum

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/rastrum-logo-plan-dark.svg">
  <img src="assets/logo/rastrum-logo-plan.svg" alt="The Rastrum logo: rows of code run into a five-nibbed staff pen and come out as engraved music, and together they draw the r of the name" width="720">
</picture>

A music markup language and engraving engine written in Rust and built on Typst.
Scores can be embedded in any Typst document or typeset as standalone PDF, SVG or PNG, or exported as MusicXML or MIDI. `rastrum import` reads MusicXML and MIDI files.
Notation is drawn with the SMuFL font [Bravura](https://github.com/steinbergmedia/bravura), or any other SMuFL font you point it at (`#set music(font: "Leland")`).

```rastrum
#set info(title: [Minuet in G], composer: [Christian Petzold])
#key(g, major)
#time(3/4)
#tempo(4=112, parens: true)[Allegretto]

#part(piano)[
  #staff[ d4-p g,8( a b c) | d4 g,* g* | e'4( c8 d e f) | g4 g,* g* | ]
  #staff[ <g, b d>2 a4 | b2. | c2. | b2. | ]
]
```

## Quick start

To write scores in an application of its own, with your files, the source and a live preview side by side, download the desktop editor for Windows, macOS or Linux from the [releases page](https://github.com/fenneltheloon/rastrum/releases/latest). For the terminal:

```sh
cargo install rastrum-cli                     # the `rastrum` command, from crates.io
                                              # (or download a binary from the GitHub releases page)
./install.sh                                  # interactive installer: rastrum, fonts and your editors
                                              # (it asks whether to download the release or compile this checkout)
                                              # (.\install.ps1 on Windows; --yes skips the questions)
cargo build --release -p rastrum-cli          # or build by hand: target/release/rastrum
# already have Typst 0.15+? leave it out of the binary and use yours:
#   cargo build --release -p rastrum-cli --no-default-features
rastrum compile examples/minuet.ras           # → examples/minuet.pdf, page fitted to the music
rastrum compile score.ras -o score.png        # pdf | svg | png | musicxml | mxl | mid
rastrum compile score.ras --paper a4          # on paper, over as many pages as it takes
rastrum compile score.ras --condensed --set bar-numbers.show=all
rastrum style beams                           # list style settings
rastrum build examples/project/score.ras      # full score + one part score per part
rastrum compile score.ras --part horn1        # one part score
rastrum build examples/passacaglia/score.ras  # a large project: 16 players, 200 bars
rastrum parts examples/orchestra.ras          # every part score
rastrum check score.ras                       # errors, warnings & hints with source excerpts
rastrum migrate old.ras                       # convert a score from before note names followed the key
rastrum instruments sax                       # browse instrument defaults
rastrum new quartet.ras --instruments violin,violin,viola,cello
```

In a Typst document (import versions listed on [Typst Universe](https://typst.app/universe) as `@preview/rastrum:<version>`; for others, copy or symlink `typst/rastrum` to your local package directory as `rastrum/0.1.0`):

```typst
#import "@local/rastrum:0.1.0": score, rastrum-blocks

#score(read("minuet.ras"))                 // fills the available width
#score(staff-space: 1.5mm, transpose: "concert", read("orchestra.ras"))

#show: rastrum-blocks                       // render ```rastrum raw blocks as scores
```

`rastrum compile doc.typ` also works. The CLI bundles the package as `@local/rastrum:0.1.0`.

## Editors

The desktop editor (`rastrum-editor`) has any number of live previews with click-to-source, completion, quick fixes, light and dark themes, and this documentation for reading offline. Its installers can also set up the `rastrum` command, the Typst package, fonts and other editors. See the documentation's *The desktop editor* chapter.

`rastrum lsp` is a language server with a live preview built in: diagnostics with quick fixes, completion and score templates, hovers, inlay hints (bar numbers, pitches, durations), click-to-source in the preview and a preview that follows the cursor. It uses the project's `rastrum.toml` (main file, output folder, fonts), and can wait for you to save instead of following your typing. `editors/` has support for VS Code, Neovim and Vim, Emacs, Zed, JetBrains IDEs, Helix and Notepad++, including a tree-sitter grammar. `./install.sh` sets up the editors it finds. See the documentation's *Other editors* chapter.

## The language

### Notes

| Write | Meaning |
|---|---|
| `c d e f g a b` | pitch names, which follow the key signature: in D major `f` is F♯ |
| `s` `f` `ss` `ff` `n` | sharp, flat, double sharp, double flat, natural (`sss`, `fff` triple), replacing the key's: `fs`, `bf` (B♭), `eff`, `css`, `fn` (F♮ in D major) |
| `#` `b` `x` `bb` | the same accidentals, written the other way: `f#`, `bb` (B♭), `cx`, `ebb` |
| `!` `?` | always show the accidental / show a cautionary one in parentheses: `fs!`, `bf?` |
| `'` `,` | octave up / down from the relative choice (see below) |
| `1 2 4 8 16 32 64 128`, `0` | duration (`0` is a breve); dots follow: `4.` `8..` |
| `*` `_` `^` `>` | staccato, tenuto, marcato, accent: `c4*>` |
| `r4` `R` `R*4` `s4` | rest, full-measure rest, four measures of rest, invisible spacer |
| `<c e g>2` | chord |
| `~` | tie: `c2~ c8` |
| `(` `)` | slur: `(c d e)` or LilyPond-style `c( d e)` |
| `[` `]` | manual beam |
| `|` `||` `|.` `|:` `:|` `:|:` `|!` | barlines; `|` is also a bar check, the others can stand inside a bar |
| `#chords[ Cmaj7 s2 F s2 ]` | chord symbols on spacers, beside a staff or (at the top level) for the whole score (`b`/`#` render as ♭/♯) |
| `#numerals[ I 2 V6/5 2 ]` `c4 #numeral[V7]` | Roman numerals, as a line like `#chords` or on a note |
| `#figured-bass[ <6>2 <6 4>2 ]` `c4 #figures[6]` | figured bass, as a line like `#chords` or on a note |
| `#tuplet(3)[ c8 d e ]`, `#tuplet(5:4)[ … ]` | tuplets, one for each three (or five) notes (`#tuplet(3:2)[ … ]` also works; `unit: 8` names the note value counted) |

Durations carry forward, so `c4 d e f` is four quarter notes.
Pitches are **relative**: each note goes to the octave closest to the previous note, and `'`/`,` shift from there.
The first note of a staff is placed relative to the middle line of the instrument's clef.
Input is always in **concert pitch**. Transposing instruments are written transposed automatically.

### Named (overlapping) slurs and hairpins

Plain `(` `)` slurs nest. Give spans a name with `@` to overlap them freely:

```rastrum
(@phrase c4 (d e) f | g a b c )@phrase     // a phrase mark over two inner slurs
(@a e4 (@b f g )@a a )@b                   // two crossing slurs
c4-<@x d e-<@y f | g a-!@y b c-!@x             // overlapping hairpins, stacked in lanes
```

A dynamic such as `ff` ends only the unnamed hairpin. Named hairpins end with `-!@name`,
or when another hairpin with the same name starts.

### Commands (after a note unless noted)

Put whitespace between a note and a command, and between two commands: `c4 fermata`, `fs fermata`. Dynamics and hairpins attach to the note with `-`: `c4-p`, `c4-f-<`, `e2-!`. As in Typst's math mode, a command given no arguments or content is written bare (`fermata`, `mark`); one with arguments or content takes `#` (`#mark[B]`, `#key(d, major)`). Right after a note name, `#` is always a sharp.

* Dynamics, attached to the note with `-`: `c4-p`, `c4-f`, `-ppp … -fff -fp -sf -sfz -sffz -rfz -fz -n`
* Hairpins, attached with `-`: `-<`, `->`, `-!` (`#<(dashed)`, `#>(dotted, parentheses: true)` for styled ones); *cresc. - - -* and *dim.* in words with `#cresc` and `#dim` (line style, *poco a poco*, texts along the line, or `#cresc(hairpin)`); joined with a dynamic: `-p<` / `-mf>` (start on it), `-!f` (end on it); several in a row: `c4-f-<`
* Articulations and ornaments: `fermata staccatissimo trill turn mordent prall upbow downbow harmonic open stopped snap breath caesura`
* Options for one object, on every object of the notation: `#prall(scale: 1.1)`, `#accent(color: red)[ c4 d ]`, `#slur(dashed)[ … ]`, `#note(opacity: 50%)[c4]`; `scale`, `dx`, `dy`, `rotate`, `skew`, `origin`, `color`, `opacity`, `hide` and its own, such as `placement`
* Playing techniques, on notation and tab staves: `#slide` `#gliss` `#bend` `#prebend` `#harmonic(artificial)` `#vibrato` `#palm-mute[ … ]` `#let-ring[ … ]`
* Staff and system text: `c4^"dolce"` (above), `c4_"pizz."` (below), `c4-"cantabile"` (automatic); Typst markup and options with `#markup`, e.g. `c4_#markup(size: 9pt)[_sub._ #p]`; in `#global[ … ]` it is system text
* Typst: a ```` ```typst … ``` ```` block between the parts and movements is typeset where it is written (a preface, a legend, images, tables), and its `#let` and `#import` names work in all the score's markup, show rules and header fields
* Pedal: `ped`, `pedup`
* Structure (placed where they occur): `#key(d, major)`, `#time(6/8)`, `#time(3+2+2/8)`, `#time(common)`, `#time(none)` (free meter), `#bar-length(5/4)`, `#cadenza[ … ]`, `#clef(bass)`, `#instrument-change(piccolo)`, `#tempo(4.=120)[Allegro]`, `#partial(4)`, `mark` (auto letters) or `#mark[B]`, `#volta(1)`, `segno`, `coda`, `break`, `#ottava(1)` / `#ottava(0)`
* Voices: `stemup`, `stemdown`, `stemauto`
* Grace notes: `#grace[e16 fs]`, `#acciaccatura[e8]`

Keys take any mode: `major minor dorian phrygian lydian mixolydian locrian`, or `none`.

### Structure

```rastrum
#set info(
  title: […],
  subtitle: […],
  composer: […],
  arranger: […],
  lyricist: […],
  opus: […],
  copyright: […],
)
#key(bf, major)
#time(4/4)
#tempo(4=72)[Andante]
#transpose(concert)            // engrave in concert pitch (default: written)

#let motif = [ c8 d e f ]     // reusable music: insert with #motif
#include "parts/horn.ras"     // multi-file projects (also inside parts, lyrics, style)
#global[ s1*8 #key(a, major) ] // score-wide changes; `time`/`key` inside a part are local to it
#set beams(thickness: 0.6) #set page(paper: "letter")   // any engraving setting

#part(violin1, name: "Violin I", short: "Vln. I")[ … ]     // label: instrument id + optional number; full and short names
#part(horn)[ R*4 | #cue(@violin1)[R*2] | c1 ]   // cue: the violin's notes, read live, small over the rests
#part(piano)[
  #staff[ #voices[ … ][ … ] ]              // two voices: stems up / down
  #staff[ #clef(bass) … ]
]
#part(soprano)[
  c4 d e f |
  #lyrics(verse: "1.")[ Glo- ri- a _ in ex- cel- sis ]  // `-` hyphenates, `_` skips a note (melisma)
  #lyrics(verse: "2.")[ second verse, and~so on ]        // `~` puts two words on one note
]
#part(drums)[
  #voices[ hh8 hh <hh sn> hh hh hh <hh sn> hh ][ bd4 r8 bd bd4 r ]
]

#set score(transpose: concert, page: (paper: "a3"))      // full-score settings
#set part(page: (paper: "a4"))                           // part-score settings
#set part(@horn, info: (subtitle: [Horn in F]))         // one part score
// #only(in: parts)[break] keeps commands in the part scores only

// A work in movements: each movement holds the parts that play in it.
#movement(adagio, title: "Adagio")[                             // handle and full name, both optional
  #part(flute)[ #include "parts/flute/2.ras" ]                  // one file per player; anyone missing is tacet
]
```

Notes inside a slur get no syllable, and an extender line is drawn after them.
Bar lines inside `#lyrics` are ignored, so you can use them to keep your place.

### Instruments

Clefs and octave lines are chosen to fit the music, among those each instrument's players read; `#clef(tenor)` and `#ottava(1)` set them by hand and `#clef(auto)` and `#ottava(auto)` hand them back.

There are over 100 instruments with default clefs, transpositions, ranges (out-of-range notes produce a warning), staff counts and family brackets.
Run `rastrum instruments` for the full table. Some examples:

* **Orchestral**: `piccolo` (+8ve), `flute`, `oboe`, `english-horn` (−P5), `clarinet` (B♭), `clarinet-a`, `bass-clarinet`, `bassoon`, `horn` (F, no key signature), `trumpet` (B♭), `trombone`, `tuba`, `timpani`, `glockenspiel` (+2 8ves), `xylophone`, `harp`, `lever-harp`, `celesta`, `violin`, `viola` (alto clef), `cello`, `double-bass` (−8ve)
* **Jazz**: `alto-sax` (−M6), `tenor-sax` (−M9), `baritone-sax` (−M13), `flugelhorn`, `vibraphone`, `jazz-guitar`, `upright-bass`, `drums`
* **Popular**: `voice`, `electric-guitar` (treble 8vb clef), `bass-guitar` (−8ve), `keyboard`, `synth`, `drums`
* **Choral**: `soprano`, `mezzo-soprano`, `alto`, `tenor` (treble 8vb), `baritone`, `bass`. Vocal staves place dynamics above the staff to keep them clear of lyrics.
* **World**: `sitar`, `bansuri`, `tabla` (2-line staff, bols `dha ge na tin ka`), `oud`, `qanun`, `ney`, `erhu`, `pipa`, `guzheng`, `koto`, `shakuhachi`, `shamisen`, `gayageum`, `djembe`, `kora`, `mbira`, `steelpan`, `congas`, `cajon`, `charango`, `bouzouki`, `tin-whistle` (+8ve), `bagpipes` (no key signature), `bodhran`, `hardanger-fiddle`, `didgeridoo`, …

Drum kit names on a 5-line staff: `bd sn ss hh hho hhp ride rb cr spl ch tomh tomm ft ftl cb tamb cl wb`.
On 1- or 2-line staves: `x`/`tone`, `hi`/`slap`, `lo`/`bass`, `mute`, `rim`.

## Documentation

The full manual is a book of Typst pages in `docs/`, built with
[shiroa](https://github.com/Myriad-Dreamin/shiroa): every notation concept with
worked examples (engraved from source at build time by the Typst package),
layout and style guides, and references for every style setting, command and
instrument, generated from the code so they never fall out of date.

```sh
# shiroa 0.4: https://github.com/Myriad-Dreamin/shiroa/releases
shiroa serve --root . --mode static-html --font-path assets/fonts docs
```

The Rust API, documented from the comments in the source, is on docs.rs:
[`rastrum-core`](https://docs.rs/rastrum-core) and
[`rastrum-ide`](https://docs.rs/rastrum-ide).

Highlights:

* **Style system**: 126 settings in 18 groups (`page`, `text`, `beams`, `slurs`, `dynamics`, `condense`, …), set in set rules, with `--set key=value`, or Typst's `style:` argument.
* **Pages**: one long system on a page fitted to the music by default (`auto`), like a galley view; a set width with `height: auto` for one long page to scroll; or any named paper (`a4`, `letter`, `concert`, …) or a custom `230mm x 305mm`.
* **Text**: Noto Serif by default for all text, titles included, and the document's own font in a Typst document (`text.font`; `text.display-font` picks another font for titles); the CLI embeds Noto Serif and Noto Sans as variable fonts (every weight and width). Variable fonts work for text (`weight`, `stretch`, `variations`) and for music (`music.variations`). `--font-path` (or `[fonts] paths` in rastrum.toml) adds your own text and music fonts.
* **Polymeter**: time and key signatures belong to parts; meters with the same number of beats (3/4 and 9/8, 4/4 and 12/8) line up bar for bar, others where their barlines coincide (`polymeter.align`).
* **System dividers**: on by default between the systems of scores with ten or more parts (`#set system-dividers(show: none)` turns them off).
* **Condensed scores**: `condense.enabled` pairs like instruments (a2, 1., 2., chords or voices) hides empty staves, and gives a player who changes instrument a staff of their own.
* **Multi-file projects**: `#include` parts, lyrics and house styles; `#part(flute)[ #include "parts/flute/2.ras" ]` in a movement for one file per player; an optional `rastrum.toml` so every command works from any folder of the project, compiles one included file in context and rebuilds with `--watch`.
* **Movements**: `#movement(adagio, title: "Adagio")[ … ]` blocks with headings, tacet lines in part scores, `#attacca`, and bar numbers that restart or run on.
* **Accidentals**: common-practice, Second Viennese School or modernist duration rules, with cautionary accidentals (plain or in parentheses) for every common case, trill intervals and split-stem altered unisons. See `accidentals`, `cautionary` and related style groups.
* **Beaming**: automatic by meter, `[ ]` manual beams, `#nobeam`, `#autobeam(off)`, `#beamgroups(3+3+2)`, or for each note value, `#beamgroups(8: 6, 16: 4)`.

## Architecture

[Architecture](docs/design/architecture.typ) in the book has a diagram of how these fit together.

```
crates/rastrum-core     parser → semantic model → engraver → SVG + text overlays
  build.rs              extracts Bravura outlines + SMuFL metadata into a compact table
  src/parser.rs         hand-written parser with line/column diagnostics
  src/model.rs          relative pitch, measures, ties across barlines, transposition,
                        lyric alignment, named spans
  src/accidentals.rs    printed and cautionary accidentals (common practice,
                        Second Viennese School, modernist)
  src/layout.rs         spacing, line breaking, justification, stems, beams, slurs,
                        ties, tuplets, dynamics, hairpins, lyrics, brackets, …
  src/instruments.rs    instrument and drum-map database
crates/rastrum-plugin   Typst WebAssembly plugin (wasm-minimal-protocol, no extra deps)
crates/rastrum-cli      `rastrum` binary; embeds the Typst compiler for PDF/SVG/PNG
                        (feature `embed-typst`, default; without it, runs `typst`)
crates/rastrum-editor   the desktop editor, built with iced
typst/rastrum           the Typst package (lib.typ + rastrum.wasm)
```

The engraver returns **one SVG per system**, plus positioned **text items** (lyrics, chord symbols, names, tempo marks, …).
Typst places the systems as separate blocks, so long scores break across pages naturally.
Text is set with the document's own fonts, and each text item has a `role` that you can style:

```typst
#score(read("song.ras"), styles: (chord: (font: "Inter", weight: "bold"), lyric: (style: "italic")))
```

`engrave(src, width: …)` returns the raw engraving (`systems`, `header`, `parts`, `diagnostics`).
Use it to build your own layouts, such as two-column exercises, flash cards or analysis overlays.

### Rebuilding the plugin

```sh
rustup target add wasm32-unknown-unknown
./scripts/build-plugin.sh                  # rebuilds typst/rastrum/rastrum.wasm
cargo build -p rastrum-cli                 # the CLI embeds the package at build time
```

## Status and roadmap

Working now: everything shown in `examples/` (piano, harp pedal diagrams, lever harps, organ registration and stop jambs, chorale with verses, lead sheet, orchestra with transposed parts, rock band with drum kit, world instruments, tuplets, grace notes, ottavas, voltas, repeats, multi-measure rests in parts, part scores with live cues).

Planned:
- cross-staff beaming
- tremolos
- courtesy key/time signatures at line ends
- a watch mode and an LSP for editors
- collision avoidance between dynamics and lyrics in dense passages

## License

Code: Apache-2.0. Bravura and the Noto fonts are licensed under the SIL Open Font License (`assets/bravura/OFL.txt`, `assets/fonts/*/OFL.txt`).
Only outlines and metrics of the glyphs used are embedded in the build.
