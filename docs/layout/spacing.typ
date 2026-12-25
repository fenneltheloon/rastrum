#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Spacing and line breaks")

= Horizontal spacing
<horizontal-spacing>
Notes are spaced by duration. A note gets `spacing.ratio` times the space of one
half its length, starting from `spacing.quarter` for a quarter note. The
`spacing.factor` scales everything, and spacing is kept in step across all staves.

Rhythm comes first: notes of the same value get the same space throughout a
system, whatever the other staves are doing. Each stretch of time between two
notes gets its share of the space of the shortest note sounding over it, so an
eighth note gets the room of an eighth even when another staff splits it into
triplets or holds a long chord over it. Within a measure, notes of the same
value also get the same room: if another staff subdivides one quarter note, the
other quarters of that measure widen to match, so the beats stay even
(`spacing.even-rhythms`, on by default).

Accidentals, dots, grace notes, chord symbols and lyrics still get the room they
need, but rather than pushing apart only the two notes they sit between, the
spacing of the whole system is widened evenly until they fit, up to
`spacing.max-stretch` (2 by default). Anything that still does not fit gets its
room from the gaps it spans, in proportion to their size. Set
`#set spacing(max-stretch: 1)` to give extra room only where it is needed.

After a barline the first note gets `barlines.padding` plus a share of its own
space (`spacing.after-barline`, 0.15 by default), so the room after the barline
grows with the spacing of the measure and the first note does not look crowded
against it.

Before a barline, the last note keeps the same room whatever the barline: a
double, final or end-repeat barline is wider than a single line, so its bar
grows by the extra width (and the repeat dots) instead of pushing the barline
into the last note's space.

```rastrum
#part(cello)[ c8 e g c b g e d || c e g c b g e d :| c e g c b g e d |. ]
```

```rastrum
#part(voice)[
  c8 d e f g4 a8 b
  #lyrics[ Ev- ery- where the morn- ing light ]
]
#part(bass-guitar)[ c8 c c c c c c c ]
```

```rastrum
#set spacing(factor: 1.4)
#part(flute)[ c4 d8 e f16 g a b c2 ]
```

```rastrum
#set spacing(factor: 0.8, ratio: 1.25)
#part(flute)[ c4 d8 e f16 g a b c2 ]
```

= Line breaking
<line-breaking>
Systems are filled to balance them across the whole piece, in the manner of the
Knuth–Plass line breaker used for text, rather than packing each system as full
as possible, so that every measure looks about as full as the others. The last
system is not left nearly empty. Between layouts that are about as evenly full,
one with an even number of bars per system wins, since phrases usually come in
2, 4 or 8 bars; `spacing.odd-bars-penalty` sets how much that counts (`0`
ignores bar counts). Evenly full systems always come first.
`break` forces a break, and `#set layout(bars-per-system: 4)` puts the same
number of bars in every system (see #cross-link("/layout/templates.typ", reference: <bars-per-system>)[templates and layout]).
Written inside a bar, `break` divides the bar between two systems (see
#cross-link("/guide/bars.typ", reference: <breaks-in-the-middle-of-a-bar>)[Breaks in the middle of a bar]).

A bar too wide for a system of its own is divided between systems rather than
squeezed (`layout.split-long-bars`, on by default), as Gould advises: into as
few pieces as fit, as even as its beats allow, each ending on a beat. The first
piece ends without a barline and the next system shows the bar number in
parentheses. A bar is not divided inside a tuplet or a bar repeat; with
`#set layout(split-long-bars: false)` a long bar goes on a system of its own,
overfull.

```rastrum
#time(4/4)
#part(violin)[
  c4 d e f |
  #time(8/4) c32 d e f g a b c b a g f e d c b c d e f g a b c b a g f e d c b
  c d e f g a b c b a g f e d c b c d e f g a b c b a g f e d c b |
  #time(4/4) e1 |.
]
```

= Justification
<justification>
#table(
  columns: 2,
  table.header([`spacing.justify`], [Effect]),
  [`auto`],
  [stretch every system to the full width; the last one only if it is at least `spacing.last-system-fill` full],
  [`all`],
  [stretch every system],
  [`ragged`],
  [never stretch],
  [`ragged-last`],
  [stretch all but the last system],
)

= Vertical spacing
<vertical-spacing>
#table(
  columns: 2,
  table.header([Setting], [Effect]),
  [`staves.gap`],
  [minimum distance between staves of different parts],
  [`staves.gap-within-part`],
  [between the staves of one instrument (piano)],
  [`staves.clearance`],
  [minimum clearance between notation of neighbouring staves],
  [`page.system-gap`],
  [extra space between systems],
)

Staves move apart when their contents (high and low notes, dynamics, lyrics)
would otherwise collide.

= System dividers
<system-dividers>
Large scores get system dividers: a pair of thick diagonal strokes between two
systems on a page, which shows at a glance where one system ends and the next
begins. They sit midway between the systems and reach halfway into the margin,
as Gould describes (_Behind Bars_, "System dividers"). Nothing is needed to turn
them on: a full score of ten parts or more has them wherever a page holds more
than one system. Smaller scores, part scores, lead sheets and scores for voices
alone do not, and there is none above a movement's first system.

#example(page: false, ```rastrum
#set info(title: [Dividers])
#set page(auto-width: 90mm)
#set system-dividers(show: all)
#time(4/4)
#part(violin)[ e'4 d c b | a2 g | f4 e d c | b1 | e4 f g a | b2 c | d4 c b a | g1 |. ]
#part(cello)[ c1 | f | d | g, | c | e | f2 d | g,1 |. ]
```)

#table(
  columns: 2,
  table.header([Setting], [Effect]),
  [`show`],
  [`auto` (large scores), `all` (between any two systems on a page) or `none`],
  [`min-parts`],
  [how many parts a score needs with `show: auto` (10)],
  [`side`],
  [`left`, `right` or `both`, which helps when systems are very close together],
  [`length`],
  [`normal`, `long` or `extra-long` strokes],
)

```rastrum
#set system-dividers(side: both, length: long)
#set system-dividers(show: none)
```

The strokes come from the music font. Where `page.system-gap` leaves too little
space for them, the systems move apart to make room.
