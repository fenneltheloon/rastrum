#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Figured bass")

Figured bass goes in a `#figured-bass[ … ]` block. The figures of one chord
are in angle brackets, the highest first, before the time they take:

```rastrum
#key(c, major)
#part(cello)[
  #figured-bass[ 2 <6>2 | <6 5>2 <4 2>2 | <6>2 <4>4 <3>4 | 1 ]
  c2 e | f g | b, g | c1 |.
]
```

A duration on its own is a spacer, as in every such block (`2` is `s2`), and it
can touch the bracket: `<6 4>2`. A bass note without figures gets a spacer
alone.

= Where to write it
<where-to-write-it>
Like #cross-link("/guide/roman-numerals.typ", reference: <where-to-write-them>)[Roman numerals], figures can be a line in the music, a line
of the whole score, or a mark on one note:

#table(
  columns: 2,
  table.header([Written], [Drawn]),
  [`#figured-bass[ … ]` at the top level],
  [once for the whole score, below the bottom staff of each system],
  [`#figured-bass[ … ]` in music],
  [beside the staff it is in, from where it is written; beside the `#staff[ … ]` blocks of a part, below the last staff],
  [`#figures[…]` after a note],
  [at that note, with no angle brackets],
)

```rastrum
#key(d, minor)
#part(cello)[ d2 #figures[5 3] cs #figures[6 5] | d1 |. ]
```

`figured-bass.system` chooses the staves of the score's own line (`bottom`,
`groups`, `parts`, `top`, `none` or labels such as `@continuo`), and
`figured-bass.part-scores` the part scores that show it. In a score with a
continuo part, a line in that part's music shows it there and in its part
score.

In music, `place: above` or `place: below` chooses the side of the staff for one
block, and `figured-bass.place` for all.

= Writing figures
<writing-figures>
#table(
  columns: 2,
  table.header([Write], [For]),
  [`<6>`, `<6 4>`, `<9 7 3>`],
  [figures from the top down],
  [`<b7>`, `<#6>`, `<n6>`, `<6#>`],
  [an accidental before the figure, or after it],
  [`<#>`, `<b>`, `<6 n>`],
  [an accidental alone, for the third],
  [`<4+>`, `<+6>`],
  [a plus],
  [`<6\>`, `<5/>`],
  [a stroke through the figure: a backslash for a raised one, a slash for a lowered one],
  [`<(6)>`, `<[5]>`],
  [an editorial figure],
  [`<6 _ 3>`],
  [an empty row],
  [`<->`, `<- 3>`],
  [the figure before in that row holds, shown by a line],
  [`"tasto solo"`],
  [words, printed as written],
)

```rastrum
#key(g, minor)
#part(cello)[
  #figured-bass[ <b6>2 <6\ 5/>2 | <4+ 2>2 <6>2 | <7 _ #>2 <(6) [4]>2 | "tasto solo" 1 ]
  g2 a | bf, c | d d | g,1 |.
]
```

A line holds a figure while the bass or another figure moves. `-` stands in
the row of the figure it holds, and the line goes on over bar lines and system
breaks as long as each column repeats it:

```rastrum
#part(cello)[
  #figured-bass[ <6 4>2 <- 3>2 | <7 5 3>2 <- - ->2 | <6 4>2 <5 3>2 ]
  g2 g, | c c, | g' g |.
]
```

What is not a figure is an error (#cross-link("/reference/diagnostics/structure.typ", reference: <e0117>)[E0117]).

A `#let` variable may hold figures on spacers written with their `s`. There,
`<b>` is still a chord of one note, B:

```rastrum
#let romanesca = [ <5>s2 <6>s2 | <5>s2 <6>s2 ]
#part(cello)[ #figured-bass[ #romanesca ] c2 b | a g |. ]
```

= With chord symbols and numerals
<with-chord-symbols-and-numerals>
Lines on the same side of a staff never overlap. Figures are nearest the
staff, then chord symbols, then numerals:

```rastrum
#key(c, major)
#chords[ C 2 G/B 2 | C 1 ]
#part(piano)[
  #staff[ <e g c>2 <d g d'> | <e g c>1 |. ]
  #staff[ c2 b | c1 |. ]
  #figured-bass[ 2 <6>2 ]
  #numerals[ I 2 V6 2 | I 1 ]
]
```

= Appearance
<appearance>
Figures are drawn with the bold figured bass digits of the music font, as
Dorico draws them by default. `scale` sets their size, `align` their place under the note, and
`row-gap` the space between rows:

```rastrum
#set figured-bass(scale: 1.7, align: left, row-gap: 0.6)
#part(cello)[ #figured-bass[ <6 5>2 <b7>2 ] c2 d |. ]
```

`align-system` keeps the figures nearest the staff on one line along a system.
Turn it off and each column goes as close to its note as it can.

Options on `#figured-bass` or `#figures` #cross-link("/guide/adjusting.typ")[adjust] a line or one
column (`#figures(color: red)[6 4]`), and `#show figured-bass: none` hides them
all. Text rules reach the words only, since figures are not text. All
settings are in the #cross-link("/reference/harmony/figured-bass.typ")[reference].

Rastrum prints the figures you write. It does not work them out from the notes,
and does not realise the bass.
