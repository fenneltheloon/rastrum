#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Articulations and ornaments")

The four common articulations have one-character shorthands written directly
after the note (after any duration):

#table(
  columns: 3,
  table.header([Shorthand], [Command], [Mark]),
  [`*`],
  [`staccato`],
  [staccato],
  [`_`],
  [`tenuto`],
  [tenuto],
  [`>`],
  [`accent`],
  [accent],
  [`^`],
  [`marcato`],
  [marcato],
)

```rastrum
#part(violin)[ c4* d_ e> f^ | g8*> a* b_ c* d2^ ]
```

Other marks are commands:

```rastrum
#part(violin)[ c4 staccatissimo d fermata e trill f turn | g mordent a prall b-u c-d | d harmonic e open f stopped g snap | a2 breath b caesura ]
```

A trill goes to the next note of the scale. To trill to another note, give the
upper note's accidental, which is printed above the sign:

```rastrum
#key(f, major)
#part(violin)[ c4 #trill(upper: sharp) d g4 #trill(upper: flat) a ]
```

See #cross-link("/layout/accidentals.typ", reference: <trills>)[Trills] for the style setting that also
shows key-signature intervals.

Articulations go on the notehead side, away from the stem. Fermatas, ornaments
and bowings go above the staff: bowings nearest the staff, then ornaments, with
a fermata outermost. Placement distances and glyph size are set by
the `articulations` style group:

```rastrum
#set articulations(scale: 1.5)
#part(violin)[ c4* d> e^ f fermata ]
```

To change one mark, write it with options: its size, side, position or colour,
the shape of a fermata, breath mark or caesura, and the accidentals of a turn or
mordent. A mark with music in brackets goes on each of its notes:

```rastrum
#part(violin)[
  c'4 #prall(scale: 1.4) d #accent(placement: below, color: red) e #turn(slashed, upper: flat) f #mordent(lower: sharp) |
  #staccato[ g8 f e d ] c4 #breath(tick) c #fermata(long) |.
]
```

#cross-link("/guide/adjusting.typ")[Adjusting one object] lists the options.

See the #cross-link("/reference/marks/articulations.typ")[reference] for the full list.

Fingerings attach the same way as these marks; see #cross-link("/guide/fingering.typ")[Fingering].

= Bowings
<bowings>
Bowings are so common in string parts that they have a two-character
shorthand, attached to the note with `-` like a dynamic: `-d` for a down-bow
(⊓) and `-u` for an up-bow (V).

#table(
  columns: 3,
  table.header([Shorthand], [Command], [Mark]),
  [`-d`],
  [`downbow`],
  [down-bow],
  [`-u`],
  [`bellows-open`, `bellows-close`],
  [open and close an accordion's bellows],
  [`upbow`],
  [up-bow],
  [],
  [`retake`],
  [bow retake, a comma after the note],
)

```rastrum
#meter(3/4)
#part(violin)[ g8-d( a b c) d4-u | e8*-d d*-u c*-d b*-u a4-d | g2-u #retake g4-d | d'2.-u fermata |. ]
```

A bowing goes after the note's duration and any articulation shorthands, and
before or after a dynamic: `c4*-d`, `c4>-u-f`, `c4-f-d`. On a chord it follows
the closing `>`: `<g d' b'>4-d`. The letter must end the mark, so `-d` never
reads as a dynamic (and `-down` is an error).

Bowings sit above the staff, beyond any staccato, tenuto or accent, and below
any trill or fermata on the same note. In the lower voice of a staff with two
voices they go below the staff instead. A cue leaves bowings out: they only
matter to the cued player.

```rastrum
#part(viola)[ <c g d'>4-d <c g d'>-d c8*-u d*-u e*-u f*-u | g4>-d-f a>-u b>-d c>-u | c1-d trill |. ]
```

`retake` asks the player to lift the bow and start again from the same end,
usually before another down-bow. It prints a comma above the staff after its
note:

```rastrum
#part(cello)[ c2-d d-u | c2-d #retake c-d |. ]
```

Where on the string and how the bow plays (#emph[sul pont.], #emph[sul tasto],
#emph[col legno], #emph[ord.]) are written as #cross-link("/guide/text.typ")[staff text], `c4^"sul pont."`, or
as a #cross-link("/guide/lines.typ")[line] over a passage, `#line(text: "sul tasto")[ … ]`. Which
string to play on is `#sul(g)[ … ]`, see #cross-link("/guide/fingering.typ")[Fingering].

= Slides, vibrato and harmonics
<slides-and-vibrato>
`#slide` after a note (or `#gliss`) draws a line to the next notehead. The line can be
wavy and carry a text, and the settings `techniques.slide-style` and
`techniques.slide-text` make either the default. A slur over the two notes says
that the second is not bowed or plucked again. `in:` and `out:` slide into or away
from a note with no second pitch.

```rastrum
#meter(4/4)
#part(violin)[ d4 #slide b' g, #gliss(wavy, text: "gliss.") g' | (a2 #slide d,) e4 #slide(in: below) e #slide(out: down) r2 |. ]
```

`#vibrato` draws a wavy line over a note for as long as it lasts, or over the
music in its brackets. `#vibrato(wide)` is higher.

`#harmonic` puts a circle over a note. `#harmonic(artificial)` keeps the
note as the stopped one and adds an open diamond where the string is touched, a
fourth higher unless `touch:` gives another number of semitones. `#let-ring`
(or `#lv`) after a note or chord draws open ties: let it ring.

```rastrum
#meter(4/4)
#part(violin)[ a'4 #harmonic a, #harmonic(artificial) a #harmonic(artificial, touch: 7) r | c2 #vibrato #vibrato(wide)[ e4 g ] | <g, d' b'>1 #let-ring |. ]
```

String bends, palm muting and pinch harmonics are for fretted instruments, see
#cross-link("/guide/tablature.typ", reference: <playing-techniques>)[Tablature].
