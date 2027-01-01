#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Keys, meters and polymeter")

= Key signatures
<key-signatures>
```rastrum
#key(Ef)
#part(flute)[ e4 f g a | #key(E) e, f g a | #key(c) c, d e f | #key(d dorian) d e f g | #key(none) c d e f ]
```

`#key` takes a tonic, written like a note, and optionally a mode. On its own,
the case of the tonic's letter gives the mode: an uppercase letter is major
and a lowercase one minor. Accidentals are spelt as for notes.

#table(
  columns: 2,
  table.header([Write], [Key]),
  [`#key(D)`],
  [D major],
  [`#key(d)`],
  [D minor],
  [`#key(Bf)`, `#key(Fs)`],
  [B♭ major, F♯ major],
  [`#key(bf)`, `#key(fs)`],
  [B♭ minor, F♯ minor],
  [`#key(d lydian)`, `#key(d, lydian)`],
  [D Lydian],
  [`#key(none)`],
  [no key signature],
)

Any other mode, `dorian`, `phrygian`, `lydian`, `mixolydian` or `locrian`,
needs the full form, with the mode after the tonic or as `mode: lydian`.
`major` and `minor` can be written out too: a written mode always wins, so
`#key(d, major)` is D major whatever the case of the letter.
Note names follow the key in effect: above, `e` is E♭ in the first bar and E♮
after `#key(E)`, where `f` is F♯ (see
#cross-link("/guide/pitch.typ", reference: <pitch-names-and-accidentals>)[Pitch]).
Some instruments, such as the horn in F, have no key signature by default and
use accidentals instead.

== Key changes in the middle of a bar
<key-changes-in-the-middle-of-a-bar>
A `#key` can go anywhere in a bar. The new signature is drawn just before the
notes it applies to, after a double barline, and the key holds from there on,
into the following bars. The double barline does not start a new bar, and
`#set barlines(double-before-mid-bar-key-change: false)` leaves it out:

```rastrum
#part(flute)[ c4 d #key(D) e f | g a b a | g f #key(Bf) e d | c1 ]
```

From the change on, notes need no accidentals for the new key, and accidentals
written before it in the bar no longer apply. To remind the player of what the
change altered, set `cautionary.mid-bar-key-change` (see
#cross-link("/layout/accidentals.typ", reference: <key-changes>)[Key changes]).

A capo change inside a bar can change the written key in the same way: see
#cross-link("/guide/tablature.typ", reference: <capo-changes-in-the-middle-of-a-bar>)[Capo changes in the middle of a bar].

= Time signatures
<time-signatures>
```rastrum
#meter(4/4)
#part(flute)[ c4 d e f | #meter(3/4) g a b | #meter(6/8) c,8 d e f g a | #meter(common) g1 | #meter(cut) c2 c ]
```

#table(
  columns: 2,
  table.header([Write], [Meter]),
  [`3/4`, `6/8`, `7/16`],
  [simple and compound meters],
  [`3+2+2/8`],
  [additive meter; also sets the beaming],
  [`common`, `cut`],
  [𝄴 and 𝄵],
  [`none`],
  [no meter: see #cross-link("/guide/free-meter.typ", reference: <free-meter>)[Free meter]],
)

= Where changes apply
<where-changes-apply>
A change written #emph[inside a part] applies only to that part. A change written at
the top level, or in a `#global[ … ]` block, applies to every part.

A `#global` block holds changes that belong to the whole score: keys, meters,
rehearsal marks, tempo and breaks. Spacers (`s1*4`) move it through time.

```rastrum
#global[
  s1*2 #key(d, major) mark s1*2 #meter(3/4)
]
#part(flute)[ c4 d e f | g1 | f4 e d c | d1 | d4 e f ]
#part(cello)[ c1 | c | d | d | d2. ]
```

= Polymeter
<polymeter>
Because meters belong to parts, different staves can be in different meters at
the same time. Barlines that fall at the same moment are drawn through the
group. Elsewhere each part draws its own barlines, and systems break only where
every part has a barline.

== Same bar length
<same-bar-length>
Meters with the same bar length line up bar for bar, whatever their beats:

```rastrum
#part(flute)[ #meter(3/4) c4 d e | f2. | e4 d c | g2. ]
#part(clarinet)[ #meter(6/8) c8 d e f e d | c4. g | a8 b c d c b | c2. ]
```

== Same beats, different subdivision
<same-beats-different-subdivision>
A bar of 3/4 and a bar of 9/8 have the same three beats. The 3/4 bar divides
each beat into two eighths and the 9/8 bar into three. Played together, a
quarter note in one part lasts as long as a dotted quarter in the other, and the
barlines line up. Rastrum does this by default. When two meters have the #strong[same
number of evenly spaced main beats], their bars line up even though the bars
have different written lengths:

```rastrum
#part(flute)[ #meter(3/4) c4 d e | f8 e d e f g | a2. ]
#part(clarinet)[ #meter(9/8) c8 d e f e d c d e | c4. g a | f2. ~ f4. ]
```

The 9/8 part is spaced like triplets against the 3/4 part, but nothing is
written as a tuplet. Each part reads normally in its own meter.

The same goes for 4/4 against 12/8, four beats each:

```rastrum
#part(violin)[ #meter(4/4) c4 d e f | g8 a b c d4 c | c1 ]
#part(cello)[ #meter(12/8) c8 d e f g a g f e d c b | c4 g8 c4 g8 c4. c4 g8 | c1. ]
```

and for 2/4 against 6/8, two beats each:

```rastrum
#part(oboe)[ #meter(2/4) c8 d e f | g4 g | c,2 ]
#part(bassoon)[ #meter(6/8) c8 e g c, e g | c4. g | c,2. ]
```

The main beats of a meter are:

#table(
  columns: 3,
  table.header([Meter], [Main beats], [Evenly spaced]),
  [2/4, 3/4, 4/4, 5/4, 2/2, 3/2],
  [the numerator],
  [yes],
  [6/8, 9/8, 12/8, 6/4, 12/16],
  [the numerator ÷ 3 (dotted beats)],
  [yes],
  [3/8, 3/16],
  [one],
  [yes],
  [5/8, 7/8, 11/8],
  [groups of 2 and 3],
  [no],
  [3+2+2/8, 2+2+2/8],
  [one per group],
  [only if all groups are equal],
)

Meters whose beats are not evenly spaced (5/8, 7/8, 3+2+2/8) never get
stretched. Only meters with the same number of beats line up this way. 3/4
against 4/4 is three beats against four, so those bars keep their own lengths
(see below).

#strong[The top part sets the pulse.] The bars of every other part are stretched or
compressed to fit the bars of the first part in the score. Put the part whose
note values should keep their usual spacing first. A `#partial` pickup is
measured in the top part's time, so the pickup below is one beat in both parts:

```rastrum
#partial(4)
#part(violin)[ #meter(4/4) g4 | c4 d e f | g1 ]
#part(cello)[ #meter(12/8) g,4. | c8 d e f g a b c d e d c | c1. ]
```

== Different bar lengths
<different-bar-lengths>
When the beats differ, the bars keep their written lengths and line up only
where they coincide. Here four bars of 3/4 match three bars of 4/4:

```rastrum
#part(flute)[ #meter(3/4) c4 d e | f e d | e f g | c,2. ]
#part(cello)[ #meter(4/4) c4 g' c, g' | a, e' a, e' | f, c' f, c' ]
```

== The `polymeter.align` setting
<the-polymeteralign-setting>
`polymeter.align` chooses how parts in different meters line up:

#table(
  columns: 2,
  table.header([Value], [Effect]),
  [`beats` (default)],
  [bars with the same number of evenly spaced main beats line up (3/4 with 9/8, 4/4 with 12/8, 2/4 with 6/8)],
  [`bars`],
  [every bar lines up with the top part's bar, whatever its meter],
  [`none`],
  [note values keep their length in every part; barlines line up only where the bars really coincide],
)

With `bars`, 3/4 against 4/4 becomes three beats against four. Each bar of the
cello fits into one bar of the flute:

```rastrum
#set polymeter(align: bars)
#part(flute)[ #meter(3/4) c4 d e | f e d | g2. ]
#part(cello)[ #meter(4/4) c4 g' c, g' | a, e' a, e' | g,1 ]
```

With `none`, an eighth note lasts the same in 3/4 and 9/8. The 9/8 bars are
longer and drift against the 3/4 bars: two bars of 9/8 last as long as three of
3/4, so their barlines meet only every 9/4:

```rastrum
#set polymeter(align: none)
#part(flute)[ #meter(3/4) c4 d e | f e d | e2. | f4 e d | c2. | g2. ]
#part(clarinet)[ #meter(9/8) c8 d e f e d c d e | c4. g a | c8 d e f e d c d e | c4. g a ]
```

The setting can also be given on the command line
(`--set polymeter.align=none`) or from Typst, like any other
#cross-link("/layout/style.typ")[style setting].

= Pickups
<pickups>
`#partial(duration)` makes the first bar a pickup of that length. Pickup bars
are numbered 0:

```rastrum
#meter(3/4)
#part(violin)[ #partial(4) d4 | g2 a4 | b2 ]
```

After the start, `#partial` at a barline makes a pickup bar for a new section.
It is not counted in the bar numbers either:

```rastrum
#set bar-numbers(show: all)
#part(violin)[ c4 d e f | g1 || #partial(4) g4 | a4 g f e | d1 |. ]
```

Inside a part it applies to that part only, so in a score write it in
`#global[ … ]`. When the bar before is short by the length of the pickup, there is no need for
it: write the barline #cross-link("/guide/bars.typ", reference: <barlines-inside-a-bar>)[inside the bar]. For a
bar of any other length, see
#cross-link("/guide/free-meter.typ", reference: <bars-with-their-own-length>)[Bars with their own length].

== Rests in a pickup
<rests-in-a-pickup>
A part that does not play in the pickup writes `R`, as for any other bar. It is
shown as the rests the pickup lasts, on the last beats of the bar, so the player
sees how long it is:

```rastrum
#partial(4.)
#part(flute)[ g8 a b | c1 ]
#part(cello)[ R | c1 ]
```

`rests.pickup` changes this:

#table(
  columns: 2,
  table.header([Value], [A rest that fills a pickup bar]),
  [`duration`],
  [rests of the pickup's own length (the default)],
  [`whole`],
  [a centred whole rest, as in any other bar],
  [`hidden`],
  [nothing: the staff is empty until bar 1],
)

```rastrum
#set rests(pickup: whole)
#partial(4.)
#part(flute)[ g8 a b | c1 ]
#part(cello)[ R | c1 ]
```

`whole` and `hidden` treat a single written rest that fills the pickup, such as
`r4` after `#partial(4)`, like `R`. A rest with a fermata or another
articulation is always shown. A pickup is not a counted bar, so it is
never part of a multi-bar rest.
