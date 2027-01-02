#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Tempo and rehearsal marks")

= Tempo
<tempo>
`#tempo` prints a tempo mark above the top staff. At the top level it opens
the piece; inside the music it applies where it appears. The text goes in
brackets and the metronome mark in parentheses:

```rastrum
#tempo(4=132)[Allegro]
#part(flute)[ c4 d e f | #tempo(4=96)[Meno mosso] g1 | #tempo(4.=60, parens: true) a1 ]
```

#table(
  columns: 2,
  table.header([Write], [Printed]),
  [`#tempo[Allegro]`],
  [Allegro],
  [`#tempo(4=120)`],
  [♩ \= 120],
  [`#tempo(4=120)[Allegro]`],
  [Allegro ♩ \= 120],
  [`#tempo(4=120, parens: true)[Allegro]`],
  [Allegro (♩ \= 120)],
  [`#tempo(beat: 2, bpm: 60)`],
  [𝅗𝅥 \= 60],
)

The metronome mark is put in parentheses #strong[only] with `parens: true`. Dotted beats work as expected: `4.=60`. The text is bold by a
#cross-link("/layout/rules.typ", reference: <default-rules>)[default rule]; `#show tempo: set text(weight: "regular")`
turns it off, and `#show metronome: set text(…)` styles the metronome mark. The note symbol's size is `marks.metronome-scale`.

= Rehearsal marks
<rehearsal-marks>
`#mark` places the next automatic rehearsal mark (A, B, C, … by default);
`#mark[X]` uses your own label:

```rastrum
#set mark(enclosure: circle)
#part(flute)[ mark c1 | d1 | mark e1 | #mark[Coda] f1 ]
```

#table(
  columns: 2,
  table.header([Setting], [Values]),
  [`marks.rehearsal-sequence`],
  [`letters` (A–Z, AA, AB, …), `numbers`, `bar-numbers`],
  [`marks.rehearsal-skip-i`],
  [leave out the letter I (traditional)],
  [`marks.rehearsal-enclosure`],
  [`box`, `circle`, `none`],
  [`marks.rehearsal-restart`],
  [in a work with #cross-link("/guide/movements.typ")[movements]: `movement` (start again from A) or `never`],
  [`marks.rehearsal-align`],
  [`barline` (default) or `note`: see below],
  [`text.rehearsal-size`],
  [the size of the label, in staff spaces (default `2.8`, about 14pt)],
)

A rehearsal mark at the start of a bar is centred on the barline before it,
as in Dorico and MuseScore; at the start of a system it lines up with the
start of the staff. `#set mark(align: note)` starts it at the bar's first note
instead. A mark in the middle of a bar starts at the note it is written
before.

The default size is close to Dorico's and MuseScore's. Change it with
`#set text(rehearsal-size: 2.4)`, or `--set text.rehearsal-size=2.4`.

== Placement
<placement>
Tempo marks, rehearsal marks, segno, coda and system text sit as close to
the staff as the music under them allows. Each mark clears what is drawn
between its left and right edges (notes, beams, slurs, chord symbols,
voltas, bar numbers and the marks placed before it), so a rehearsal mark
sits beside a chord symbol rather than above the whole chord line, and only
rises over a chord symbol, a high note or a volta that is under it:

```rastrum
#meter(6/8)
#key(a, major)
#chords[ A s2. | D s2. | E s2. | A s2. ]
#part(violin)[ #mark a8 c e a4 a8 | f4 f8 e4 e8 | #mark e8 c a b a f | a2. |. ]
```

#table(
  columns: 2,
  table.header([Setting], [Meaning]),
  [`marks.staff-distance`],
  [least distance from the top staff line, in staff spaces (default `1`)],
  [`marks.padding`],
  [least gap to anything under or beside a mark (default `0.4`)],
)

The enclosure is part of the mark, so a #cross-link("/layout/rules.typ")[show rule] on
`mark` reaches it: its stroke takes the text's colour.

```rastrum
#show mark: set text(fill: maroon)
#part(flute)[ #mark c1 | d1 | #mark e1 | f1 ]
```

= Segno and coda
<segno-and-coda>
```rastrum
#part(flute)[ segno c1 | d1 | coda e1 ]
```

= Expressive text
<expressive-text>
`c4^"…"` puts text above a note and `c4_"…"` below it. The text is
Typst markup; see #cross-link("/guide/text.typ")[Staff and system text] for system text and the
`#markup` command:

```rastrum
#part(violin)[ c4^"dolce" d e f_"pizz." | g1 ]
```

= Pedalling
<pedalling>
```rastrum
#part(piano)[
  #staff[ c,4 e g c | b g e c ]
  #staff[ c2 ped g pedup | g2 ped c pedup ]
]
```

`#ped` takes text in front of its sign (`before:`), behind it (`after:`), and between it
and where the pedal comes up (`along:`). `#pedup` takes `before:` and `after:`:

```rastrum
#part(piano)[
  #staff[ c,4 e g c | b g e c | c1 ]
  #staff[ c2 #ped(before: "con") g | g2 c #pedup | c1 #ped(after: "sempre") ]
]
```
