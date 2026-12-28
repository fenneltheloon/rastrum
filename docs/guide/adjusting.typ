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
  e4 #accent(placement: below) d #p(parentheses: true) c2 #tie(dashed) |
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
  [`scale`],
  [its size: `1.2`, `120%`, or one factor for each direction, `(x: 1.5, y: 1)`. A negative factor mirrors it],
  [`dx`, `dy`],
  [moves it right and down by this many staff spaces, or left and up when negative, as in Typst],
  [`rotate`],
  [turns it clockwise: `15deg`, `-0.2rad`],
  [`skew`],
  [slants it: `10deg`, or `(x: …, y: …)`],
  [`origin`],
  [the point that stays in place when it is scaled, turned or slanted: `left`, `top + right`, `center`],
  [`color`],
  [a Typst colour, `red`, `rgb("#c00")`],
  [`opacity`],
  [from `0` or `0%` to `1` or `100%`],
  [`hide`],
  [`true` leaves it out of the drawing and keeps its place],
)

```rastrum
#part(flute)[
  c'4 #trill(rotate: -15deg) d #turn(scale: (x: 1.6, y: 1)) e-f #text(rotate: -10deg, color: blue)[dolce] f |
  #mark(scale: 1.3, color: maroon)[B] g4 #mordent(dx: 0.8) f #p(opacity: 40%) e2 #fermata(dy: -1) |.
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
`#note` adjusts the note or chord before it, with everything on it, or each note
of the music in its brackets. The parts of a note have names of their own:

#table(
  columns: 2,
  table.header([Command], [Its own options]),
  [`#note`], [],
  [`#rest`], [],
  [`#notehead`], [a shape, `parentheses` (see #cross-link("/guide/noteheads.typ")[Noteheads])],
  [`#accidental`], [`parentheses`, `brackets`],
  [`#stem`], [`up`, `down` or `auto`, and `length` in staff spaces],
  [`#flag`], [],
  [`#beam`], [`direction`, `thickness`],
  [`#dots`], [],
)

```rastrum
#part(oboe)[
  c4 d #note(scale: 0.7) e #note(color: red) f# #accidental(brackets: true) |
  g8. #dots(dx: 0.3) a16 r4 #rest(dy: -1) #note(opacity: 40%)[ g8 f e d ] |
  c8 #beam(color: blue, thickness: 0.7) d e f #notehead(parentheses: true) c4 #stem(length: 6) d |.
]
```

Inside a chord, `#accidental` and `#notehead` go after the note they adjust:

```rastrum
#part(piano)[ <c' eb #accidental(dx: -0.5) g #notehead(diamond, color: red)>1 |. ]
```

`#beam` adjusts the beam the note before it belongs to. With music in brackets,
`#beam[ c8 d e f ]` is a beam, as `[c8 d e f]` is.

= Slurs, ties and tuplets
<slurs-ties-tuplets>
`#slur(…)[ … ]` is a slur over the music in its brackets; `#slur(…)` after a note
starts one there, which `)` ends. `#tie(…)` goes where the `~` would. Both can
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
  #clef(alto, color: blue) #key(D, color: maroon) #time(3/4, scale: 1.2)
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
