#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Irregular bars, free meter and cadenzas")

Rastrum works out where bars end from the time signature. This page is about
music that does not follow it: a bar of another length, music with no meter at
all, and cadenzas. The notation follows Gould, #emph[Behind Bars] (p. 87 and
610–12). For repeats and other barlines #emph[inside] a bar, which leave its length
alone, see #cross-link("/guide/bars.typ", reference: <barlines-inside-a-bar>)[Barlines inside a bar].

= Bars with their own length
<bars-with-their-own-length>
`#bar-length(5/4)` gives the bar that starts there its own length. No time
signature is drawn, and the bars after it follow the meter again. The length is
a fraction or a note value (`#bar-length(2.)`):

```rastrum
#set bar-numbers(show: all)
#part(flute)[ c4 d e f | #bar-length(5/4) g4 a b a g | #bar-length(2.) f4 e d | c1 |. ]
```

Like `#meter`, it applies to one part when written in a part, and to every part
in `#global[ … ]`. Write it at the start of the bar. For a pickup in the middle
of a piece, which is not counted in the bar numbers, use
#cross-link("/guide/keys-and-meters.typ", reference: <pickups>)[`#partial`].

= Free meter
<free-meter>
`#meter(none)` turns the meter off, to the next time signature. Each bar then
lasts until the next barline you write, however long that is, so `|` ends a bar
instead of checking it:

```rastrum
#part(flute)[
  c4 d e f | #meter(none) g4^"senza misura" a b8 a g fs e4 | d4 fs a2 f4 |
  #meter(4/4) g1^"a tempo" |.
]
```

- An X cancels the time signature before it. `free-meter.signature` is `auto`,
  `always` (also at the start of the music) or `never`.
- A double barline separates bars with a meter from bars without
  (`free-meter.double-barlines`), and the time signature is always shown again
  where the meter returns, even if it is the same.
- Notes beam in quarters. Use `[` `]` for other beams.
- Only a dashed barline, `|!`, does not end the bar.

At the top level or in `#global[ … ]`, every part shares the free meter, and a
barline written in any part ends the bar in all of them. `R` rests for a bar,
as usual:

```rastrum
#meter(none)
#part(voice)[ g4 a b c b a g2 | a4 g f e2 || ]
#part(organ)[ R | <c f a>1 fermata ]
```

= Cadenzas
<cadenzas>
`#cadenza[ … ]` holds music out of the meter, as long as its notes make it. The
meter stops where it starts and goes on where it ends, with no new time
signature. The other parts write nothing for it: they wait, with a bar rest
under a pause, and their next bar comes after it.

```rastrum
#part(violin)[
  g4 a b c | d1-f fermata |
  #cadenza[ d8^"Cadenza" c b a g4 |! g8 a b c d e fs g |! f4 e d c b2 a trill ] |
  g1 |.
]
#part(cello)[ g4 f e d | g,1 fermata | g1 |. ]
```

A cadenza that starts at a barline is a bar of its own, with one bar number,
as in Gould. Barlines written inside it are drawn on the soloist's staff only:
`|!`, a dashed barline, is the usual way to mark sections. A long cadenza is
divided between systems wherever no beam or note goes over the break.

In part scores, the parts that wait have #emph[cadenza] over their rest. Two
options change what they show: `label: "colla parte"` replaces the text (`""`
leaves it out), and `pause: false` leaves out the pause.

#example(part: "cello", ```rastrum
#part(violin)[ g4 a b c | #cadenza(label: "Violin cadenza")[ d8 c b a g4 a b2 ] | g1 | g |. ]
#part(cello)[ g4 f e d | g,1 | g |. ]
```)

To give an accompanying part something else, such as a held chord, write a
cadenza there too. Cadenzas that start together last as long as the longest:

```rastrum
#part(violin)[ g4 a b c | #cadenza[ d8 c b a g4 a b2 ] | g1 |. ]
#part(cello)[ g4 f e d | #cadenza[ d1 fermata ] | g,1 |. ]
```

== Cadenzas inside a bar
<cadenzas-inside-a-bar>
A cadenza can also start in the middle of a bar. The bar goes on after it from
the beat where it stopped. The other parts hold a note that lasts over that
point, or leave a gap there:

```rastrum
#part(violin)[ c2 fermata #cadenza[ e8 d c b a4 b ] g2 | c1 |. ]
#part(viola)[ e1 | e |. ]
#part(cello)[ c2 fermata g | c1 |. ]
```

= Accidentals
<free-meter-accidentals>
With few barlines to cancel them, accidentals in free meter and in cadenzas
apply to their own note, to the same note straight after it, and within a beamed
group. A later note shows its accidental again. Set
`free-meter.accidentals` to `bar` to make them last to the next barline, as they
do elsewhere. This is about the `common-practice` rule: the other
#cross-link("/layout/accidentals.typ", reference: <duration-rule>)[duration rules] are the same with or without a meter.

```rastrum
#part(flute)[ #cadenza[ fs4 fs g a fs f ] | fs4 fs g a |. ]
```
