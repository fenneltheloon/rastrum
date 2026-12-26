#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Set and show rules")

Rastrum styles a score the way Typst styles a document. A #strong[set rule]
changes the settings of an element, and a #strong[show rule] changes how an
element is shown:

#example(page: true, ```rastrum
#set info(title: [Sonatina _in G_], composer: "A. Composer", copyright: "© 2026")
#set page(paper: "a5", margin: (x: 12mm, y: 15mm))
#show tempo: set text(weight: "regular", style: "italic")
#set mark(enclosure: circle)
#show mark: set text(fill: maroon)
#show "pizz.": smallcaps
#part(violin)[
  #tempo(4=96)[Allegretto] g4_"pizz." a b c | #mark d1 |
  e4^"arco" d c b | #mark a1 |.
]
```)

= Set rules
<set-rules>
`#set element(setting: value, …)` takes the settings by name. What an
element takes depends on what it is:

- #strong[`text`] takes Typst's
  #link("https://typst.app/docs/reference/text/text/")[`text()`] arguments (`size`,
  `weight`, `style`, `font`, `fill`, `tracking`, …), as Typst values:
  `fill: red`, `size: 1.2em`, `font: "Noto Sans"`. `#set text(…)`
  applies to every text in the score.
- #strong[Text elements] are typeset by Typst: titles, tempo marks, staff text,
  lyrics, bar numbers and the rest of the #link(<elements>)[element list]. As in
  Typst, a text element does not take `text()` arguments itself: style its
  text with a show-set rule, `#show tempo: set text(weight: "regular")` (see
  #link(<show-rules>)[show rules]). Some text elements take engraving settings of
  their own: `#set mark(enclosure: circle)`, `#set bar-numbers(show: all)`,
  `#set lyrics(distance: 3)`. `#set title(weight: "regular")` is an error that
  shows the show-set rule to write.
- #strong[Engraved elements] are drawn by the engraver: beams, slurs, notes,
  dynamics, barlines and every other #cross-link("/reference/style.typ")[style group].
  They take that group's settings: `#set beams(thickness: 0.6)` sets the style
  setting `beams.thickness`. This is the short form of
  `#set engraving(beams: (thickness: 0.6))` (see #cross-link("/layout/style.typ", reference: <the-short-form>)[the style system]).
- #strong[`page`] takes Typst's page arguments, `paper`, `width`, `height`,
  `flipped`, `margin` (one length, or a dictionary of `top`, `bottom`, `left`,
  `right`, `x`, `y` and `rest`) and `numbering` (`none` hides the page
  numbers), and Rastrum's own `page` settings, such as `staff-space`,
  `system-gap` and `title-block`. See #cross-link("/layout/pages.typ")[pages].
- #strong[`layout`], #strong[`notation`] and #strong[`engraving`] take every style setting,
  sorted into the three kinds, each group's settings in a dictionary:
  `#set engraving(beams: (thickness: 0.6))`. `layout` also takes the output's
  `template` and `bars-per-system`. See #cross-link("/layout/style.typ", reference: <three-kinds-of-setting>)[the style system]
  and #cross-link("/layout/templates.typ")[templates and layout].
- #strong[`info`] takes the #cross-link("/guide/header.typ")[header fields]: `title`,
  `subtitle`, `composer`, `copyright`, …. A value in brackets is Typst markup,
  `title: [*Bold* and _emphasis_]`; a value in quotes is plain text, shown
  as it is written.
- #strong[`instrument`], in a player's music, changes the instrument: see
  #cross-link("/guide/doublings.typ")[doubling].

A setting written as an argument of one command still wins over set rules,
as in Typst: `#markup(fill: red)[…]` is red whatever
`#show markup: set text(…)` says.

= Show rules
<show-rules>
`#show selector: transform` changes how text is shown. The selector is:

- a text element: `#show tempo: upper`, `#show title: set text(fill: navy)`.
  A show-set rule, `#show element: set text(…)`, is how a text element's
  text is styled, as `#show heading: set text(…)` is in Typst;
- a piece of text or a regex, in any text: `#show "pizz.": smallcaps`,
  `#show regex("\d+"): set text(red)`;
- a Typst element inside text, such as `strong` or `emph`;
- nothing, for every text: `#show: set text(tracking: 0.02em)`.

A part, `@label`, takes only `none`: `#show @oboe: none` reads the part, so
#cross-link("/guide/cues.typ")[cues] can show it, but gives it no staff. Write it at the top
of a file, in a movement or in an output block; see #cross-link("/layout/parts.typ", reference: <parts-that-are-only-there-to-be-cued>)[parts that are only there
to be cued].

`none` hides an element: `#show instrument-change: none` leaves out the
warning before a doubling, and `#show names: none` (or
`#show instrument-name: none`) leaves out the instrument names before the
systems, with no room kept for them. Instrument names are hidden from a whole
output, so write that rule at the top of a file, in a movement or in an output
block: `#score[ #show names: none ]` hides them from the full score only. It is
the same as `#set names(show: none)`, and a later `#set names(show: full)`
brings them back.

The transform is any Typst code that a Typst show rule takes: a function
(`upper`, `it => [(#it)]`, `box.with(stroke: 1pt)`), a set rule
(`set text(blue)`) or content. A show-set rule ends at its closing
parenthesis, so music may follow it on the same line; any other transform runs
to the end of its line, so write the music on the next line. Typst evaluates it on every text it selects, so it may
use anything in Typst's standard library; in the #cross-link("/integration/typst.typ")[Typst
package] the `scope:` argument adds your own
functions.

Show rules change text only. A rehearsal mark's enclosure, and a bar number's, is part of its text: `#show mark: set text(fill: red)` colours the letter and its circle, and `#show mark: rotate.with(-10deg)` turns both. To draw your own frame instead, set `enclosure: none` and wrap the mark in a show rule, `#show mark: box.with(stroke: 0.6pt, inset: 2pt, radius: 2pt)`. 

Typst measures the texts that rules change before the engraver places them, so
a mark in capitals, at a larger size or in a frame keeps clear of the music and
of its neighbours, and the staves move apart where they must:

```rastrum
#show tempo: upper
#show markup: set text(size: 1.5em)
#show mark: box.with(inset: 3pt, stroke: 0.6pt)
#set mark(enclosure: none)
#tempo(4=72)[Andante]
#part(violin)[ #mark c'4^"dolce" d e f | #mark g1_"sotto" ]
#part(cello)[ c4^"dolce" d e f | g1 ]
```

Some texts keep the room of their usual size, and a rule that enlarges them can
make them crowd their neighbours: lyrics, chord symbols, instrument names,
fingerings and the numbers and labels of bars, tuplets, endings and octave
lines. Prefer the size settings of the
#cross-link("/layout/text.typ")[text style] for those. The words of a
`#cresc` or `#dim` stay on the line of the dynamics, whatever their size.

= Where rules apply
<where-rules-apply>
As in Typst, a rule applies to what follows it within its block:

- at the top of a file, to the whole score;
- in a #cross-link("/guide/movements.typ")[movement], to that movement;
- in `#score[ … ]` or `#parts[ … ]`, to #cross-link("/layout/parts.typ")[that output];
- in music, from where it is written to the end of the block it is in: the
  part, the staff, one voice of `#voices`, `#global[ … ]`.

```rastrum
#part(violin)[
  g4^"dolce" a b c |
  #show markup: set text(style: "italic", fill: blue)
  d4^"espr." c b a | #voices[ #show markup: upper
    g2^"div." a ][ d2 e ] | g1^"unis." |.
]
```

Rules at the top of a file, a movement or an output block apply to the whole
of it, wherever they are written. Rules in music cover staff and system text,
tempo and rehearsal marks from where they are written. The part's other texts,
its name, lyrics, chord symbols, ottava and cue labels, follow the rules
written before its first note.

Style settings (layout, notation and engraving), `page` and `info` apply to the whole score or movement,
so they are set outside music; in music they are an error that shows where
to write them. The settings of how notes look are the exception:
`#set noteheads(shape: …, shape-notes: …, names: …, color: …)` and
`#set notes(color: …)` may also be written in music, and last from there to
the end of the block, like a show rule (see #cross-link("/guide/noteheads.typ")[noteheads, shape notes and
colour]).

= Default rules
<default-rules>
Rastrum's own defaults are show-set rules too, applied before the score's.
Override any of them with a rule of your own, such as
`#show title: set text(weight: "regular")`:

#table(
  columns: 2,
  table.header([Rule], []),
  [`#show tempo: set text(weight: "bold")`],
  [tempo text is bold],
  [`#show mark: set text(weight: "bold")`],
  [rehearsal marks are bold],
  [`#show volta: set text(weight: "bold")`],
  [volta labels are bold],
  [`#show tuplets: set text(style: "italic")`],
  [#cross-link("/guide/tuplets.typ")[tuplet] numbers are italic],
  [`#show ottava: set text(style: "italic")`],
  [#emph[8va], where octave line labels are #cross-link("/guide/clefs.typ", reference: <ottava-lines>)[set as text]],
  [`#show line: set text(style: "italic")`],
  [#emph[rit.] on a #cross-link("/guide/lines.typ")[line]],
  [`#show tacet: set text(style: "italic")`],
  [#emph[tacet]],
  [`#show movement-heading: set text(weight: "bold")`],
  [movement headings are bold],
  [`#show title: set text(weight: "bold")`],
  [the title is bold],
  [`#show lyricist: set text(style: "italic")`, `#show poet: set text(style: "italic")`],
  [the lyricist and poet are italic],
  [`#show dedication: set text(style: "italic")`],
  [the dedication is italic],
)

Bar numbers are italic by their style setting, `#set bar-numbers(style: normal)`.
Everything else, staff text included, is upright and regular unless a rule
says otherwise.

= Elements
<elements>
An element has the name of the command that writes it: rehearsal marks are
written `#mark`, so their rules are `#set mark(…)` and `#show mark: …`. A
command's other name works in a rule too (`rehearsal`, `ending`,
`tablature`, and `names` for `instrument-name`). Chord symbols are `chords`, after `#chords[ … ]`.

#elements-reference()
