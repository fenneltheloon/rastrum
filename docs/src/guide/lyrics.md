# Lyrics

Lyrics go in a `#lyrics[ … ]` block inside the part, after the music. Each
`#lyrics` block is one verse:

```rastrum
#time(3/4)
#part(<soprano>)[
  g'4 a b | c2 b4 | a4( g) a | g2. |
  #lyrics[ Glo- ri- a | in ex- cel- | sis De- | o ]
  #lyrics[ Peace on earth | and good will | to all | men ]
]
```

| Write | Meaning |
|---|---|
| `syl-` | the syllable continues the word; a hyphen is drawn to the next syllable |
| `-` or `--` | a separate hyphen: adds a hyphen to the previous syllable |
| `_` | skip a note (it gets no syllable) |
| `"two words"` or `two~words` | several words on one note (elision) |
| `\|` | ignored; use it to keep your place |

Syllables are matched to notes in order. Notes under a slur after its first
note, and notes continued by a tie, get no syllable. A word that ends on a
melisma gets an extender line under the remaining notes. Hyphens are centred
between syllables and left out when the space is too narrow.

Lyrics can live in their own file. See [Multi-file projects](multi-file.md):

```text
#lyrics[#include "lyrics/verse2.txt"]
```

Lyric size, font and spacing are controlled by `text.lyric-size`,
`text.lyric-font` and the `lyrics` style group.
