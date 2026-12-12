# Parts, staves and voices

## Parts

A part is one player or section. It starts with its label in angle brackets,
then an optional full name and an optional short name, which are used on later
systems:

```rastrum
part <violin1> "Violin I" "Vln. I" { c4 d e f | g1 }
part <violin2> "Violin II" "Vln. II" { a,4 b c d | e1 }
```

An empty name, `part <voice> "" { … }`, hides the name entirely: useful for lead
sheets. Names follow the `names` style group: full then short (the default),
always full, always short, or none.

## Labels

The label names the instrument and identifies the part. It is an instrument id
from the [instrument list](../reference/instruments.md), optionally followed by
a number: `<oboe>`, `<horn3>`, `<alto-sax2>`. Rastrum drops the number to find
the instrument; no instrument id ends in a digit, so this is never ambiguous.

Labels are unique across a project, including included files, so two parts of
the same instrument need numbers:

```rastrum,fail
part <violin> "Violin I" { c1 }
part <violin> "Violin II" { c1 }
```

Everything else refers to a part by its label: [cues](cues.md)
(`#cue(part: violin1)`), [output settings](../layout/parts.md)
(`parts(part: violin1) { … }`), part scores on the command line
(`--part violin1`, which writes `violin1.pdf`) and in Typst
(`part: "violin1"`). Renaming a part's display name changes none of these.

The older spelling without angle brackets, `part violin { … }`, is an error that
shows the new one.

## Staves

An instrument with more than one staff, such as piano, harp or organ, has one
`staff { … }` block per staff. They are joined by a brace:

```rastrum
part <piano> {
  staff { c4 d e f | g1 }
  staff { c2 g | c1 }
}
```

## Voices

Two or more independent lines on one staff go in `voice { … }` blocks. Where
both voices are active, the first takes stems up and the second stems down.
Rests are moved out of the way, and notes that would collide are offset
horizontally:

```rastrum
part <piano> {
  staff {
    voice { e2 f4 g | a2 g | c1 }
    voice { c2 d4 b | c4 e d b | c1 }
  }
}
```

Where only one voice has notes, for example while the other rests with spacers,
its stems follow the normal rules. Force a direction with `#stemup`,
`#stemdown` and `#stemauto`.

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
style { barlines.connect: all; brackets.by-family: false }
part <flute>  { c4 d e f }
part <oboe>   { c4 d e f }
part <violin> { c4 d e f }
part <cello>  { c4 d e f }
```
