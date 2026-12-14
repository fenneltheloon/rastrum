# Tempo and rehearsal marks

## Tempo

`#tempo` prints a tempo mark above the top staff. At the top level it opens
the piece; inside the music it applies where it appears. The text goes in
brackets and the metronome mark in parentheses:

```rastrum
#tempo(4=132)[Allegro]
#part(flute)[ c4 d e f | #tempo(4=96)[Meno mosso] g1 | #tempo(4.=60, parens: true) a1 ]
```

| Write | Printed |
|---|---|
| `#tempo[Allegro]` | Allegro |
| `#tempo(4=120)` | ♩ = 120 |
| `#tempo(4=120)[Allegro]` | Allegro ♩ = 120 |
| `#tempo(4=120, parens: true)[Allegro]` | Allegro (♩ = 120) |
| `#tempo(beat: 2, bpm: 60)` | 𝅗𝅥 = 60 |

The metronome mark is put in parentheses **only** with `parens: true`. Dotted beats work as expected: `4.=60`. The text is bold by a
[default rule](../layout/rules.md#default-rules); `#show tempo: set text(weight: "regular")`
turns it off, and `#show metronome: set text(…)` styles the metronome mark. The note symbol's size is `marks.metronome-scale`.

## Rehearsal marks

`#mark` places the next automatic rehearsal mark (A, B, C, … by default);
`#mark[X]` uses your own label:

```rastrum
#set mark(enclosure: circle)
#part(flute)[ mark c1 | d1 | mark e1 | #mark[Coda] f1 ]
```

| Setting | Values |
|---|---|
| `marks.rehearsal-sequence` | `letters` (A–Z, AA, AB, …), `numbers`, `bar-numbers` |
| `marks.rehearsal-skip-i` | leave out the letter I (traditional) |
| `marks.rehearsal-enclosure` | `box`, `circle`, `none` |
| `marks.rehearsal-restart` | in a work with [movements](movements.md): `movement` (start again from A) or `never` |

The enclosure is part of the mark, so a [show rule](../layout/rules.md) on
`mark` reaches it: its stroke takes the text's colour.

```rastrum
#show mark: set text(fill: maroon)
#part(flute)[ #mark c1 | d1 | #mark e1 | f1 ]
```

## Segno and coda

```rastrum
#part(flute)[ segno c1 | d1 | coda e1 ]
```

## Expressive text

`c4^"…"` puts text above a note and `c4_"…"` below it. The text is
Typst markup; see [Staff and system text](text.md) for system text and the
`#markup` command:

```rastrum
#part(violin)[ c4^"dolce" d e f_"pizz." | g1 ]
```

## Pedalling

```rastrum
#part(piano)[
  #staff[ c,4 e g c | b g e c ]
  #staff[ c2 ped g pedup | g2 ped c pedup ]
]
```
