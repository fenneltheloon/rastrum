# Score header

The header fields are set with `#set info(…)`, as a Typst document's are with
`#set document(…)`. They go at the top level of the main file:

```rastrum,page
#set info(
  title: [Sonatina],
  subtitle: [for flute _and_ piano],
  composer: "A. Composer",
  arranger: "arr. B. Arranger",
  lyricist: "C. Poet",
  opus: "Op. 12",
  dedication: "for D.",
  copyright: "© 2026",
)
#part(flute)[ c4 d e f | g1 ]
```

A value in brackets is Typst markup: `title: [*Bold* and _emphasis_]`. A value
in quotes is plain text, shown as it is written, so `composer: "J_S_Bach"`
keeps its underscores. `none` removes a field set earlier.

| Field | Placement |
|---|---|
| `title`, `subtitle`, `dedication` | centred above the music |
| `composer`, `arranger`, `opus` | right |
| `lyricist`, `poet`, `instrument` | left, in italics |
| `copyright` | foot of the first page |
| `piece`, `date`, `source`, `tagline` | stored in the output's `header` for your own layouts |

Each field is also a command of its own, `#title[Sonatina]`, whose content in
brackets is Typst markup; write `\[` and `\]` for brackets. The older spelling,
`title "Sonatina"`, is an error that shows the command.

Every field but `instrument` is an [element](../layout/rules.md) that set and
show rules style:

```rastrum,page
#set info(title: [Sonatina], composer: "A. Composer")
#set title(style: "italic", weight: "regular")
#show composer: smallcaps
#part(flute)[ c4 d e f | g1 ]
```

In a work with [movements](movements.md), the header fields at the top of the
work make the title block, and `#set info(…)` inside a movement gives that
movement's heading: a song's poet, a piece's composer, a movement's subtitle.
In `#score[ … ]` and `#parts[ … ]`, it gives the fields of that output (a part
score's `subtitle: [Horn in F]`).

The dedication, title and subtitle are set close together, as one group.
The title block can be turned off with `page.title-block: false`. Its sizes are
`text.title-size`, `text.subtitle-size` and `text.header-size` (in points).
Embedded scores (the Typst `score` function) leave the header out unless you
pass `header: true`.
