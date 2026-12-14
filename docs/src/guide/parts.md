# Parts, staves and voices

## Parts

A part is one player or section: `#part(label)[ music ]`. Its first argument
is its label, a bare name; `name:` gives an optional full name and
`short:` an optional short name, which is used on later systems. The music goes
in the square brackets:

```rastrum
#part(violin1, name: "Violin I", short: "Vln. I")[ c4 d e f | g1 ]
#part(violin2, name: "Violin II", short: "Vln. II")[ a,4 b c d | e1 ]
```

An empty name, `#part(voice, name: "")[ … ]`, hides the name entirely: useful for lead
sheets. Names follow the `names` style group: full then short (the default),
always full, always short, or none.

## Labels

The label names the instrument and identifies the part. It is an instrument id
from the [instrument list](../reference/instruments.md), optionally followed by
a number: `oboe`, `horn3`, `alto-sax2`. Rastrum drops the number to find
the instrument; no instrument id ends in a digit, so this is never ambiguous.

Labels are unique across a project, including included files, so two parts of
the same instrument need numbers:

```rastrum,fail
#part(violin, name: "Violin I")[ c1 ]
#part(violin, name: "Violin II")[ c1 ]
```

Everything else refers to a part by its label with `@`, as Typst refers to a
label: [cues](cues.md)
(`#cue(@violin1)`), [output settings](../layout/parts.md)
(`#parts(@violin1)[ … ]`); and, without the `@`, part scores on the command line
(`--part violin1`, which writes `violin1.pdf`) and in Typst
(`part: "violin1"`). Renaming a part's display name changes none of these.

The older spellings, such as `part <violin> "Violin I" { … }` or
`part violin { … }`, are errors that show the command form.

## Staves

An instrument with more than one staff, such as piano, harp or organ, has one
`#staff[ … ]` block per staff. They are joined by a brace:

```rastrum
#part(piano)[
  #staff[ c4 d e f | g1 ]
  #staff[ c2 g | c1 ]
]
```

## Voices

Music without `#voices` is one voice. Two or more independent lines on one
staff go in `#voices[ … ][ … ]`, one bracketed block per voice, the blocks
touching as in Typst. Where both voices are active, the first takes stems up
and the second stems down. Rests are moved out of the way, and notes that would
collide are offset horizontally:

```rastrum
#part(piano)[
  #staff[
    #voices[ e2 f4 g | a2 g | c1 ][ c2 d4 b | c4 e d b | c1 ]
  ]
]
```

`#voices` can also go in the middle of the music, for a bar or a passage. It
starts where it is written; the first voice carries on the music around it, and
the others last as long as their blocks:

```rastrum
#part(violin)[ c4 d e f | #voices[ e4 f g a | b1 ][ c4 d e c | d1 ] | c1 |. ]
```

A block can also hold a [dynamics line](dynamics.md#marks-between-notes),
`#voices[ c1 | d1 ][ #dynamics[ s2 s2-< | s1-f ] ]`, for marks at beats
where no note starts, or a [chords line](chord-symbols.md#on-a-staff),
`#voices[ c1 | d1 ][ #chords[ "C" s2 "G7" s2 | "C" s1 ] ]`. Neither changes
the stems of the other voices.

Where only one voice has notes, for example while the other rests with spacers,
its stems follow the normal rules. Force a direction with `stemup`,
`stemdown` and `stemauto`.

Voices that touch or cross are offset as follows:

- Notes a second apart sit side by side.
- When voices cross, the lower voice moves right.
- Unisons of the same note value share a notehead.
- Unisons of different note values (a whole note against a half) sit side by side.

These rules are switched by `notes.voice-offset` and `notes.rest-avoidance`.

## Brackets and grouping

Parts are bracketed by instrument family: woodwinds, brass, percussion and
strings each get a bracket, and keyboards get braces. Barlines connect the
staves of each group. Change this with the `brackets` and `barlines.connect`
settings:

```rastrum
#style[ barlines.connect: all; brackets.by-family: false ]
#part(flute)[ c4 d e f ]
#part(oboe)[ c4 d e f ]
#part(violin)[ c4 d e f ]
#part(cello)[ c4 d e f ]
```
