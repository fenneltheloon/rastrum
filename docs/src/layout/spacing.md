# Spacing and line breaks

## Horizontal spacing

Notes are spaced by duration. A note gets `spacing.ratio` times the space of one
half its length, starting from `spacing.quarter` for a quarter note. The
`spacing.factor` scales everything. Accidentals, dots, grace notes and lyrics
get the room they need, and spacing is kept in step across all staves.

```rastrum
#style[ spacing.factor: 1.4 ]
#part(<flute>)[ c4 d8 e f16 g a b c2 ]
```

```rastrum
#style[ spacing { factor: 0.8; ratio: 1.25 } ]
#part(<flute>)[ c4 d8 e f16 g a b c2 ]
```

## Line breaking

Systems are filled to balance them across the whole piece, in the manner of the
Knuth–Plass line breaker used for text, rather than packing each system as full
as possible. The last system is not left nearly empty. `#break` forces a break.

## Justification

| `spacing.justify` | Effect |
|---|---|
| `auto` | stretch every system to the full width; the last one only if it is at least `spacing.last-system-fill` full |
| `all` | stretch every system |
| `ragged` | never stretch |
| `ragged-last` | stretch all but the last system |

## Vertical spacing

| Setting | Effect |
|---|---|
| `staves.gap` | minimum distance between staves of different parts |
| `staves.gap-within-part` | between the staves of one instrument (piano) |
| `staves.clearance` | minimum clearance between notation of neighbouring staves |
| `page.system-gap` | extra space between systems |

Staves move apart when their contents (high and low notes, dynamics, lyrics)
would otherwise collide.
