# Typst package

```typst
#import "@local/rastrum:0.1.0": score, rastrum-blocks
```

## Functions

### `score`

Engraves a score and places it in the document, filling the available width.

```typst
#score(
  source,               // str | raw block | bytes: the Rastrum source
  staff-space: auto,    // length: staff size; auto = the style's page.staff-space
  width: auto,          // length: system width; auto = available width
  header: false,        // bool: typeset the title block from the header fields
  system-gap: auto,     // length: space between systems; auto = page.system-gap
  style: (:),           // dictionary: style overrides
  styles: default-styles, // dictionary: text() arguments per text role
  font: auto,           // str | array: font for all text; auto = text.font
  loader: none,         // function: path => read(path), for includes
  files: (:),           // dictionary: path → text, preloaded includes
  scope: (:),           // dictionary: Typst names the score's show rules and markup may use
  transpose: none,      // "written" | "concert"
  parts: none,          // array: a smaller full score of these parts (labels, indices or names)
  part: none,           // str: the part score of the part with this label, with its cues
  template: none,       // "score" | "parts" | "lead-sheet" | "blank"; none = the score's #set layout(template: …)
  movements: none,      // array: in a work with movements, only these (handles or numbers)
  music-font: none,     // bytes: a SMuFL music font file; none = Bravura
  music-font-metadata: none, // str | bytes: the font's SMuFL metadata JSON
)
```

Systems are separate blocks, so a long score breaks across pages like text.
Examples:

```typst
#score(read("minuet.ras"))
#score(read("orchestra.ras"), transpose: "concert", staff-space: 1.2mm)
#score(read("song/score.ras"), loader: p => read("song/" + p))
#score(read("orchestra.ras"), part: "horn1")   // the horn 1 part score
#score(read("blues.ras"), template: "lead-sheet")
#score(```rastrum
  #key(g, major)
  #part(violin)[ g4 a b c | d1 ]
```, style: ("bar-numbers.show": "none"))
```

### Set and show rules, and your own functions

The score's [set and show rules](../layout/rules.md) are evaluated by Typst
when the text is typeset. They see Typst's standard library; to use your own
functions in them, pass them in `scope:`:

```typst
#let spaced(it) = text(tracking: 0.1em, upper(it))
#score(scope: (spaced: spaced), ```rastrum
  #show tempo: spaced
  #part(violin)[ #tempo[Allegro] g4 a b c | d1 ]
```)
```

The rules of the surrounding document do not reach into the score, so a
document's `#set text(…)` leaves the score's text alone; the score's own rules
and `font:` decide it.

### `rastrum-blocks`

A show rule that engraves every ```` ```rastrum ```` (or ```` ```ras ````) raw
block. Extra arguments are passed to `score`:

```typst
#show: rastrum-blocks
#show: rastrum-blocks.with(style: ("text.font": "EB Garamond"))
```

### `score-document`

A complete standalone document: page setup from the style, title block and
music. Use it as the whole content of a `.typ` file:

```typst
#import "@local/rastrum:0.1.0": score-document
#score-document(read("score.ras"), paper: "us-letter", style: ("condense.enabled": true))
```

Arguments: `source`, `paper` (sets `page.size`), `landscape` (bool), `style`,
`font`, `loader`, `files`, plus `transpose`, `parts`, `part` and `movements`.

In a work with [movements](../guide/movements.md), each movement starts with
its heading, on a new page where `movements.start` says so. `score` embedded in
a document never breaks pages: a movement that would start a page starts after
a gap instead. With a single movement (`movements: ("adagio",)`), `score`
leaves out its heading unless you pass `header: true`.

### `part-scores`

Every part score of a project in one document, each starting on a new page with
its own page setup, title block and page numbers. The score's `#parts[ … ]`
settings apply, and each part shows its [cues](../guide/cues.md).

```typst
#import "@local/rastrum:0.1.0": part-scores
#part-scores(read("score.ras"), loader: path => read(path), paper: "a4")
#part-scores(read("score.ras"), loader: path => read(path), parts: ("oboe", "horn1"))
```

Arguments: `source`, `parts` (labels; `auto` for every part that gets a part
score), `paper`, `style`, `font`, `loader`, `files`, plus `transpose`.

A part score of a set bound with `page.binding: "duplex"` or `"booklet"` starts
on a right-hand page, so the parts can be printed in one go and separated.
Each part score has the [part layout](../layout/parts.md#the-part-layout):
its name at the top left of the first page, a running header and page numbers
in the outer top corners.

### `booklet`

Imposes a PDF as a saddle-stitched booklet: its pages, padded with blank ones
to a multiple of four, two to a sheet twice as wide, in the order that folds
into the book (see [booklets](../layout/pages.md#booklets)). `rastrum compile`
does this itself for a score with `page.binding: "booklet"`, with its
built-in Typst or an installed one; use `booklet` for a PDF written another
way, such as a Typst document of your own.

```typst
#import "@local/rastrum:0.1.0": booklet
#booklet(read("horn.pdf", encoding: none), pages: 6)
```

Arguments: `pdf` (the PDF's bytes) and `pages` (how many pages it has).

### `part-labels`

The labels of the parts that get a part score, in score order: every part, or
those named by the score's `#parts(@…, @…)` blocks. A part score that several
players share is a file of their parts, engraved with `template: "parts"`
(see [Part scores of several players](../layout/parts.md#part-scores-of-several-players)).

### `movement-titles`

The full names of a work's movements, in order (`none` for a movement without
one). Empty for a work without `#movement` blocks.

```typst
#for (i, t) in movement-titles(read("quartet.ras"), loader: p => read(p)).enumerate() [
  + #t
]
```

### `engrave`

Runs the engraver and returns the raw result as a dictionary (see
[the output format](rust.md#the-output)). Use it to build your own layouts:
exercise sheets, flash cards, analysis with annotations.

```typst
#let data = engrave(read("etude.ras"), line-width: 120mm)
#for sys in data.systems [ #render-system(sys, staff-space: staff-space-of(data), style: data.style) ]
```

Arguments: `source`, `width` (staff spaces), `line-width` (length), `style`,
`transpose`, `parts`, `part`, `movements`, `loader`, `files`.

### Building blocks

| Function | Purpose |
|---|---|
| `render-system(sys, staff-space:, styles:, font:, style:, scopes:, scope:)` | one system as a box; `scopes` is `data.scopes` (the rules) |
| `render-systems(data, staff-space: auto, system-gap: auto, styles:, font:, page-breaks: false, headings: true, scope:)` | all systems as blocks, with movement headings |
| `movement-heading(m, style:, font:, rules:, scope:)` | one movement's heading (an entry of `data.movements`) |
| `staff-space-of(data)` | the staff space an engraving was made for |
| `title-block(header, style:, font:, rules:, scope:, part-name: false, border: true)` | the title block; `rules` is `data.scopes.at(0)`; `part-name: true` puts the `instrument` field at the top left, framed when `border` is true |
| `part-name(header, style:, font:, rules:, scope:, size: auto, border: true)` | the part's name (the `instrument` field) as a part score's first page shows it |
| `title-page(header, style:, font:, rules:, scope:, border: true)` | a title page's content (see [title pages](../layout/pages.md#title-pages)) |
| `styled(role, body, rules, scope:)` | `body` as a text of `role` under the score's rules |
| `engraved-document(data, font:, styles:, system-gap:, scope:, id: 0)` | page setup + title + systems from engraving data, with the part layout, facing pages and title page the style asks for; give each document of one Typst file its own `id` |
| `load-includes(source, loader:, files:)` | collect all included files |
| `music-font-request(source, style:, loader:, files:)` | the music font the score names: `(font: "fonts/Leland.otf", metadata: "")`, empty for Bravura |
| `check(source, loader:, files:)` | diagnostics as an array of dictionaries |
| `style-docs()` | every style setting (key, type, default, description) |
| `commands()` | every music command |
| `instruments()` | every built-in instrument |
| `elements()` | every element set and show rules name |
| `default-styles` | the default per-role text arguments |

## Music fonts

Rastrum draws music in Bravura. To draw it in another SMuFL font, read the
font file (and its metadata) in your document and pass them; every function
that engraves takes these arguments:

```typst
#score(read("song.ras"),
  music-font: read("fonts/Leland.otf", encoding: none),
  music-font-metadata: read("fonts/leland_metadata.json"))
```

For a variable music font, set its axes in the style:
`style: ("music.variations": ("wght: 500",))`.

A score that names a font with `#set music(font: …)` gets a warning (W0016)
and Bravura when no `music-font:` is given; `music-font-request(source)`
returns the path the score names, so a document can read it:

```typst
#let src = read("song.ras")
#let req = music-font-request(src)
#score(src, music-font: if req.font != "" { read(req.font, encoding: none) })
```

Text fonts are Typst's: anything installed, or in a folder given to
`typst compile --font-path`.

## Text roles

Each text item has a role, and the [element](../reference/elements.md) that
set and show rules name styles one or more roles: `lyric` (`lyrics`), `chord`
(`chords`), `name` (`instrument-name`), `tempo`, `metronome`,
`expression` (`markup`, staff text), `system-text`, `measure-number`
(`bar-numbers`), `rehearsal` (`mark`), `ottava`, `volta`, `label` (`player-label`),
`cue-label`, `tacet`, `part-name` (a part's name on its first page and title page),
`running-header` (the line at the top of later pages), `page-number`, `instrument-change` (the warning before a doubling), `instrument-label`, `tab` (tablature fret numbers, set in `text.tab-font`),
`tuning` (tuning and capo labels), `harp-pedals` (`pedals`, harp pedal
changes), `registration`, `manual` and `stops` (organ marks), `drawbars`
(drawbar registration numbers), and the [fingering](../guide/fingering.md) roles `fingering`, `pluck`,
`string-number`, `position`, `barre`, `sul` and `hand`. Each text names its rules by `scope`,
an index into `data.scopes`; a text of role `R` is a box labelled
`<rastrum-R>`, which the element's show rules select. A text with an
`enclosure` (rehearsal marks, enclosed bar numbers) has its frame drawn inside
that box, so show rules reach the frame too. Texts are placed by their
baseline, measured after the rules, so a rule that changes a text's height
keeps it on its line.

`styles` maps a role to extra `text()` arguments, applied below every rule of
the score.

## Live preview

`typst watch` and the tinymist editor extension recompile a document as you
edit it. Typst reuses every score whose source and options did not change, and
the Rastrum plugin keeps its own caches between compilations: after an edit to
one movement of a work, only that movement is engraved again. See
[Live preview](live-preview.md#in-typst). `rastrum preview document.typ` also
previews a Typst document, with the package built in.

## Errors

If a score has errors, compilation stops with a Typst error that draws each
problem as the Rust compiler does: its code, the line of the score with the
problem marked, and help with the fix (see [Diagnostics](../reference/diagnostics.md)).
A score given as a string or read from a file has no name of its own; pass
`name:` to show one:

```typ
#score(read("song.ras"), name: "song.ras", loader: p => read(p))
```

Warnings are available from `check(…)` and in `engrave(…).diagnostics`, as
dictionaries with the code, place, label, notes, help and suggested fixes.
`explain(code: "E0006")` returns the explanation of a code.
