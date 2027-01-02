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

= Slides and vibrato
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

`before:` and `after:` put text at the ends of a slide, and `along:` over its line, at
the line's angle, as on #cross-link("/guide/dynamics.typ", reference: <text-on-a-hairpin>)[a hairpin]. A
slide into a note takes `before:`, and one away from it `after:`:

```rastrum
#meter(4/4)
#part(violin)[ c2 #slide(along: "lento") a' | c,2 #slide(before: "sul G", along: (30%: "poco", 70%: "vib.")) c' | a2 #slide(out: down, after: "quasi niente") r |. ]
```

`#vibrato` draws a wavy line over a note for as long as it lasts, or over the
music in its brackets. `#vibrato(wide)` is higher.

`#let-ring` (or `#lv`) after a note or chord draws open ties: let it ring.

```rastrum
#meter(4/4)
#part(violin)[ c2 #vibrato #vibrato(wide)[ e4 g ] | <g, d' b'>1 #let-ring |. ]
```

String bends and palm muting are for fretted instruments, see
#cross-link("/guide/tablature.typ", reference: <playing-techniques>)[Tablature].

= Harmonics
<harmonics>
Put `#harmonic[ … ]` round the notes that should sound as harmonics, or write
`harmonic` after one note. The notes are the ones that sound, and Rastrum works
out how the instrument plays each of them:

- On an open string, where the string is touched but not stopped (a natural
  harmonic): a circle over the note.
- Otherwise by stopping a lower note and touching the string above it (an
  artificial harmonic): the stopped note, with an open diamond where the string is
  touched. A fourth above is the usual place, and sounds two octaves higher.

```rastrum
#meter(4/4)
#part(violin)[ #harmonic[d'4 b' c' f] | a4 harmonic d harmonic r2 |. ]
#part(cello)[ #harmonic[a''4 e bf' d,] | R |. ]
```

Rastrum knows the strings of the violin, viola, cello, double bass, harps and
fretted instruments, and warns when a harmonic cannot be played: no string has
it, the string has no node where it is touched, or the hand cannot #cross-link("/guide/articulations.typ", reference: <hand-reach>)[reach]
from the stopped note to the touched one. `#set techniques(check-harmonics: off)` turns the
warnings off. On other instruments every note gets a circle. Hover over a note in
an editor to see where it is stopped and touched.

== Choosing the fingering
<harmonic-fingerings>
An option asks for one way to play the note:

#table(
  columns: 3,
  table.header([Option], [The written note], [Result]),
  [`natural`], [sounds], [on an open string only],
  [`artificial`], [is stopped], [touched a fourth higher, or an octave on frets],
  [`touch: 7`, `touch: fifth`], [is stopped, or is an open string], [touched that many semitones higher],
  [`partial: 3`], [as for the kind], [that partial: 2 is the octave, 3 the twelfth, 4 the second octave],
  [`note: sounding`, `touched`, `stopped`], [is what you say], [the same fingering, written from another note],
)

```rastrum
#meter(4/4)
#part(violin)[ #harmonic(artificial)[a4 b] #harmonic(artificial, touch: major-third)[a] #harmonic(touch: fifth)[bf,] | #harmonic(natural, note: touched)[b2] #harmonic(artificial, note: sounding)[e''] |. ]
```

`touch:` is a number of semitones, or `minor-third`, `major-third`, `fourth`,
`fifth` or `octave`. These places sound a harmonic, counted from the open string or
the stopped note:

#table(
  columns: 4,
  table.header([Touched at], [Partial], [Sounds above], [Also at]),
  [12], [2], [an octave], [],
  [7], [3], [an octave and a fifth], [19],
  [5], [4], [two octaves], [24],
  [4], [5], [two octaves and a major third], [9, 16],
  [3], [6], [two octaves and a fifth], [],
  [10], [7], [two octaves and a minor seventh, flat], [6],
  [8], [8], [three octaves], [],
)

== How far the hand reaches
<hand-reach>
An artificial harmonic needs one finger (the thumb on cello and double bass) to
stop the string and another to touch it, and hands differ. Rastrum goes by what
players and books call feasible:

#table(
  columns: 4,
  table.header([Instrument], [Most hands, with ease], [Feasible], [What that allows]),
  [violin], [90mm], [125mm], [fourths and fifths anywhere; octaves from a fourth above the open string],
  [viola], [90mm], [125mm], [fourths and fifths anywhere; octaves from a minor sixth],
  [cello], [165mm], [220mm], [fourths and fifths anywhere; octaves from a minor sixth],
  [double bass], [135mm], [180mm], [major thirds from a major third above the open string, fourths from a fifth],
)

Rastrum picks an easy stretch where there is one, and a wide one only when nothing
else makes the note; hovering over the note says so. Past what is feasible it
warns. Set the limit for the player you write for:

```rastrum
#set techniques(hand-reach: 110mm)
#part(violin)[ #harmonic(artificial, touch: fifth)[a1] |. ]
```

`hand-reach: comfortable` allows only what most hands do with ease.

The lengths are estimates, worked out from statements such as these for strings of
the usual length. Gould says only that the interval can be as wide as "the hand
stretch possible on each instrument". On violin, Leach finds no restriction on
fourths and fifths, but sixths not always secure and low octaves beyond some
hands. Cellists reach fifths with the thumb even in low positions. On double bass
the Vienna Symphonic Library has fourths only from the first thumb position, and
Hultgren notes that bassists often take a major third instead.

== Double-node harmonics
<double-node-harmonics>
A string touched at two nodes at once can only sound a partial that has a node at
both, which brings out high partials low on the string. Give both places: on the
open G string, `5+7` touches the nodes of the 4th and 3rd partials, and the 12th
sounds.

```rastrum
#part(violin)[ #harmonic(touch: 5+7)[g,2] #harmonic(touch: 4+7)[d'] |. ]
```

== Notation
<harmonic-notation>
Where the fingering is not a common one, the pitch that sounds follows it as a
small note in parentheses. `sounding: true` or `false` decides it for one
harmonic, and `techniques.sounding-pitches` for all: `auto`, `always` or `never`.

`#set techniques(natural-harmonics: touched)` writes natural harmonics on the lower
half of the string where they are touched, as a diamond with the number of the
string. That is the default on fretted instruments. `sounding` writes the note that
sounds with a circle, the default on others.

```rastrum
#set techniques(natural-harmonics: touched, sounding-pitches: always)
#part(violin)[ #harmonic[d'2 b'] |. ]
```

== Harp
<harp-harmonics>
On a harp the note is the string that is plucked, and it sounds an octave higher.
`partial: 3` and `partial: 5` are the twelfth and the seventeenth.

```rastrum
#meter(4/4)
#part(harp)[ #staff[ #harmonic[c4 e] #harmonic(partial: 3)[c2] |. ] #staff[ R |. ] ]
```

Touch, pinch and harp harmonics on fretted instruments are in
#cross-link("/guide/tablature.typ", reference: <harmonics>)[Tablature].
