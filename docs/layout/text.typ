#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Text and fonts")

Music symbols come from a SMuFL music font, #strong[Bravura] by default. All text
(title, names, lyrics, tempo marks, expressions, chord symbols) uses #strong[Noto
Serif] by default. In a Typst document that uses the
#cross-link("/integration/typst.typ")[Rastrum package], the default is the document's own font instead.
Change the text font with `text.font`:

```rastrum
#set text(font: "Noto Sans")
#tempo[Andante]
#part(violin)[ c4^"dolce" d e f | g1 ]
```

`text.display-font` sets the font of the title, subtitle and movement
headings. When it is empty (the default) they use `text.font`.
`text.lyric-font`, `text.chord-font` and `text.numeral-font` set separate fonts
for lyrics, chord symbols and Roman numerals. Tablature fret numbers use `text.tab-font`, #strong[Noto Sans] by default (in a Typst document, `text.font`),
and their size is `tab.fret-size` (see #cross-link("/guide/tablature.typ")[tablature]). Sizes are set per kind of text: `text.lyric-size`, `text.chord-size`, `text.numeral-size`,
`text.expression-size`, `text.tempo-size`, `text.name-size`,
`text.rehearsal-size`, `text.volta-size` and `text.label-size`, in staff spaces.
The title block uses `text.title-size`, `text.subtitle-size` and
`text.header-size`, in points.

= How text is set
<how-text-is-set>
The engraver does not draw text itself. For each system it returns a list of
positioned text items, each with a #strong[role] (`lyric`, `chord`, `numeral`, `figured-bass` for its words, `name`, `tempo`,
`expression` for staff text, `system-text`, `measure-number`, `rehearsal`, `tuplet`, `ottava`, `volta`,
`label`, `tab` for fret numbers, `palm-mute`, `let-ring`, `harmonic`, `bend`, `slide` and `slur-letter` for #cross-link("/guide/tablature.typ", reference: <playing-techniques>)[playing techniques], `tuning` for tuning and capo labels, `fingering`, `fingering-diagram` for the names of keys, `pluck`, `string-number`, `position`, `barre`, `sul` and `hand` for #cross-link("/guide/fingering.typ")[fingering]). Typst sets them, so the text gets real font shaping, kerning and
fallback. Each role is an element that #cross-link("/layout/rules.typ")[set and show rules] name,
so the score itself restyles its text:

```rastrum
#show chords: set text(weight: "bold")
#show lyrics: set text(style: "italic")
#part(soprano)[ #chords[ C s1 | G7 s1 ] c'4 d e f | g1 | #lyrics[ la la la la la ] ]
```

The engraver lays the music out before Typst sets the text, so it needs to
know how wide and how tall each text will be. It knows this for plain text in
Noto Serif. Where that does not hold (another font, italics, markup, a show
rule that changes the size or adds a frame), Typst first measures the text as
it will be set, and the engraver gives it that much room. So notes are as far apart as their lyrics
and chord symbols need in the font you choose, and the staves start where the
instrument names end. The same goes for Roman numerals, staff and system text, tempo and
rehearsal marks, the texts of `#line`, `#cresc` and technique lines, labels, and
harp pedal, drawbar and organ markings. The room for texts of a few letters or
digits (fingerings, fret numbers, tuplet numbers, bends, tunings) and for the words of figured bass is still
estimated from Noto Serif's widths.

In Typst, the `styles:` argument still maps a role to extra `text()`
arguments, below every rule of the score.

Staff and system text (`^"dolce"`, `#markup[…]`) is Typst markup: Typst
evaluates it, applies the rules and then the text's own options, so
`#markup(fill: red)[…]` wins over `#show markup: set text(fill: blue)`. See
#cross-link("/guide/text.typ")[Staff and system text].

= Bundled fonts
<bundled-fonts>
The command-line tool embeds these fonts, so scores look the same on every
machine:

#table(
  columns: 2,
  table.header([Font], [Used for]),
  [Bravura],
  [music symbols (`music.font`)],
  [Noto Serif],
  [all text, titles included (`text.font`)],
  [Noto Sans],
  [tablature fret numbers (`text.tab-font`)],
  [Noto Music],
  [music symbols in text (♩ ♪ ♭ ♮ ♯, 𝄞, …)],
  [DejaVu Sans Mono],
  [code in markup (text between backticks), as in Typst],
  [New Computer Modern Math],
  [equations in markup (`#markup[$x^2$]`), as in Typst],
)

Noto Music is the fallback for the music symbols of Unicode, which Noto Serif
and Noto Sans lack: the note and accidental signs (U+2669 to U+266F) and the
whole Musical Symbols block (U+1D100 to U+1D1FF). Type them in any text,
`#tempo[Allegro (♩ = 120)]` or `^"in B♭"`, and they come from Noto Music
unless the text font has them. A dynamic in markup (`#p`) is still drawn
in the music font (see #cross-link("/guide/text.typ")[Staff and system text]).

Noto Music draws ♩ ♪ ♫ ♬ barely taller than a lowercase letter and its
accidentals a little short of a capital, so score text enlarges them: the
note signs by 1.8, to the size of 𝅘𝅥 (a quarter note about as tall as the
text's em, like a metronome mark's note), and every accidental (♭ ♮ ♯, 𝄪 𝄫
and the quarter-tone signs) by 1.2, so a flat's top is just over cap height,
as in chord symbols. The rest of the Musical Symbols block keeps Noto Music's
size, a staff one em high, so 𝄞 is about 1.75 em tall. The sizes are tuned
to Noto Music: with a text font that has its own music symbols, they may
come out larger than that font meant.

Noto Serif and Noto Sans are variable fonts, upright and italic: every weight from 100
to 900 and every width from 62.5% to 100% is there (see
#link(<variable-fonts>)[variable fonts]).

== Other languages
<other-languages>
The bundled Noto fonts cover the Latin, Greek and Cyrillic scripts. For other scripts
(Chinese, Japanese, Korean, Arabic, Hebrew, Devanagari, …), download the Noto font of your
language:

```sh
rastrum fonts                    # list the languages and music fonts
rastrum fonts install ja he      # Japanese and Hebrew
```

Rastrum then uses it by itself for the characters the bundled fonts lack. Any other font on
your system or in a font path does as well. The
#cross-link("/getting-started/installation.typ", reference: <fonts-the-installer-downloads>)[installer]
offers the same fonts, and lists them.

Characters that no font has are drawn as boxes, and a warning names the font to install:

```text
warning: no font has the characters `日本語`: they are drawn as boxes
  = help: install one for the language: `rastrum fonts install` with `zh-hans` (Chinese (Simplified)), `zh-hant` (Chinese (Traditional)), `ja` (Japanese)
```

When you use the Typst package with the standard `typst` binary, the fonts
come from Typst: install the Noto fonts, Noto Music included (or set others), and pass
`--font-path` to `typst` for fonts in a folder.

= Your own fonts
<your-own-fonts>
Fonts installed on your system are available by family name. To use font
files that are not installed, point rastrum at them with a #strong[font path]: a
folder (searched with its subfolders) or a single font file.

```sh
rastrum compile score.ras --font-path fonts/ --font-path ~/Downloads/EBGaramond.ttf
```

Font paths also come from `RASTRUM_FONT_PATHS` (separated like `PATH`) and
from the project file, relative to it:

```toml
# rastrum.toml
[project]
main = "score.ras"

[fonts]
paths = ["fonts/"]
ignore-system = false   # true: only the bundled fonts and these paths
```

`--ignore-system-fonts` leaves out the system's fonts, for output that does not
depend on the machine. Fonts in the font paths come before the bundled ones,
so a newer Noto Serif in a font path replaces the bundled one. Then name the
family in a set rule:

```rastrum
#set text(display-font: "Noto Sans")   // titles in Noto Sans, the rest in Noto Serif
#set info(title: "Étude")
#part(flute)[ c'4 d e f | g1 ]
```

= Variable fonts
<variable-fonts>
A variable font holds a whole range of designs along its #strong[axes]: weight
(`wght`), width (`wdth`), optical size (`opsz`), slant and any axis of the
font's own. Typst sets the standard axes from the usual `text()` arguments:
`weight` sets `wght`, `stretch` sets `wdth`, and `size` sets `opsz`. Any
weight works, not only regular and bold:

```rastrum
#set info(title: "Nocturne")
#show title: set text(weight: 300)
#show tempo: set text(weight: 600, stretch: 87.5%)
#tempo[Lento]
#part(violin)[ c4^"dolce" d e f | g1 ]
```

`variations` sets axes directly, including a font's own axes:

```rastrum
#set text(variations: (wght: 350, wdth: 90))
#show mark: set text(variations: (wght: 800))
#part(violin)[ c4^"leggiero" d e f | #mark g1 ]
```

Variable fonts in the font paths and on the system work the same way.

= The music font
<the-music-font>
Any #link("https://www.smufl.org")[SMuFL] font can draw the music: Bravura (built in),
Leland, Petaluma, Finale Maestro, Sebastian and others. The
#cross-link("/getting-started/installation.typ", reference: <fonts-the-installer-downloads>)[installer]
and `rastrum fonts install` (`rastrum fonts install leland`) download them with their metadata. Name the font with
`#set music(font: …)` or `--music-font`:

#example(render: false, ```rastrum
#set music(font: "Leland")
```)

The value is a family name or the path of a font file:

- A #strong[family name] (`"Leland"`) is looked up in the font paths, then in the
  system's fonts.
- A #strong[path] (`"fonts/Leland.otf"`: it ends in `.otf`, `.ttf`, `.otc` or
  `.ttc`, or has a `/`) is relative to the main score file.

SMuFL fonts come with a #strong[metadata file] (`leland_metadata.json`) that gives
each glyph's box and the anchors where stems and flags attach. Rastrum looks
for it beside the font file (`<font file name>_metadata.json`,
`<family>_metadata.json` or `metadata.json`), then in the standard SMuFL
folders: `~/.local/share/SMuFL/Fonts/<Family>/` and
`/usr/share/SMuFL/Fonts/<Family>/` on Linux,
`~/Library/Application Support/SMuFL/Fonts/<Family>/` and
`/Library/Application Support/SMuFL/Fonts/<Family>/` on macOS,
`%LOCALAPPDATA%\SMuFL\Fonts\<Family>\` and
`%COMMONPROGRAMFILES%\SMuFL\Fonts\<Family>\` on Windows. Name it yourself
with `metadata`:

#example(render: false, ```rastrum
#set music(font: "fonts/Leland.otf", metadata: "fonts/leland_metadata.json")
```)

A #strong[variable] SMuFL font is drawn at the axis values in `variations`, as
`tag: value` pairs:

#example(render: false, ```rastrum
#set music(font: "fonts/MyVariableFont.otf", variations: ("wght: 500", "opsz: 20"))
```)

The CLI takes `--set music.variations="wght: 500, opsz: 20"`. At values
other than the font's defaults, glyph boxes and advances are measured from
the instanced outlines (the metadata describes the default instance), and an
axis the font does not have is an error that lists the font's axes.

The metadata also says how thick the font's designer wants the lines that go
with its glyphs (`engravingDefaults`). Rastrum draws staff lines, ledger lines,
stems, beams, slurs, ties, barlines, brackets, hairpins, tuplet brackets, lyric
extenders, octave lines, repeat endings and the frames of rehearsal marks with
those values. Your own settings win over the font's, and what the font does not
give keeps Rastrum's default:

#example(render: false, ```rastrum
#set music(font: "Leland")
#set notes(stem-thickness: 0.13)   // the rest as Leland recommends
```)

For Rastrum's own thicknesses, which are made for Bravura, with any font:

#example(render: false, ```rastrum
#set music(font: "Leland", use-font-defaults: false)
```)

The music font is one per score: set it at the top of the main file, or in
`#set score(…)` / `#set part(…)` for one kind of output.

Rastrum warns (#cross-link("/reference/diagnostics/warnings.typ", reference: <w0016>)[W0016]) and draws in Bravura when:

- the font is not found;
- the font has no metadata (the music is drawn, but stems attach at the
  noteheads' edges rather than at the font's anchors);
- the font lacks a glyph the score uses: that glyph is drawn from Bravura.

Dynamics of several letters (`ff`, `sfz`, `mp`) are drawn with the font's
precomposed SMuFL glyphs (`dynamicFF`, `dynamicSforzato`, …), whose letters
are designed to join: the crossbars of `fff` meet. When the font lacks one,
the letters are set one by one, by their advance widths and the font's own
kerning between them (its OpenType `kern` feature or `kern` table), never
with Bravura's precomposed glyph and without a warning.

In Typst, plugins cannot read files, so pass the font itself:

```typst
#score(read("song.ras"),
  music-font: read("fonts/Leland.otf", encoding: none),
  music-font-metadata: read("fonts/leland_metadata.json"))
```
