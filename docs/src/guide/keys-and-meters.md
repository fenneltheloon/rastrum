# Keys, meters and polymeter

## Key signatures

```rastrum
#key(eb, major)
part flute { eb4 f g ab | #key(e, major) e, f# g# a | #key(c, minor) c, d eb f | #key(none) c, d e f }
```

`#key` takes a tonic and a mode: `major` (the default), `minor`, `dorian`,
`phrygian`, `lydian`, `mixolydian` or `locrian`. The mode can also be given
as `mode: minor`. `#key(none)` removes the key signature.
Some instruments, such as the horn in F, have no key signature by default and
use accidentals instead.

## Time signatures

```rastrum
#time(4/4)
part flute { c4 d e f | #time(3/4) g a b | #time(6/8) c,8 d e f g a | #time(common) g1 | #time(cut) c2 c }
```

| Write | Meter |
|---|---|
| `3/4`, `6/8`, `7/16` | simple and compound meters |
| `3+2+2/8` | additive meter; also sets the beaming |
| `common`, `cut` | 𝄴 and 𝄵 |

## Where changes apply

A change written *inside a part* applies only to that part. A change written at
the top level, or in a `global { }` block, applies to every part.

A `global` block holds changes that belong to the whole score: keys, meters,
rehearsal marks, tempo and breaks. Spacers (`s1*4`) move it through time.

```rastrum
global {
  s1*2 #key(d, major) #mark s1*2 #time(3/4)
}
part flute  { c4 d e f | g1 | f#4 e d c# | d1 | d4 e f# }
part cello  { c1 | c | d | d | d2. }
```

## Polymeter

Because meters belong to parts, different staves can be in different meters at
the same time. Barlines that fall at the same moment are drawn through the
group. Elsewhere each part draws its own barlines, and systems break only where
every part has a barline.

Meters with the same bar length line up bar for bar:

```rastrum
part flute    { #time(3/4) c4 d e | f2. | e4 d c | g2. }
part clarinet { #time(6/8) c8 d e f e d | c4. g | a8 b c d c b | c2. }
```

Meters with different bar lengths line up where their bars coincide. Here
four bars of 3/4 match three bars of 4/4:

```rastrum
part flute { #time(3/4) c4 d e | f e d | e f g | c,2. }
part cello { #time(4/4) c4 g' c, g' | a, e' a, e' | f, c' f, c' }
```

## Pickups

`#partial(duration)` makes the first bar a pickup of that length. Pickup bars
are numbered 0:

```rastrum
#time(3/4)
part violin { #partial(4) d4 | g2 a4 | b2 }
```
