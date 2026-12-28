#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Score header")

The header fields are set with `#set info(…)`, as a Typst document's are with
`#set document(…)`. They go at the top level of the main file:

#example(page: true, ```rastrum
#set info(
  title: [Sonatina],
  subtitle: [for flute _and_ piano],
  composer: "A. Composer",
  arranger: "arr. B. Arranger",
  lyricist: "C. Poet",
  opus: "Op. 12",
  dedication: "for D.",
  copyright: "© 2026",
)
#part(flute)[ c4 d e f | g1 ]
```)

A value in brackets is Typst markup: `title: [*Bold* and _emphasis_]`. A value
in quotes is plain text, shown as it is written, so `composer: "J_S_Bach"`
keeps its underscores. `none` removes a field set earlier.

#table(
  columns: 2,
  table.header([Field], [Placement]),
  [`title`, `subtitle`, `dedication`],
  [centred above the music],
  [`composer`, `arranger`, `opus`],
  [right],
  [`lyricist`, `poet`],
  [left, in italics],
  [`instrument`],
  [left, in italics; in a part score, at the top left in a frame, and in the running header of later pages. A part score fills it in with the part's name (see #cross-link("/layout/parts.typ", reference: <the-part-layout>)[the part layout])],
  [`copyright`],
  [foot of the first page],
  [`piece`, `date`, `source`, `tagline`],
  [stored in the output's `header` for your own layouts],
)

In markup, write `\[` and `\]` for brackets: `title: [Suite \[No. 2\]]`.
The older spellings, `#title[Sonatina]` and `title "Sonatina"`, are errors
that show the set rule to write instead.

Every field shown in the title block is an #cross-link("/layout/rules.typ")[element] that set and show
rules style by its name:

#example(page: true, ```rastrum
#set info(title: [Sonatina], composer: "A. Composer", instrument: [Flute in C])
#show title: set text(style: "italic", weight: "regular")
#show composer: smallcaps
#show instrument: set text(style: "normal", weight: "bold")
#part(flute)[ c4 d e f | g1 ]
```)

Rules for `instrument` also apply where the field names a part score, in the
frame at the top left and on the title page. `part-name` selects only those:
`#show part-name: set text(weight: "bold")`.
A player who changes instrument in the music does so with a command,
#cross-link("/guide/doublings.typ")[`#instrument-change(…)`].

In a work with #cross-link("/guide/movements.typ")[movements], the header fields at the top of the
work make the title block, and `#set info(…)` inside a movement gives that
movement's heading: a song's poet, a piece's composer, a movement's subtitle.
In `#set score(…)` and `#set part(…)`, it gives the fields of that output (a part
score's `subtitle: [Horn in F]`).

The dedication, title and subtitle are set close together, as one group.
The title block can be turned off with `#set page(title-block: false)`. Its sizes are
`text.title-size`, `text.subtitle-size` and `text.header-size` (in points).
Embedded scores (the Typst `score` function) leave the header out unless you
pass `header: true`.
