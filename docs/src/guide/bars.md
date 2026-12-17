# Bars and barlines

## Bar checks

`|` marks the end of a bar. Rastrum knows where bars end from the time
signature, so `|` is a *check*: if it falls in the middle of a bar you get a
warning that names the bar and the part. Bar checks are optional, but they catch
most rhythm mistakes.

```rastrum
#time(3/4)
#part(flute)[ c4 d e | f2. | g4 a b | c2. ]
```

## Barline types

| Write | Barline |
|---|---|
| `\|` | normal (and bar check) |
| `\|\|` | double |
| `\|.` | final |
| `\|:` | start repeat |
| `:\|` | end repeat |
| `:\|:` | end and start repeat |
| `\|!` | dashed |

```rastrum
#part(flute)[ c4 d e f || g a b c |! b a g f |: e d c d :|: e f g a :| g1 |. ]
```

A score with no final barline gets one automatically. A double barline is drawn
before a key change unless `barlines.double-before-key-change` is off. A key
change in the middle of a bar gets one too, unless
`barlines.double-before-mid-bar-key-change` is off: it does not start a new bar,
so bar numbers are unchanged (see
[Key changes in the middle of a bar](keys-and-meters.md#key-changes-in-the-middle-of-a-bar)).

## System breaks

`break` forces a new system after the current bar. Otherwise systems are
broken to balance their fullness. See [Spacing and line breaks](../layout/spacing.md).

```rastrum
#part(flute)[ c4 d e f | g1 break | a4 g f e | d1 ]
```

## Bar numbers

Bar numbers appear at the start of each system by default. Change this with the
`bar-numbers` style group:

```rastrum
#set bar-numbers(show: all, enclosure: box)
#part(flute)[ c4 d e f | g1 | a4 g f e | d1 ]
```

As with rehearsal marks, the enclosure is part of the bar number's text, so
`#show bar-numbers: …` styles both.

Pickup bars are numbered 0, so the first full bar is bar 1. In a work with
[movements](movements.md), each movement starts again from bar 1 unless
`bar-numbers.restart` is `never`.
