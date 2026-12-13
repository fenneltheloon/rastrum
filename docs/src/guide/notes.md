# Notes, rests and durations

A note is a pitch name followed by an optional duration:

```rastrum
#part(<flute>)[ c4 d e f | g2 g | a8 a a a g2 | f1 ]
```

| Duration | Written | Duration | Written |
|---|---|---|---|
| breve | `0` | eighth | `8` |
| whole | `1` | sixteenth | `16` |
| half | `2` | 32nd, 64th, 128th | `32` `64` `128` |
| quarter | `4` | | |

**Durations carry forward.** A note without a duration uses the previous one,
so `c4 d e f` is four quarter notes. The first note of a staff defaults to a quarter.

**Dots** follow the duration. Add one for each augmentation dot:

```rastrum
#part(<flute>)[ c4. d8 e4.. f16 | g2. r4 ]
```

## Rests

| Write | Meaning |
|---|---|
| `r4` | a quarter rest (any duration) |
| `R` | a full-bar rest, centred in the bar, whatever the meter |
| `R*4` | four bars of rest; shown as one multi-bar rest in parts |
| `s4` | an invisible spacer: takes time, prints nothing |
| `s1*8` | eight bars of spacer (useful in `#global[ … ]` blocks) |

```rastrum
#time(3/4)
#part(<oboe>)[ c4 r d | R | r8 e f4 r | R*2 | g2. ]
```

Spacers hold a voice's place without printing anything. They are useful when a
second voice enters partway through a bar:

```rastrum
#part(<piano>)[
  #staff[
    #voice[ e4 f g a | b1 ]
    #voice[ s2 c,4 d | e1 ]
  ]
]
```

## Multipliers

`*n` after a rest or spacer repeats it `n` times. `R*16` is sixteen bars of
rest. In a score the empty bars are shown individually. In a part (see
[Part extraction](../layout/parts.md)) or a single-part score they are combined
into one multi-bar rest, according to the style setting `rests.multi-rests`.

```rastrum
#time(4/4)
#part(<trumpet>)[ c4 d e f | R*6 | g1 ]
```
