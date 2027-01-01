#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Tuplets")

`#tuplet(3)[ … ]` plays three notes in the time of two. Give any other ratio
as `n:m`, `#tuplet(5:4)[ … ]`; a single number takes the usual ratio
(`3` is `3:2`, `5` is `5:4`):

```rastrum
#part(flute)[ #tuplet(3)[ c8 d e ] #tuplet(3)[ f g a ] b2 | #tuplet(5:4)[ c16 b a g f ] e4 #tuplet(3)[ d4 c b ] ]
```

The command regrids time for all the music in its brackets: where there are
normally two notes there are three. It holds as many tuplets as the music
fills, over any number of bars, and each is printed with its own number:

```rastrum
#meter(3/4)
#part(flute)[ #tuplet(3)[ c8 e g c g e d f a | d a f e g b c g e ] | c2. ]
```

Notes all of one value are counted in that value, so six eighths are two
triplets of eighths and six sixteenths are two triplets of sixteenths. In mixed
values the shorter notes divide a longer one, and a tuplet lasts at least a
quarter: `c8 d16 e f8` is one triplet. A tuplet always ends where a note ends,
so three quarters among eighths are one quarter-note triplet. To count another
value, name it with `unit`:

```rastrum
#meter(2/4)
#part(flute)[
  #tuplet(3)[ c4 d8 e4 f8 ] | #tuplet(3)[ g4 a b ] |
  #tuplet(3)[ c16 b a g a b ] c4 | #tuplet(3, unit: 8)[ c16 b a g a b ] c4
]
```

Full-bar rests (`R`), `S` spacers and bar repeats keep their own length inside
the brackets and belong to no tuplet.

= Tuplets of rests
<tuplets-of-rests>
A tuplet with no notes in it, only rests, needs no number or bracket. It is
shown as the rests it lasts: a full-bar rest where it fills a bar, alone or with
other tuplets of rests beside it, and otherwise rests on the beats. A warning
(`W0025`) names the rest to write instead:

```rastrum
#part(flute)[ c4 d e f | #tuplet(3)[ r2 r r ] | #tuplet(3)[ c8 d e r r r ] g2 ]
```

A tuplet stays as written where something would be lost: a dynamic, a fermata or
another mark on a rest after its first, or a tuplet with too few rests to fill it.
To show every tuplet of rests as it is written, without the warning, set
`tuplets.rests` to `written`:

```rastrum
#set tuplets(rests: written)
#part(flute)[ c4 d e f | #tuplet(3)[ r2 r r ] | #tuplet(3)[ c8 d e r r r ] g2 ]
```

= Beams and brackets
<tuplet-beams-and-brackets>
Each tuplet is beamed on its own by default, even when two tuplets fall in the
same beat group. To let beams run across tuplets, set `#set beams(join-tuplets: true)`.

A tuplet whose notes form exactly one beam needs no bracket, so only the number
is printed, centred on the beam. Other tuplets, such as quarter-note triplets, get a bracket.

```rastrum
#set tuplets(bracket: always, number: ratio)
#part(flute)[ #tuplet(3)[ c8 d e ] #tuplet(3)[ f4 g a ] ]
```

= The look of the numbers
<tuplet-numbers>
Numbers are set in the text font, in italic and not bold, with digits 1.5
staff spaces high (Gould, #emph[Behind Bars], p. 193). They are the `tuplets`
element, so a #cross-link("/layout/rules.typ")[show rule] restyles them, and
`tuplets.size` changes their size:

```rastrum
#set tuplets(size: 2.4)
#show tuplets: set text(weight: "bold")
#part(flute)[ #tuplet(3)[ g'8 a b c d e ] #tuplet(3)[ f4 d b ] ]
```

`#set tuplets(number-font: music)` uses the music font's own tuplet digits
instead, which are bold italic in Bravura. Show rules on the text do not reach
those:

```rastrum
#set tuplets(number-font: music)
#part(flute)[ #tuplet(3)[ g'8 a b c d e ] #tuplet(3)[ f4 d b ] ]
```

= Settings
<tuplet-settings>
#table(
  columns: 2,
  table.header([Setting], [Values]),
  [`tuplets.bracket`],
  [`auto`, `always`, `never`],
  [`tuplets.number`],
  [`number` (3), `ratio` (3:2), `none`],
  [`tuplets.rests`],
  [`collapse` (a tuplet of only rests is shown as plain rests), `written`],
  [`tuplets.number-font`],
  [`text`, `music`],
  [`tuplets.size`],
  [text size in staff spaces (2.1)],
  [`tuplets.bracket-thickness`],
  [line thickness],
)

One tuplet takes `number`, `bracket` and `placement`, and the options of every
object: `#tuplet(3, bracket: always, number: none)[ … ]`. See
#cross-link("/guide/adjusting.typ", reference: <slurs-ties-tuplets>)[Adjusting one object].
