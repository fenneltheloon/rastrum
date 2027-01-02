#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Repeats and endings")

Repeat barlines are `|:` and `:|`, and `:|:` is both. A repeat at the start of
the music needs no start barline:

```rastrum
#part(flute)[ |: c4 d e f | g1 :| a4 g f e | d1 |. ]
```

A repeat can also start or end inside a bar, after a pickup for example: see
#cross-link("/guide/bars.typ", reference: <barlines-inside-a-bar>)[Barlines inside a bar].

= First and second endings
<first-and-second-endings>
`#volta(n)` (or `#volta[1.-3.]`) starts an ending bracket at the bar where it
appears. The bracket closes at the repeat barline or at the next ending:

```rastrum
#part(flute)[ |: c4 d e f | #volta(1) g1 :| #volta(2) c1 |. ]
```

`before:` puts text in front of the number, `after:` at the end of the bracket, and
`along:` anywhere inside it:

```rastrum
#part(flute)[ |: c4 d e f | #volta(1, after: "dim.") g f e d | c1 :| #volta(2, along: "ultima volta") g'4 e d b | c1 |. ]
```

When a system starts with a repeat, the start-repeat barline is placed after
the clef, key and time signature, with space on both sides.

= Bar repeats
<bar-repeats>
A bar repeat tells the player to play the bars just before it again, without
writing them out. `bar-repeat` (or `#bar-repeat`) stands for one bar and draws
the one-bar repeat sign, a slash between two dots, in the middle of the bar:

```rastrum
#part(violin)[ c4 d e f | bar-repeat | bar-repeat | g1 |. ]
```

`#bar-repeat(n)` repeats the last `n` bars, for #strong[any] `n`, and takes `n`
bars itself. The sign goes on the barline in the middle of those bars, or in
the middle bar when `n` is odd, with the number of bars above it. The sign has
one slash for each bar it repeats: two for two bars, five for five. All its
bars stay on one system:

```rastrum
#meter(3/4)
#part(violin)[
  c4 d e | f g a | #bar-repeat(2) |
  g f e | d2. | e4 f g | #bar-repeat(3) |
  c,2. | d | e | d | c | #bar-repeat(5) | c2. |.
]
```

`times:` repeats the same bars several times in a row:
`#bar-repeat(times: 4)` is four one-bar repeats, `#bar-repeat(2, times: 3)`
plays the last two bars three more times (six bars). A system never breaks
inside the bars of a multi-bar sign.

A bar repeat starts at a barline: one written in the middle of a bar is moved
to the next barline, with a warning (#cross-link("/reference/diagnostics/warnings.typ", reference: <w0017>)[W0017]).
One with fewer bars of music before it than it repeats is drawn, with the
same warning.

== Counting the repeats
<counting-the-repeats>
In a long run of the same sign, players lose count. `#count[ … ]` numbers the
bars of the music in its brackets and prints every fourth number above the
staff, in parentheses: (4) (8). Start it at the written bar, so that bar is 1
and the first repeat is 2:

```rastrum
#part(violin)[ #count[ c8 d e f g f e d | #bar-repeat(times: 8) ] | c1 |. ]
```

`#count` is not only for bar repeats: it counts any bars, such as a vamp or a
long stretch of rests in a score. `#count(2)` prints every second number,
`from:` gives the number of the first bar, and `parentheses: false` leaves the
parentheses out. `before:` and `after:` put text beside the first and the last number
printed (`#count(after: "times")[ … ]`), and `along:` over the bars between. The `count` style group sets the defaults, and the `count`
element styles the numbers (`#show count: set text(weight: "bold")`).

The number of bars over a multi-bar sign is set in the time signature's bold
digits; `bar-repeats.number: false` leaves it out.

= Rhythm slashes
<rhythm-slashes>
Rhythm slashes, one a beat, ask the player to improvise or to play the chords
written above, in time. `/` is one slash and lasts to the next beat of the
meter: a quarter in 4/4, a dotted quarter in 6/8, a half in cut time, and the
groups of an additive meter (2+2+3/8). `#slashes` fills the rest of the bar
with them, and `#slashes(n)` fills `n` bars, counting the one it starts in:

```rastrum
#chords[ C s1 Am7 s1 Dm7 s2 G7 s2 | C s1 ]
#part(guitar)[ #slashes(2) | / / / /> | #slashes |. ]
```

A slash takes an articulation after it (`/>`, `/^`, `/_`), and a length when it
should not end at the next beat (`/2`, `/4.`). Slashes leave the duration of
the notes around them alone: in `c8 /2 d`, the `d` is still an eighth.

```rastrum
#meter(6/8)
#part(guitar)[ #slashes | c4. / | #meter(2+2+3/8) #slashes |. ]
```

Write the slashes apart: `//` starts a comment, as does `/*`.

These are slashes in place of the music, with no stems. To write a rhythm with
slash noteheads, on stems, give the notes slash noteheads instead, on tab
staves too (see #cross-link("/guide/tablature.typ", reference: <rhythmic-slashes>)[Rhythmic slashes]).
