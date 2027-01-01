#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Notes, rests and durations")

A note is a pitch name followed by an optional duration:

```rastrum
#part(flute)[ c4 d e f | g2 g | a8 a a a g2 | f1 ]
```

#table(
  columns: 4,
  table.header([Duration], [Written], [Duration], [Written]),
  [breve],
  [`0`],
  [eighth],
  [`8`],
  [whole],
  [`1`],
  [sixteenth],
  [`16`],
  [half],
  [`2`],
  [32nd, 64th, 128th],
  [`32` `64` `128`],
  [quarter],
  [`4`],
  [],
  [],
)

#strong[Durations carry forward.] A note without a duration uses the previous one,
so `c4 d e f` is four quarter notes. The first note of a staff defaults to a quarter.

#strong[Dots] follow the duration. Add one for each augmentation dot:

```rastrum
#part(flute)[ c4. d8 e4.. f16 | g2. r4 ]
```

= Repeating a note or rest
<repeating-a-note-or-rest>
A duration on its own repeats the last note, chord or rest with the new
length, so repeated pitches need not be written out again:

```rastrum
#part(flute)[ a4 8 8 4. 8 | <c e g>2 4 4 | fs8 8 8 8 r8 8 fs4~ | 4 r4 2 ]
```

`a4 8` is a quarter A and an eighth A. The duration carries on from there as
usual, so `a4 8 b` ends on an eighth B, and the next pitch is placed from the
repeated note. A few things to know:

- #strong[Chords] repeat whole: `<c e g>2 4` is two C major chords.
- #strong[Rests] repeat as rests: `r8 8` is two eighth rests, and `R 4` a full-bar
  rest followed by a quarter rest. Spacers and rhythm slashes repeat the same
  way (`s2 4`, `/2 4`). A duration with nothing before it in the voice is an
  error (#cross-link("/reference/diagnostics/structure.typ", reference: <e0119>)[E0119]).
- #strong[Ties, slurs, beams and articulations] attach as they do to any note:
  `a4~ 8`, `a8[ 8 8 8 ]`, `a4 8* 8*`.
- #strong[Accidentals] come with the pitch and are printed by the usual rules: a
  repeated F♯ shows no sharp in the same bar, and shows it again in the next.
  What was written on the first note alone is not repeated: a forced `!` or
  cautionary `?` accidental, and fingerings.
- #strong[Tab notes] take their duration from the number after them (`2v4 8`), so
  `2v4 8 8` is an eighth on fret 2 and another one.
- Grace notes repeat the grace note before them: `#grace[ d16 32 ]`.

Numbers that are not note values, such as `3`, are still errors; a tuplet is
`#tuplet(3)[ c8 d e ]`.

= Rests
<rests>
#table(
  columns: 2,
  table.header([Write], [Meaning]),
  [`r4`],
  [a quarter rest (any duration)],
  [`R`],
  [a full-bar rest, centred in the bar, whatever the meter],
  [`R*4`],
  [four bars of rest; shown as one multi-bar rest in parts],
  [`s4`],
  [an invisible spacer: takes time, prints nothing],
  [`S`],
  [a full-bar spacer, whatever the meter],
  [`s1*8` `S*8`],
  [eight bars of spacer (useful in `#global[ … ]` blocks)],
)

```rastrum
#meter(3/4)
#part(oboe)[ c4 r d | R | r8 e f4 r | R*2 | g2. ]
```

A rest that fills its whole bar is a full-bar rest however it is written:
`r1` in 4/4, `r2.` in 6/8 or 3/4, or a longer rest that runs across barlines
(`r1` in 2/4 fills two bars). It is drawn and spaced exactly as `R` is: a
centred whole rest (a breve rest in bars of 4/2 and longer), and in a part a run
of such bars is combined into a multi-bar rest just as `R*n` is. A rest in a
tuplet and a rest after grace notes keep their written value. A pickup bar shows
how long its rest is: see
#cross-link("/guide/keys-and-meters.typ", reference: <rests-in-a-pickup>)[Rests in a pickup].

```rastrum
#meter(6/8)
#part(clarinet)[ c4. d | r2. | e4. r | r2. | R | f2. ]
```

Where several voices share a staff, a rest that another voice makes unnecessary
is not printed: see #cross-link("/guide/parts.typ", reference: <rests-in-several-voices>)[Rests in several voices].

Spacers hold a voice's place without printing anything. They are useful when a
second voice enters partway through a bar:

```rastrum
#part(piano)[
  #staff[
    #voices[ e4 f g a | b1 ][ s2 c,4 d | e1 ]
  ]
]
```

= Spacers
<spacers>
A dynamics line, a chords line and `#global[ … ]` hold only spacers, so there
the `s` can be left out: a duration on its own is a spacer. `2` is `s2`, `1*4`
is `s1*4`, and marks attach to it as they do to `s2`. `S` is a spacer that fills
its bar, like `R` for rests, and in these lines `*n` on its own is `n` of them.
To pass over eight bars of 4/4, `1 1 1 1 1 1 1 1`, `S S S S S S S S`, `S*8` and
`*8` all do the same; `S` and `*n` follow meter changes.

A mark attached with `-`, `^` or `_` goes at the start of its spacer, however
long the spacer is: `2 2-<` starts the crescendo on beat 3, and `*4-f` puts
the forte on the first of the four bars. In these lines a mark can also stand on
its own, without `-`, `^` or `_`. Then it goes where it is written, after the
spacer before it:

- text, in a dynamics line or `#global[ … ]`: `#global[ s1 "attacca" ]` puts
  #emph[attacca] after a bar of nothing, `#global[ s1-"attacca" ]` at its start;
- dynamics and hairpins, in a dynamics line: `#dynamics[ p *4 < 2 2 | f ]`;
- chord symbols, in a chords line, as always: `#chords[ C *2 F ]`.

A mark or chord symbol after the last spacer of a line goes where the line
ends (`#chords[ C 1 | G7 ]`).

```rastrum
#meter(4/4)
#global[ 1^"Allegro" *2 "rit." ]
#part(violin)[
  #dynamics[ p 2 < 2 | f *1 p ]
  c4 d e f | g1 | a2 g | f1 |.
]
#chords[ C 1 | G7 1 | *1 F ]
```

Elsewhere `S` and `S*n` are full-bar spacers too, but a duration on its own
still repeats the last note (#link(<repeating-a-note-or-rest>)[Repeating a note or rest]).

= Multipliers
<multipliers>
`*n` after a rest or spacer repeats it `n` times. `R*16` is sixteen bars of
rest. In a score the empty bars are shown individually. In a part (see
#cross-link("/layout/parts.typ")[Part extraction]) or a single-part score they are combined
into one multi-bar rest, according to the style setting `rests.multi-rests`.
It is an H-bar, or the traditional symbols with
#cross-link("/layout/parts.typ", reference: <old-style-rests>)[`rests.multi-rest-style`].

```rastrum
#meter(4/4)
#part(trumpet)[ c4 d e f | R*6 | g1 ]
```
