#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Adjusting one object")

Every object of the notation can be written as a function,
`#name(options)[content]`, and takes options for that one object: its size,
where it goes, its colour and what else can be said of it. The shorthands are
the short way to write the same objects, so `c4>` and `c4 #accent` are the same
accent, and `c4 #accent(scale: 1.4)` is a larger one:

```rastrum
#part(violin)[
  c'4 #prall d #prall(scale: 1.4) e #fermata(color: red) d-f |
  e4 #accent(placement: below) d #dynamic(parentheses: true)[p] c2 #tie(dashed) |
  c1 |.
]
```

To change every object of a kind instead, use a
#cross-link("/layout/rules.typ")[set rule]: `#set articulations(scale: 1.4)`.

= The options every object takes
<common-options>

#table(
  columns: 2,
  table.header([Option], [What it does]),
  [`dx`, `dy`],
  [moves it right and down by this many staff spaces, or left and up when negative, as in Typst],
  [`scale`],
  [its size: `1.2`, `120%`, or one factor for each direction, `(x: 1.5, y: 1)`. A negative factor mirrors it],
  [`color`],
  [a Typst colour, `red`, `rgb("#c00")`],
  [`hide`],
  [`true` leaves it out of the drawing and keeps its place],
  [`rotate`],
  [turns it clockwise: `15deg`, `-0.2rad`],
  [`opacity`],
  [from `0` or `0%` to `1` or `100%`],
  [`origin`],
  [the point that stays in place when it is scaled, turned or slanted: `left`, `top + right`, `center`],
  [`skew`],
  [slants it: `10deg`, or `(x: …, y: …)`],
)

```rastrum
#part(flute)[
  c'4 #trill(rotate: -15deg) d #turn(scale: (x: 1.6, y: 1)) e-f #text(rotate: -10deg, color: blue)[dolce] f |
  #mark(scale: 1.3, color: maroon)[B] g4 #mordent(dx: 0.8) f #dynamic(opacity: 40%)[p] e2 #fermata(dy: -1) |.
]
```

Without an `origin`, an object grows from the point it is placed by: an accent
from its edge nearest the note, a text from its start. It turns and slants
about its centre. A larger mark pushes the marks beyond it outward, as it would
in a style with that size. Moving an object leaves everything else where it is.

The options are named, except an object's main one: `#fermata(long)`,
`#slur(dashed)`, `#barline(double)`. Parentheses that touch a command always
hold its options, so put a space before a slur: `c4 #accent (d e)`.

= Marks on several notes
<marks-on-several-notes>
A mark given music in brackets goes on each note of it, with its options:

```rastrum
#part(violin)[ #staccato[ c'8 d e f ] #accent(color: red)[ g4 a ] | #tenuto(scale: 1.3)[ g4 f e d ] |. ]
```

= Notes and their parts
<notes-and-their-parts>
The notes go in the brackets, written as they always are, and the name says
what of them is adjusted: `#note(color: red)[c4]` is a red C, and
`#stem(color: red)[c4]` a C with a red stem. The brackets hold one note or as many
as you like, and each of them is adjusted:

#table(
  columns: 3,
  table.header([Write], [What it adjusts], [Its own options]),
  [`#note(…)[c4]`], [the note or chord, with everything on it], [`stem`: `up`, `down` or `auto`],
  [`#rest(…)[r4]`], [the rest], [],
  [`#notehead(…)[c4]`], [its noteheads], [a shape, `parentheses` (see #cross-link("/guide/noteheads.typ")[Noteheads])],
  [`#accidental(…)[fs4]`], [its accidentals], [`parentheses`, `brackets`],
  [`#stem(…)[c4]`], [its stem], [`length` in staff spaces],
  [`#flag(…)[c8]`], [its flag], [],
  [`#dots(…)[c4.]`], [its augmentation dots], [],
  [`#beam(…)[ c8 d ]`], [the beam over the notes, as `[c8 d]` is], [`direction`, `thickness`],
)

```rastrum
#part(oboe)[
  c4 #note(scale: 0.7)[d] #note(color: red)[e] #accidental(brackets: true)[fs] |
  #dots(dx: 0.3)[g8.] a16 #rest(dy: -1)[r4] #note(opacity: 40%)[ g8 f e d ] |
  #beam(color: blue, thickness: 0.7)[ c8 d e #notehead(parentheses: true)[f] ] #note(stem: up)[ #stem(length: 6)[c4] d ] |.
]
```

The commands go inside one another, as above, and inside a slur or a beam. The
notes are read as they would be without them, so octaves and note values carry on
from the note before. What is written on a note can go in the brackets or after
them: `#note(scale: 0.7)[c4]-p` is `#note(scale: 0.7)[c4-p]`.

Inside a chord, `#accidental` and `#notehead` go round the notes they adjust:

```rastrum
#part(piano)[ <c' #accidental(dx: -0.5)[ef] #notehead(diamond, color: red)[g]>1 |. ]
```

= Stem direction
<stem-direction>
The direction of a stem is an option of its note: `#note(stem: up)[c4]`,
`#note(stem: down)[ c4 d ]`. To change it from a point in the music on, write a
set rule, `#set note(stem: up)`; it holds to the end of the block it is in, or
until the next one. At the top of a file the rule is for the whole score.
`auto` is the usual direction: down from the middle line, up below it.

```rastrum
#part(oboe)[
  #note(stem: down)[ g'4 a ] g a |
  #set note(stem: up)
  c4 d c8 d e f |
  #set note(stem: auto)
  c2 d |.
]
```

In a bar that two voices share, the upper voice's stems go up and the lower
one's down, whatever was set before `#voices`. A rule written inside one of the
voices, or `#note(stem: …)`, wins over that. Every note under a beam has the
beam's direction, that of its first note with one.

Rastrum 0.2 wrote this `#stem(up)`, `#stemup` or `#voiceOne`. Those are errors
now, with the new way to write them as the fix; `rastrum migrate` changes a
whole project.

= Slurs, ties and tuplets
<slurs-ties-tuplets>
`#slur(…)[ … ]` is a slur over the music in its brackets; `#slur(…)` after a note
starts one there, which `)` ends. `#tie(…)` goes where the `~` would,
also inside a chord (`<c e #tie(dashed) g>2`), for the tie of one note. Both can
be `dashed`, as editors mark their own, or `dotted`, and take `placement`,
`height` and `thickness`. `#tuplet` takes `number`, `bracket` and `placement`:

```rastrum
#part(oboe)[
  #slur(dashed)[ c'4 d e f ] | #slur(height: 2.5, color: red)[ g f e d ] |
  c2 #tie(dotted) c | #tuplet(3, bracket: always, number: ratio, color: blue)[ c8 d e ] #tuplet(3, number: none)[ f e d ] c2 |.
]
```

= Signs of the staff and the bar
<signs-of-the-staff>
Clefs, key and time signatures, barlines, tempo and rehearsal marks and endings
take the options after their own. `#barline` is a barline with options, and
`#bar-number` stands in the bar whose number it adjusts, shows or leaves out:

```rastrum
#part(viola)[
  #clef(alto, color: blue) #key(D, color: maroon) #meter(3/4, scale: 1.2)
  #tempo(4=96, dx: 1)[Allegro] d4 e f | #bar-number(show: true, scale: 1.4) g a b #barline(double, color: red) |
  c2. |.
]
```

= Lyrics and chord symbols
<lyrics-and-chord-symbols>
In a line of them, `#lyric(…)[…]` is one syllable and `#chord-symbol(…)[…]` one
chord symbol. Options on `#lyrics` and `#chords` adjust each one in the line:

```rastrum
#part(soprano)[
  #chords[ C s2 #chord-symbol(color: red, scale: 1.2)[G7] s2 | C s1 ]
  c4 e d b | c1 |.
  #lyrics[ Glo- ri- a #lyric(color: red)[in] ex- ]
]
```

`#numeral(…)[…]` and `#figures(…)[…]` do the same for one
#cross-link("/guide/roman-numerals.typ")[Roman numeral] or one column of
#cross-link("/guide/figured-bass.typ")[figures], in a line of them or on a note, and options on
`#numerals` and `#figured-bass` adjust a whole line.

= What is not moved
<what-is-not-moved>
The options change how an object is drawn. The notes keep their spacing, so
leave room for much larger objects with the
#cross-link("/layout/spacing.typ")[spacing settings]. A clef or key
signature that is printed again at the start of the next system is a new object
and is not adjusted.

- `#cresc(color: …)` and `#line(color: …)` colour the line, not its text. Colour
  the text with a show rule, `#show cresc: set text(fill: red)`.
- `#text(…)` also takes Typst's text arguments, so `#text(fill: red)[…]` works,
  as does `#text(color: red)[…]`.
- A cue shows the notes of another part without the adjustments made there.
  Adjust the cue itself: `#cue(@oboe, color: gray)[R]`.

Every object's own options are in the
#cross-link("/reference/commands.typ")[command reference].
