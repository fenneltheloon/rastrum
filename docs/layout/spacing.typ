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

Full bars, with sixteenth notes or many accidentals, share a system where they
can, rather than each being stretched over one of its own, which Gould notes is
harder to read (_Behind Bars_, p. 489). Bars are weighed by the room their
rhythm takes: the extra widening for accidentals and texts gives way first.
Where that is not enough, and the systems would otherwise be sparse, the notes
themselves move up to 10% closer. `spacing.min-stretch` sets how close (0.9 by
default); `#set spacing(min-stretch: 1)` never goes below the normal spacing.

```rastrum
#set page(paper: "a5", flipped: true)
#set info(title: [Study])
#meter(4/4)
#part(cello)[
  c16 ds e f g as b c d c b a g fs e d | c d e f g a b c b a g f e d c b |
  c e d f e g f a g b a c b a g f | e g f e d f e d c4 r |.
]
```

`break` forces a break, and `#set layout(bars-per-system: 4)` puts the same
number of bars in every system, or with a list, `(4, 4, 3)`, in each in turn (see
#cross-link("/layout/templates.typ", reference: <bars-per-system>)[templates and layout]).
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
#meter(4/4)
#part(violin)[
  c4 d e f |
  #meter(8/4) c32 d e f g a b c b a g f e d c b c d e f g a b c b a g f e d c b
  c d e f g a b c b a g f e d c b c d e f g a b c b a g f e d c b |
  #meter(4/4) e1 |.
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
  [least space between systems],
  [`page.justify`],
  [whether systems and staves move apart to #cross-link("/layout/spacing.typ", reference: <filling-the-page>)[fill the page]],
)

Staves move apart when their contents (high and low notes, dynamics, lyrics)
would otherwise collide.

= Filling the page
<filling-the-page>
On paper, the systems of a page move apart until the last one reaches the bottom
margin, so that pages end level, as Gould (_Behind Bars_, pp. 487–488) and Ross
(_The Art of Music Engraving and Processing_, p. A-5) show. The spaces are not
simply equal: they are set so that the white between the systems looks even.
What counts is the white on average over the width of the page, so one very high
or low note does not push two systems farther apart than the others. Systems
never come closer than `page.system-gap`, and a new movement keeps the larger
space above its heading.

```rastrum
#set info(title: [Perpetuum])
#set page(paper: "a6")
#meter(4/4)
#part(violin)[
  c8 d e f g a b c | c b a g f e d c | c d e f g a b c | c b a g f e d c |
  c d e f g a b c | c b a g f e d c | c d e f g a b c | c b a g f e d c |
  c d e f g a b c | c b a g f e d c | c d e f g a b c | c1 |.
]
```

In scores, the staves inside each system move apart as well, so that a page with
one or two large systems is filled too. The space between systems grows two and
a half times as fast, so that each system still reads as one. Among the
staves, instrument families move apart most, and the staves of one instrument,
such as a piano, half as much as those of different ones. An ossia stays close
to its staff.

```rastrum
#set info(title: [Quartet])
#set page(paper: "a5")
#meter(4/4)
#part(flute)[ c'4 d e f | g f e d | c d e f | g f e d | c d e f | g1 |. ]
#part(clarinet)[ c4 d e f | g f e d | c d e f | g f e d | c d e f | g1 |. ]
#part(violin)[ e4 f g a | b a g f | e f g a | b a g f | e f g a | b1 |. ]
#part(cello)[ c1 | g | c | g | c | g |. ]
```

A page with room for only one large system would have to be spread very far. So
where a page that another follows would be less than `page.justify-fill` full,
the systems are shared out anew, to make all pages about as full. Some pages
then get fewer systems, and on others the staves close up a little to take in one
more. Staves come no closer than `staves.least-gap`, by default the height of a
staff, which Gould (p. 488) gives as the least, and their notation keeps its
`staves.clearance`.

Every page that another follows is filled. The page the music ends on is filled
only if it is at least `page.justify-fill` full: on a shorter one, the systems
keep the spacing of the page before, and the rest of the page stays empty. There
are limits, since staves far apart are harder to read together: the white between
two systems grows to `page.max-system-gap` at most, and the space between the
staves of two parts by `page.max-staff-spread`. Where that is not enough to
reach the bottom of the page, the staves stay as they are.

Where only a system or two would be left for the last page, the pages before it
close up a little to take them in, if that is enough: `page.system-gap` may
shrink by up to 30% for it.

#table(
  columns: 2,
  table.header([Setting], [Effect]),
  [`page.justify`],
  [`auto` (as above), `all` (spread every page with two systems or more, however far) or `none` (always `page.system-gap`)],
  [`page.justify-fill`],
  [how full the last page must be to be spread out, and any other page not to have the systems shared out anew: 0.6, Dorico's threshold for any page],
  [`page.max-system-gap`],
  [the most white between two systems, in staff spaces (16)],
  [`page.max-staff-spread`],
  [how much farther apart the staves of two parts may move, in staff spaces (12); `0` moves only whole systems],
  [`staves.least-gap`],
  [how close staves may come to fit one more system on a page, in staff spaces (4)],
)

```rastrum
#set page(justify: none)
#set page(justify-fill: 0.8, max-system-gap: 12)
#set page(max-staff-spread: 0)
```

How many systems a page has can also be fixed
(#cross-link("/layout/templates.typ", reference: <systems-per-page>)[`layout.systems-per-page`]), and in part scores, a page that
the player has to turn ends where there is time for it
(#cross-link("/layout/templates.typ", reference: <page-turns>)[`layout.page-turns`]).

A page of `auto` height, which is as tall as its music, always has
`page.system-gap` between its systems.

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
#meter(4/4)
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
