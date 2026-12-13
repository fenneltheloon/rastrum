# Pitch, octaves and accidentals

## Pitch names and accidentals

Pitches are the letters `a` to `g`, followed by any accidentals:

| Write | Meaning | Example |
|---|---|---|
| `#` | sharp | `f#` |
| `b` | flat | `bb` is B♭, `eb` is E♭ |
| `x` | double sharp | `fx` |
| `bb` after a note name | double flat | `ebb` |
| `n` | natural (forced) | `bn` |
| `!` | always print the accidental | `f#!` |
| `?` | cautionary accidental, in parentheses | `bb?` |

You write the pitch you mean, never the accidental you see. Rastrum works out
which accidentals to print from the key signature and the accidentals earlier
in the bar:

```rastrum
#key(d, major)
#part(<violin>)[ d4 e f# g | f g f# e | d e f#! g | f#? e d2 ]
```

By default an accidental lasts until the end of the bar, and Rastrum adds
cautionary accidentals where common practice expects them (the F♯ in the
second bar above reminds the player of the F natural before it). The duration
rule (common practice, Second Viennese School or modernist) and every kind of
cautionary are style settings: see
[Accidentals and cautionaries](../layout/accidentals.md).

## Relative octaves

Pitches are **relative**. Each note goes to the octave closest to the previous
note, so a scale or melody needs no octave marks at all:

```rastrum
#part(<flute>)[ c4 d e f | g a b c | b a g f | e d c2 ]
```

`'` moves a note an octave higher than the closest choice, and `,` an octave
lower. Write several for larger jumps (`c''`, `g,,`):

```rastrum
#part(<violin>)[ c4 c' c, c | g g' g,, g' ]
```

The first note of each staff is placed relative to the middle line of the
instrument's clef: B4 for treble clef, D3 for bass clef, C4 for alto clef.
Chords count from their first note, and the next note counts from the chord's
first note.

## Concert pitch

All input is in **concert pitch** (sounding pitch). A clarinet in B♭ and a
violin playing the same notes have the same source. Rastrum transposes the
clarinet part into written pitch for you. See
[Instruments and transposition](instruments.md).
