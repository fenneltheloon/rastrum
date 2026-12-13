# Score header

Header fields are commands that take their text in square brackets, as in
Typst. They go at the top level of the main file:

```rastrum
#title[Sonatina]
#subtitle[for flute and piano]
#composer[A. Composer]
#arranger[arr. B. Arranger]
#lyricist[C. Poet]
#opus[Op. 12]
#dedication[for D.]
#copyright[© 2026]
#part(<flute>)[ c4 d e f | g1 ]
```

| Field | Placement |
|---|---|
| `#title`, `#subtitle`, `#dedication` | centred above the music |
| `#composer`, `#arranger`, `#opus` | right |
| `#lyricist`, `#poet`, `#instrument` | left, in italics |
| `#copyright` | foot of the first page |
| `#piece`, `#date`, `#source`, `#tagline` | stored in the output's `header` for your own layouts |

Brackets in the text are written `\[` and `\]`: `#title[Suite \[No. 2\]]`.
The older spelling, `title "Sonatina"`, is an error that shows the command.

In a work with [movements](movements.md), the header fields at the top of the
work make the title block, and the same fields inside a movement make its
heading: a song's poet, a piece's composer, a movement's subtitle.

The dedication, title and subtitle are set close together, as one group.
The title block can be turned off with `page.title-block: false`. Its sizes are
`text.title-size`, `text.subtitle-size` and `text.header-size` (in points).
Embedded scores (the Typst `score` function) leave the header out unless you
pass `header: true`.
