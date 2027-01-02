#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Typst package")

```typst
#import "@local/rastrum:0.2.0": score, rastrum-blocks
```

`@local` is the package as you #cross-link("/getting-started/installation.typ", reference: <the-typst-package>)[installed it yourself].
Versions listed on #link("https://typst.app/universe")[Typst Universe] need no
installation: import them as `@preview/rastrum:<version>`. The `rastrum` command
takes both.

= Functions
<functions>
== `score`
<score>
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
  font: auto,           // str | array: font for all text; auto = text.font, else the document's
  loader: none,         // function: path => read(path), for includes
  files: (:),           // dictionary: path → text, preloaded includes
  scope: (:),           // dictionary: Typst names the score's show rules and markup may use
  evaluate: none,       // function: evaluates the score's blocks of Typst, for their files
  transpose: none,      // "written" | "concert"
  parts: none,          // array: a smaller full score of these parts (labels, indices or names)
  part: none,           // str: the part score of the part with this label, with its cues
  template: none,       // "score" | "parts" | "lead-sheet" | "blank"; none = the score's #set layout(template: …)
  layout: none,         // dictionary: a layout of the project, toml("rastrum.toml").layouts.flutes
  movements: none,      // array: in a work with movements, only these (handles or numbers)
  music-font: none,     // bytes: a SMuFL music font file; none = Bravura
  music-font-metadata: none, // str | bytes: the font's SMuFL metadata JSON
)
```

Systems are separate blocks, so a long score breaks across pages like text.
Examples:

````typst
#score(read("minuet.ras"))
#score(read("orchestra.ras"), transpose: "concert", staff-space: 1.2mm)
#score(read("song/score.ras"), loader: p => read("song/" + p))
#score(read("orchestra.ras"), part: "horn1")   // the horn 1 part score
#score(read("blues.ras"), template: "lead-sheet")
#score(read("score.ras"), loader: p => read(p), layout: toml("rastrum.toml").layouts.vocal)
#score(```rastrum
  #key(g, major)
  #part(violin)[ g4 a b c | d1 ]
```, style: ("bar-numbers.show": "none"))
````

=== Set and show rules, and your own functions
<set-and-show-rules-and-your-own-functions>
The score's #cross-link("/layout/rules.typ")[set and show rules] are evaluated by Typst
when the text is typeset. They see Typst's standard library; to use your own
functions in them, pass them in `scope:`:

````typst
#let spaced(it) = text(tracking: 0.1em, upper(it))
#score(scope: (spaced: spaced), ```rastrum
  #show tempo: spaced
  #part(violin)[ #tempo[Allegro] g4 a b c | d1 ]
```)
````

The rules of the surrounding document do not reach into the score, so a
document's `#set text(…)` leaves the score's text alone; the score's own rules
and `font:` decide it.

=== Typst in the score
<typst-in-the-score>
A score may hold #cross-link("/guide/typst-blocks.typ")[blocks of Typst]. They see the names in
`scope:`, and what they define wins over it. In `score(…)`, they are above and
below the systems, without page breaks.

Typst looks for files from the file whose code asks for them, which is the
package here. If a block reads or imports files, hand in a function that
evaluates code in your document:

```typst
#score(read("score.ras"), evaluate: (code, ..args) => eval(code, ..args))
```

Paths in the blocks are then relative to your document. If the score's files are in
several folders, pass a dictionary of such functions instead, with the folder of
each from the main file's (`""` for its own) as the key. Write each function in a
Typst file of that folder.

== `rastrum-blocks`
<rastrum-blocks>
A show rule that engraves every #raw("```rastrum") (or #raw("```ras")) raw
block. Extra arguments are passed to `score`:

```typst
#show: rastrum-blocks
#show: rastrum-blocks.with(style: ("text.font": "EB Garamond"))
```

== `score-document`
<score-document>
A complete standalone document: page setup from the style, title block and
music. Use it as the whole content of a `.typ` file:

```typst
#import "@local/rastrum:0.2.0": score-document
#score-document(read("score.ras"), paper: "us-letter", style: ("condense.enabled": true))
```

Arguments: `source`, `paper` (sets `page.size`; without it, the score's own, or a page fitted to the music), `landscape` (bool, for a page with a paper size), `style`,
`font`, `scope`, `evaluate`, `loader`, `files`, plus `transpose`, `parts`, `part` and `movements`.

In a work with #cross-link("/guide/movements.typ")[movements], each movement starts with
its heading, on a new page where `movements.start` says so. `score` embedded in
a document never breaks pages: a movement that would start a page starts after
a gap instead. With a single movement (`movements: ("adagio",)`), `score`
leaves out its heading unless you pass `header: true`.

== `part-scores`
<part-scores>
Every part score of a project in one document, each starting on a new page with
its own page setup, title block and page numbers. The score's `#set part(…)`
settings apply, and each part shows its #cross-link("/guide/cues.typ")[cues].

```typst
#import "@local/rastrum:0.2.0": part-scores
#part-scores(read("score.ras"), loader: path => read(path), paper: "a4")
#part-scores(read("score.ras"), loader: path => read(path), parts: ("oboe", "horn1"))
```

Arguments: `source`, `parts` (labels; `auto` for every part that gets a part
score), `paper`, `style`, `font`, `scope`, `evaluate`, `loader`, `files`, plus `transpose`.

A part score of a set bound with `page.binding: "duplex"` or `"booklet"` starts
on a right-hand page, so the parts can be printed in one go and separated.
Each part score has the #cross-link("/layout/parts.typ", reference: <the-part-layout>)[part layout]:
its name at the top left of the first page, a running header and page numbers
in the outer top corners.

== `booklet`
<booklet>
Imposes a PDF as a saddle-stitched booklet: its pages, padded with blank ones
to a multiple of four, two to a sheet twice as wide, in the order that folds
into the book (see #cross-link("/layout/pages.typ", reference: <booklets>)[booklets]). `rastrum compile`
does this itself for a score with `page.binding: "booklet"`, with its
built-in Typst or an installed one; use `booklet` for a PDF written another
way, such as a Typst document of your own.

```typst
#import "@local/rastrum:0.2.0": booklet
#booklet(read("horn.pdf", encoding: none), pages: 6)
```

Arguments: `pdf` (the PDF's bytes) and `pages` (how many pages it has).

== `part-labels`
<part-labels>
The labels of the parts that get a part score, in score order: every part, or
those named by the score's `#set part(@…, @…)` rules. A part score that several
players share is a layout of the project, for `layout:`
(see #cross-link("/layout/parts.typ", reference: <part-scores-of-several-players>)[Part scores of several players]).

== `movement-titles`
<movement-titles>
The full names of a work's movements, in order (`none` for a movement without
one). Empty for a work without `#movement` blocks.

```typst
#for (i, t) in movement-titles(read("quartet.ras"), loader: p => read(p)).enumerate() [
  + #t
]
```

== `musicxml`
<musicxml-function>
The score as #cross-link("/integration/musicxml.typ")[MusicXML], as a list with one entry
for each movement: `(movement, handle, title, xml)`, the last the text of the
file. Without movements the list has one entry, whose other fields are `none`.
Takes `engrave`'s arguments. A Typst document cannot write files, but it can
attach the text to the PDF:

```typst
#for m in musicxml(read("quartet.ras")) {
  pdf.attach("quartet-" + str(m.movement) + ".musicxml", bytes(m.xml), mime-type: "application/vnd.recordare.musicxml+xml")
}
```

== `midi`
<midi-function>
The score as #cross-link("/integration/midi.typ")[MIDI] files, as it sounds: a list like that of
`musicxml`, with the content of each file as `bytes` in place of `xml`. Takes `engrave`'s
arguments.

```typst
#for m in midi(read("quartet.ras")) {
  pdf.attach("quartet.mid", m.bytes, mime-type: "audio/midi")
}
```

== `import-score`
<import-score>
A #cross-link("/integration/musicxml.typ", reference: <musicxml-import>)[MusicXML] or
#cross-link("/integration/midi.typ", reference: <midi-import>)[MIDI] file as Rastrum source, to engrave a file of another
program as it is: `(source, notes)`, where `notes` lists what of the file the source does not
have. It takes the content of the file as bytes, so read it with
`encoding: none`:

```typst
#let song = import-score(read("song.mxl", encoding: none))
#score(song.source)
```

To edit the music, turn the file into a `.ras` file with
#cross-link("/integration/cli.typ", reference: <rastrum-import>)[`rastrum import`].

== `engrave`
<engrave>
Runs the engraver and returns the raw result as a dictionary (see
#cross-link("/integration/rust.typ", reference: <the-output>)[the output format]). Use it to build your own layouts:
exercise sheets, flash cards, analysis with annotations.

```typst
#let data = engrave(read("etude.ras"), line-width: 120mm)
#for sys in data.systems [ #render-system(sys, staff-space: staff-space-of(data), style: data.style) ]
```

Arguments: `source`, `width` (staff spaces), `line-width` (length), `style`,
`transpose`, `parts`, `part`, `movements`, `loader`, `files`.

`engrave` estimates how large the score's texts are. `score` and the other
functions that typeset a score have Typst measure them first (see
#cross-link("/layout/text.typ", reference: <how-text-is-set>)[How text is set]).
To do the same in your own layout, call `engrave-measured` in a `context`,
with the `font`, `styles` and `scope` you render the systems with, if any:

```typst
#context {
  let data = engrave-measured(read("etude.ras"), line-width: 120mm)
  for sys in data.systems {
    render-system(sys, staff-space: staff-space-of(data), style: data.style, scopes: data.scopes)
  }
}
```

== Building blocks
<building-blocks>
#table(
  columns: 2,
  table.header([Function], [Purpose]),
  [`render-system(sys, staff-space:, styles:, font:, style:, scopes:, scope:, spread: 0)`],
  [one system as a box; `scopes` is `data.scopes` (the rules), and `spread` moves its staves apart, in staff spaces between two parts, or closes them up, from 0 to -1 (as close as they may be)],
  [`render-systems(data, staff-space: auto, system-gap: auto, styles:, font:, page-breaks: false, headings: true, scope:, evaluate:, title: none, split: false, id: 0)`],
  [all systems as blocks, with movement headings; `page-breaks: true` puts them on the engraving's own pages and #cross-link("/layout/spacing.typ", reference: <filling-the-page>)[fills each] (with `split: true`, as an array with the music of each page); on a page of `auto` width, headings are at least as wide as `title`, the title block above them],
  [`movement-heading(m, style:, font:, rules:, scope:, fit: none)`],
  [one movement's heading (an entry of `data.movements`), as wide as the space it is in; where that has no width, `fit` is a function that returns one],
  [`engrave-measured(source, styles:, font:, scope:, evaluate:, header: true, ..)`],
  [`engrave` with the real sizes of the texts; takes `engrave`'s arguments, in `context`; `header: false` for a layout without the header fields, whose mistakes are then no errors],
  [`staff-space-of(data)`],
  [the staff space an engraving was made for],
  [`title-block(header, style:, font:, rules:, scope:, part-name: false, border: true)`],
  [the title block; `rules` is `data.scopes.at(0)`; `part-name: true` puts the `instrument` field at the top left, framed when `border` is true],
  [`part-name(header, style:, font:, rules:, scope:, size: auto, border: true)`],
  [the part's name (the `instrument` field) as a part score's first page shows it],
  [`title-page(header, style:, font:, rules:, scope:, border: true)`],
  [a title page's content (see #cross-link("/layout/pages.typ", reference: <title-pages>)[title pages])],
  [`styled(role, body, rules, scope:)`],
  [`body` as a text of `role` under the score's rules],
  [`engraved-document(data, font:, styles:, system-gap:, scope:, evaluate:, id: 0)`],
  [page setup + title + systems from engraving data, with the part layout, facing pages and title page the style asks for; give each document of one Typst file its own `id`],
  [`typst-scope(data, scope: (:), evaluate: none)`],
  [`scope` with what the score's blocks of Typst define: pass it to `render-system`, `title-block` and the others that take a `scope`. The functions that take `evaluate` add these names themselves],
  [`load-includes(source, loader:, files:)`],
  [collect all included files],
  [`music-font-request(source, style:, loader:, files:)`],
  [the music font the score names: `(font: "fonts/Leland.otf", metadata: "")`, empty for Bravura],
  [`check(source, scope:, loader:, files:)`],
  [diagnostics as an array of dictionaries],
  [`diagnose(source, style:, part:, template:, layout:, loader:, files:, name:)`],
  [engrave and report instead of failing: `(ok: bool, text: str)`, the errors or warnings drawn as the command line draws them],
  [`style-docs()`],
  [every style setting (key, type, default, description)],
  [`commands()`],
  [every music command],
  [`instruments()`],
  [every built-in instrument, with its transposition as a table shows it (`"− M2"`)],
  [`papers()`],
  [every paper size `page.size` names, in mm],
  [`tunings()`],
  [every built-in tuning preset, with the instruments that use it],
  [`info-fields()`],
  [the header fields `#set info(…)` takes],
  [`version()`],
  [the engraver's version],
  [`syntax()`],
  [Rastrum's grammar for syntax highlighting: `#set raw(syntaxes: syntax())` highlights #raw("```ras") code blocks],
  [`elements()`],
  [every element set and show rules name],
  [`default-styles`],
  [the default per-role text arguments],
)

= Music fonts
<music-fonts>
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

= Text fonts
<text-fonts>
A score's text is in the document's font: `#set text(font: "EB Garamond")` before
the score sets its titles, lyrics, tempo marks and fret numbers too. With
`#show: rastrum-blocks`, put that rule above the show rule. A font the
score sets itself (`#set text(font: …)`, `text.lyric-font` and the like) wins over
the document's, and `font:` wins over both. No other font is assumed: characters
a font lacks come from whichever font Typst finds that has them.

The fonts are Typst's: anything installed, or in a folder given to
`typst compile --font-path`. To engrave with the fonts the `rastrum` command uses,
pass `document-fonts: false` (Noto Serif, Noto Sans and Noto Music must then be
available).

= Text roles
<text-roles>
Each text item has a role, and the #cross-link("/reference/elements.typ")[element] that
set and show rules name styles one or more roles: `lyric` (`lyrics`), `chord`
(`chords`), `numeral` (`numerals`), `figured-bass` (the words in it, since the figures are drawn), `name` (`instrument-name`), `tempo`, `metronome`,
`expression` (`markup`, staff text), `system-text`, `measure-number`
(`bar-numbers`), `rehearsal` (`mark`), `tuplet` (`tuplets`), `ottava`, `volta`, `label` (`player-label`),
`cue-label`, `tacet`, `instrument` (the header field in the title block), `part-name` (the same field as a part's name on its first page and title page; also styled by `instrument`),
`running-header` (the line at the top of later pages), `page-number`, `instrument-change` (the warning before a doubling), `instrument-label`, `tab` (tablature fret numbers, set in `text.tab-font`),
`palm-mute`, `let-ring`, `harmonic`, `bend`, `slide` and `slur-letter` (playing techniques),
`tuning` (tuning and capo labels), `harp-pedals` (`pedals`, harp pedal
changes), `levers` (lever harp settings), `registration`, `manual`, `stops` and `stop-jamb` (organ marks), `drawbars`
(drawbar registration numbers), and the #cross-link("/guide/fingering.typ")[fingering] roles `fingering`, `fingering-diagram`, `pluck`,
`string-number`, `position`, `extension`, `barre`, `sul` and `hand`. Each text names its rules by `scope`,
an index into `data.scopes` (rules with `.where(…)` are
already resolved: only the texts they select have a scope with them); a text of role `R` is a box labelled
`<rastrum-R>`, which the element's show rules select. A text with an
`enclosure` (rehearsal marks, enclosed bar numbers) has its frame drawn inside
that box, so show rules reach the frame too. Texts are placed by their
baseline, measured after the rules, so a rule that changes a text's height
keeps it on its line.

`styles` maps a role to extra `text()` arguments, applied below every rule of
the score.

= Live preview
<live-preview>
`typst watch` and the tinymist editor extension recompile a document as you
edit it. Typst reuses every score whose source and options did not change, and
the Rastrum plugin keeps its own caches between compilations: after an edit to
one movement of a work, only that movement is laid out again, and only the
systems that changed are drawn. See
#cross-link("/integration/live-preview.typ", reference: <in-typst>)[Live preview]. `rastrum preview document.typ` also
previews a Typst document, with the package built in.

= Errors
<errors>
If a score has errors, compilation stops with a Typst error that draws each
problem as the Rust compiler does: its code, the line of the score with the
problem marked, and help with the fix (see #cross-link("/reference/diagnostics.typ")[Diagnostics]).
A score given as a string or read from a file has no name of its own; pass
`name:` to show one:

```typ
#score(read("song.ras"), name: "song.ras", loader: p => read(p))
```

Mistakes in the score's own Typst code (markup, `text()` arguments, show rules)
are drawn the same way when they are syntax errors or names nothing defines:

```text
error[E0204]: unclosed delimiter
 --> song.ras:1:27
  |
1 | #part(violin)[ c4^#markup[*dolce] d e f ]
  |                           ^ in this Typst markup
  |
  = note: staff and system text in brackets is Typst markup
```

Only code that is typeset counts: a header field's mistake is no error of
`score(…)` without `header: true`. Names in `scope` are known (pass it to `check` and `diagnose` too). What Typst finds
only when it runs the code, such as a wrong type, it reports inside the package,
at an `eval` in `lib.typ`; run `rastrum check song.ras` to see the place in the
score. The plugin knows the syntax of Typst 0.15; with another version, Typst
reports all of these mistakes itself.

Warnings are available from `check(…)` and in `engrave(…).diagnostics`, as
dictionaries with the code, place, label, notes, help and suggested fixes.
`explain(code: "E0006")` returns the explanation of a code.

= Moving a document to a newer version
<moving-a-document>
A document asks for one version of the package, and keeps it until you change the import. The
#cross-link("/integration/cli.typ", reference: <rastrum-migrate>)[`rastrum` command] changes it, and
the scores with it:

```text
$ rastrum migrate notes.typ
notes.typ:
  @preview/rastrum:0.2.0 → 0.3.0
  line 12: `time` → `meter` (the command was renamed)
songs/minuet.ras:
  line 1: `time` → `meter` (the command was renamed)
```

It finds:

- #raw("```rastrum") and #raw("```ras") blocks;
- a string or raw block given to `score`, `engrave` and the other functions here, also through a
  variable (`#let tune = "…"`) or under another name (`import …: score as music`);
- `.ras` files given to them with `read("…")`, and what those include;
- all of this in the documents it includes or imports by their path.

Only what this version reports as an error and has one fix for is changed, and the octave marks of a
first note after a `#clef`, which is read from that clef since 0.3. Other errors are shown
with their place in the document. Text that the document puts together as it runs
(`"#part(violin)[" + notes + "]"`) is not found. A `.ras` file in a
#cross-link("/guide/multi-file.typ", reference: <moving-to-a-newer-version>)[project that is pinned] to another
version stays as it is, since that project moves as a whole.
