#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Grace notes")

#table(
  columns: 2,
  table.header([Command], [Grace notes]),
  [`#grace[…]` or `#grace[c8]`],
  [unslashed grace notes],
  [`#acciaccatura`],
  [slashed (crushed) grace notes],
  [`#appoggiatura`],
  [unslashed (leaning) grace notes],
)

Grace notes come #emph[before] the note they lead to:

```rastrum
#part(flute)[ #acciaccatura[e8] d4 #grace[e16 f#] g4 #appoggiatura[b8] a2 ]
```

Consecutive grace eighths and shorter are beamed together. Turn this off with
`#set beams(grace-beams: false)`. Grace notes are drawn at `notes.grace-scale` of
normal size, and take only the horizontal space they need.

== Accidentals
<accidentals>
Accidentals on grace notes work like those on other notes, at the size of the
grace note. `?` puts one in parentheses, chords stack theirs in columns, and the
settings on #cross-link("/layout/accidentals.typ")[Accidentals] apply, such as
`accidentals.double-cancellation: archaic`, which puts a natural before the
sharp of an F♯ after F𝄪. The grace notes move apart to make room:

```rastrum
#set accidentals(double-cancellation: archaic)
#part(sketch)[ #grace[f?16] g4 #grace[f#16 g# a#?] b4 f##4 #grace[f#16] g4 ]
```
