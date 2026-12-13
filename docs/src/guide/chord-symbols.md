# Chord symbols

A quoted string before a note is a chord symbol, placed above the staff at that
note. In chord symbols, `b` and `#` after a root become ♭ and ♯:

```rastrum
#key(f, major)
#time(4/4)
#part(<voice>, name: "")[
  "F7" c8 a f ab~ ab2 | "Bb7" bb8 ab f d f2 | "F7" c'8 a f ab~ ab2 | "Gm7" g4 "C7" bb c bb |
]
```

To place a chord in the middle of a held note, split the note with a tie or put
the chord on a spacer in another voice. Chord symbols use `text.chord-size` and
`text.chord-font`. In Typst you can restyle them with
`styles: (chord: (font: "Inter", weight: "bold"))`.
