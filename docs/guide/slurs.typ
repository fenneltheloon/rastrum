#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Slurs and ties")

= Ties
<ties>
`~` after a note ties it to the next note of the same pitch. Ties across
barlines and system breaks are handled for you:

```rastrum
#part(flute)[ c2 d~ | d4 e f2~ | f1 ]
```

Rastrum splits notes that cross a barline into tied notes. You can write a
half note on beat 4, and it will be engraved as two tied quarters.

The note a tie goes to prints no accidental, over a barline too. See
#cross-link("/layout/accidentals.typ", reference: <tied-notes>)[Tied notes] to repeat it there.

A `~` after a chord ties every note that continues in the next chord:

```rastrum
#part(piano)[ <c e g>2~ <c e g>4 <d f a> | <c e g>2~ <c f a> ]
```

To tie only some notes of a chord, put `~` on those notes inside the chord.
The other notes end there, and the tied ones carry on into the next note or
chord. A note's `~` goes after its pitch, or after its fingering or notehead.
`#tie` can take its place, with options (see #link(<one-slur-or-tie>)[One slur or tie]):

```rastrum
#part(piano)[ <c e g~>2 g'4 a | <c, e~ g~>2 <d e g> | <c e-3~ g>2 <b e g> ]
```

Each tie curves the way it would if the whole chord were tied: the upper notes'
ties arch up and the lower notes' down.

= Slurs
<slurs>
Put `(` after the first note and `)` after the last:

```rastrum
#part(violin)[ c4( d e f) | g( f e d) | c1 ]
```

You may also write the `(` before the first note, as in `(c d e f)`.

Slurs go on the side opposite the stems. Their ends sit at the notehead, or at
the end of the stem when the stem points toward the slur. Over beamed notes the
slur clears the beam. Slurs arch higher to pass over notes in between.

```rastrum
#part(violin)[ c8( d e f g a b c) | c( b a g f e d c) ]
```

= Nested and overlapping slurs
<nested-and-overlapping-slurs>
Slurs nest, which gives a phrase mark over shorter slurs:

```rastrum
#part(violin)[ c4( d( e) f | g( a) b c) ]
```

Name slurs with `@name` to let them overlap in any way:

```rastrum
#part(violin)[ (@phrase c4 (d e) f | g a b c )@phrase | (@a e4 (@b f g )@a a )@b ]
```

= One slur or tie
<one-slur-or-tie>
`#slur(…)[ … ]` and `#tie(…)` are the long forms, with options for the side, the
height, the thickness and the line. An editor's slur or tie is dashed. See
#cross-link("/guide/adjusting.typ")[Adjusting one object].

```rastrum
#part(violin)[ #slur(dashed)[ c'4 d e f ] | #slur(placement: below, height: 2)[ g f ] e2 #tie(dashed) | e1 |. ]
```

Inside a chord, `#tie(…)` goes after the note it ties, as `~` does, and its
options are for that note's tie alone. After the chord it ties every note, and
its options apply to all of them, except where a note's own `#tie` sets the same
option:

```rastrum
#part(piano)[ <c e #tie(dashed) g~>2 <e g> | <c e #tie(dashed) g>2 #tie(color: red) <c e g> |. ]
```

= Text on a slur
<text-on-a-slur>
`#slur` takes text where it starts (`before:`), where it ends (`after:`) and
anywhere along it (`along:`, with places in percent of its length). The texts go
outside the curve:

```rastrum
#part(violin)[
  #slur(along: "sul tasto")[ c'4 d e f ] | #slur(before: "flaut.", after: "ord.")[ g f e d | c b a g ] |
  #slur(along: (25%: "poco", 75%: [*più*]))[ c4 d e f | g1 ] |.
]
```

= Style settings
<style-settings>
The `slurs` group sets slur and tie shape: thickness at the middle and ends,
the minimum and maximum arch, the arch's proportion of the slur's length, the
clearance from notes and beams, and the gap between tie ends and noteheads.
See the #cross-link("/reference/marks/slurs.typ")[reference].

```rastrum
#set slurs(midpoint-thickness: 0.3, height-ratio: 0.2)
#part(violin)[ c4( d e f) | g( f e d) ]
```
