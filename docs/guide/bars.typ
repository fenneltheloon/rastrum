#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Bars and barlines")

= Bar checks
<bar-checks>
`|` marks the end of a bar. Rastrum knows where bars end from the time
signature, so `|` is a #emph[check]: if it falls in the middle of a bar you get a
warning that names the bar and the part. Bar checks are optional, but they catch
most rhythm mistakes.

```rastrum
#time(3/4)
#part(flute)[ c4 d e | f2. | g4 a b | c2. ]
```

= Barline types
<barline-types>
#table(
  columns: 2,
  table.header([Write], [Barline]),
  [`|`],
  [normal (and bar check)],
  [`||`],
  [double],
  [`|.`],
  [final],
  [`|:`],
  [start repeat],
  [`:|`],
  [end repeat],
  [`:|:`],
  [end and start repeat],
  [`|!`],
  [dashed],
)

```rastrum
#part(flute)[ c4 d e f || g a b c |! b a g f |: e d c d :|: e f g a :| g1 |. ]
```

A score with no final barline gets one automatically. A double barline is drawn
before a key change unless `barlines.double-before-key-change` is off. A key
change in the middle of a bar gets one too, unless
`barlines.double-before-mid-bar-key-change` is off: it does not start a new bar,
so bar numbers are unchanged (see
#cross-link("/guide/keys-and-meters.typ", reference: <key-changes-in-the-middle-of-a-bar>)[Key changes in the middle of a bar]).

= System breaks
<system-breaks>
`break` forces a new system where it is written. Otherwise systems are
broken to balance their fullness. See #cross-link("/layout/spacing.typ")[Spacing and line breaks].

```rastrum
#part(flute)[ c4 d e f | g1 break | a4 g f e | d1 ]
```

== Breaks in the middle of a bar
<breaks-in-the-middle-of-a-bar>
Written inside a bar, `break` divides the bar between two systems, as Gould
describes in #emph[Behind Bars] (p. 489–90) and as Dorico does:

- the first system ends without a barline;
- the second starts with the clef and key but no time signature, and its bar
  number is in parentheses, #emph[(2)], to show that the bar goes on
  (`bar-numbers.split-bars`: `parentheses`, `plain` or `none`);
- notes that sound across the break are tied over it, and a whole-bar rest
  becomes rests that show the beats on each side;
- beams stop at the break.

```rastrum
#time(4/4)
#part(violin)[ c8 d e f g f e d | c2~ c4 break d4 | e8 d c b c4 g | c1 |. ]
#part(cello)[ R | c2. break b4 | R | c1 |. ]
```

Divide a bar between whole beats, so that the reader can still count it:
a break that falls inside a beat gets warning
#cross-link("/reference/diagnostics.typ", reference: <w0022>)[W0022]. A bar cannot be divided inside a
tuplet or a bar repeat, and such a break goes to the next barline instead.

In a part, Gould adds two short diagonal strokes on the middle line where the
divided bar breaks off, to warn the player that the bar is not finished, and
keeps both halves of the bar on one page. Rastrum does both in part scores
(`barlines.split-bar-mark`: `auto`, `always` or `never`):

#example(part: "flute", ```rastrum
#time(4/4)
#part(flute)[ c8 d e f g f e d | c16 d e f g f e d break c8 e g e | c1 |. ]
```)

Gould allows a bar to be divided only when it is too long to fit on one system,
or when three bars fit better on two systems, a bar and a half on each. Rastrum
divides a bar that is too wide for a system by itself
(`layout.split-long-bars`, see #cross-link("/layout/spacing.typ", reference: <line-breaking>)[Line breaking]).

= Bar numbers
<bar-numbers>
Bar numbers appear at the start of each system by default. Change this with the
`bar-numbers` style group:

```rastrum
#set bar-numbers(show: all, enclosure: box)
#part(flute)[ c4 d e f | g1 | a4 g f e | d1 ]
```

As with rehearsal marks, the enclosure is part of the bar number's text, so
`#show bar-numbers: …` styles both.

Pickup bars are numbered 0, so the first full bar is bar 1. In a work with
#cross-link("/guide/movements.typ")[movements], each movement starts again from bar 1 unless
`bar-numbers.restart` is `never`.
