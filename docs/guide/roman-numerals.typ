#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Roman numerals")

Roman numeral analysis is written like #cross-link("/guide/chord-symbols.typ")[chord symbols]: in a
`#numerals[ … ]` block, each numeral as it is, without quotes, before the
spacer it belongs to. The numerals go below the staff, the figures are raised
or stacked, and a key hangs to the left of its numeral:

```rastrum
#key(c, major)
#part(piano)[
  #staff[ <e g c>2 <f a d> | <d g b> <f g b> | <e g c>1 |. ]
  #staff[ c2 f | g g, | c1 |. ]
  #numerals[ C: I s2 ii6 s2 | V s2 V7 s2 | I s1 ]
]
```

As in every line of spacers, the `s` can be left out: `#numerals[ I 2 V7 2 | I 1 ]`.
The numerals say what you write: they do not change with the key signature or
with a transposing part.

= Where to write them
<where-to-write-them>
There are three places, and one score can use them all:

#table(
  columns: 2,
  table.header([Written], [Drawn]),
  [`#numerals[ … ]` at the top level],
  [once for the whole score, below the bottom staff of each system],
  [`#numerals[ … ]` in music],
  [beside the staff it is in, from where it is written; beside the `#staff[ … ]` blocks of a part, below the last staff],
  [`#numeral[…]` after a note],
  [at that note],
)

```rastrum
#key(g, minor)
#part(cello)[ g2 #numeral[i] c, #numeral[iv] | d #numeral[V7] d, | g1 #numeral[i] |. ]
```

At the top level it is the score's own line, and stays below the lowest staff
that is shown:

```rastrum
#key(c, major)
#numerals[ I 1 | V6/5 1 | I 1 ]
#part(violin)[ c'1 | b | c |. ]
#part(cello)[ c1 | b | c |. ]
```

The setting `numerals.system` chooses other staves, and
`numerals.part-scores` the part scores that show the line. They work as
#cross-link("/guide/chord-symbols.typ", reference: <for-the-whole-score>)[`chords.system` and `chords.part-scores`] do:

#table(
  columns: 2,
  table.header([Value], [The system-wide numerals go]),
  [`bottom`],
  [below the bottom staff of each system (the default)],
  [`groups`],
  [below the bottom staff of each bracketed group, and of each part outside a group],
  [`parts`],
  [below the bottom staff of every part],
  [`top`],
  [above the top staff of each system],
  [`none`],
  [nowhere: the line is not drawn],
  [`(@cello, @piano)`],
  [below the bottom staff of each of these parts],
)

In music, `place: above` or `place: below` chooses the side of the staff for
one block, and `numerals.place` for all. A top-level block has no `place`.

= Writing numerals
<writing-numerals>
#table(
  columns: 2,
  table.header([Write], [For]),
  [`I`, `ii`, `V`, `vii`],
  [the degree, upper or lower case as you write it],
  [`bVI`, `#iv`],
  [an altered degree],
  [`viio`, `vii°`, `viidim`],
  [diminished],
  [`viiø7`, `viih7`],
  [half-diminished],
  [`III+`],
  [augmented],
  [`V7`, `ii6`],
  [one figure, raised],
  [`V6/5`, `V65`, `V4/2`],
  [figures over each other],
  [`V6/4-5/3`],
  [figures that move to others: a cadential six-four],
  [`V7(b9)`, `V7(#5)`],
  [an alteration in parentheses],
  [`IVmaj7`, `IVM7`],
  [a major seventh],
  [`V7/V`, `viio7/ii`],
  [an applied chord: a slash before a numeral, not a figure],
  [`N6`, `It+6`, `Fr+6`, `Ger+6`],
  [the Neapolitan and the augmented sixths],
  [`Cad6/4`, `Cto7`],
  [the cadential six-four and common-tone chords],
  [`(IV)`],
  [a numeral in parentheses],
  [`G: V7`, `f#: i`, `Bb:`],
  [a key before a numeral, or on its own],
  [`vi|G: ii`],
  [a pivot chord: a second reading below the first],
)

```rastrum
#key(c, major)
#part(cello, name: "")[
  #numerals[ C: I 4 V4/3 4 I6 4 V7/V 4 | V 2 vi|G: ii 2 | viio6/5 4 bVI 4 Ger+6 4 V7(b9) 4 | V6/4-5/3 2 I 2 ]
  c4 d e d | g2 a | d,4 af af g | g2 c |.
]
```

The bar line of a numerals block has a space before it. Without spaces on
either side, `|` joins two readings, as in `vi|G: ii`.

Anything else goes in quotes and is printed as it is written. That is how to
write functional analysis:

```rastrum
#part(cello)[ #numerals[ "T" 2 "Sp" 2 | "D7" 2 "T" 2 ] c2 a | g c |. ]
```

Text without quotes that is no numeral is an error (#cross-link("/reference/diagnostics/structure.typ", reference: <e0117>)[E0117]).

A `#let` variable may hold numerals, on spacers written with their `s`:

```rastrum
#let cadence = [ ii6 s2 V7 s2 | I s1 ]
#part(cello)[ #numerals[ #cadence ] f2 g | c,1 |. ]
```

= Appearance
<appearance>
The `numerals` settings change how numerals are drawn, and `text.numeral-font`
and `text.numeral-size` their font and size. `case: upper` prints every numeral
in capitals, and `align` puts them under the middle of the note:

```rastrum
#set numerals(case: upper, align: center)
#set text(numeral-size: 3)
#show numerals: set text(fill: blue)
#part(cello)[ #numerals[ I 2 vi 2 | ii6 2 V7 2 ] c2 a | f g |. ]
```

`#show numerals: none` hides them, with no room kept for them. Options on
`#numerals` or `#numeral` #cross-link("/guide/adjusting.typ")[adjust] a line or one numeral:
`#numerals[ I 2 #numeral(color: red)[V7] 2 ]`.

Neither Gould nor Ross has rules for numerals, and Dorico has no numerals of
its own. Rastrum follows the usual practice of harmony textbooks, and sets
figures as it does #cross-link("/guide/figured-bass.typ")[figured bass]. All settings are in the
#cross-link("/reference/harmony/numerals.typ")[reference].
