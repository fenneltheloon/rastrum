# Pages and paper sizes

The `page` style group sets paper, orientation, margins and the staff size.
`#set page(…)` sets it with Typst's names, as in a Typst document:

```rastrum,page
#set info(title: [Étude])
#set page(paper: "a6", flipped: true, margin: (x: 10mm, rest: 12mm), numbering: none)
#part(flute)[ c4 d e f | g1 | a4 g f e | d1 |. ]
```

| `#set page(…)` | style setting |
|---|---|
| `paper: "a5"` | `page.size` |
| `width: 180mm`, `height: auto` | `page.width`, `page.height` |
| `flipped: true` | `page.orientation: landscape` |
| `margin: 15mm`, `margin: (x: 12mm, top: 20mm)` | `page.margin-top`, `-bottom`, `-left`, `-right` (also `y` and `rest`) |
| `numbering: none` | `page.page-numbers: false` |
| `staff-space: 1.5mm`, `system-gap: 5`, … | the other `page` settings |

## Paper

```text
#set page(paper: "a4")            // the default
#set page(paper: "us-letter")     // a named size
#set page(paper: "9in x 12in")  // custom: width x height
#set page(paper: "auto")          // fit the page to the music
```

```rastrum
#set info(title: [Étude])
#set page(paper: "a5")
#time(4/4)
#part(flute)[ c4 d e f | g1 | a4 g f e | d1 |. ]
```

`page.size` accepts the ISO A and B series, the US sizes and presentation
sizes, with common aliases (`letter`, `legal`, `tabloid`, `b4`). It also takes
the music sizes `concert` (9 × 12 in, customary for scores) and `part`
(9.5 × 12.5 in). See the [paper sizes](../reference/papers.md). An unknown
name gives a warning and falls back to A4.
`page.orientation: landscape` rotates the paper. `page.width` and `page.height`
override one dimension: `page.height: auto` gives a page as tall as the music,
for scrolling.

On the command line: `--paper letter`, `--paper "230mm x 305mm"`,
`--paper auto`, `--landscape`.

```rastrum
#set info(title: [Landscape])
#set page(paper: "a5", flipped: true)
#time(3/4)
#part(oboe)[ c'4 d e | f2. | e4 d c | b,2. |. ]
```

## Auto size for snippets

With `page.size: auto` the page shrinks around the music, which suits examples
for documents, slides and web pages. Systems are as wide as their content, up
to `page.auto-width` (170mm by default); longer music wraps onto more systems.
Use `page.auto-width: none` to keep everything on one line.

```sh
rastrum compile motif.ras --paper auto -o motif.svg
```

Most examples in this book are engraved this way: the box around one is the
edge of its page. Examples about the page itself are shown on their paper.

```rastrum,snippet
#set info(title: [Motif])
#set page(paper: "auto")
#part(violin)[ g8 a b c d4 g |. ]
```

## Margins

`page.margin-top`, `page.margin-bottom`, `page.margin-left` and `page.margin-right`
take lengths (`15mm`, `0.75in`). The defaults are 15 mm, with 18 mm at the
bottom.

```rastrum
#set page(paper: "a6", margin-left: 30mm, margin-top: 40mm)
#time(4/4)
#part(clarinet)[ c4 d e f | g1 |. ]
```

## Staff size

`page.staff-space` is the distance between two staff lines; a five-line staff is
four spaces tall. `auto` chooses a conventional size from the number of staves:

| Staves | Staff space | Staff height | Typical use |
|---|---|---|---|
| 1–4 | 1.75 mm | 7.0 mm | solo, chamber, piano |
| 5–8 | 1.5 mm | 6.0 mm | small ensembles, choir with piano |
| 9–14 | 1.25 mm | 5.0 mm | band, chamber orchestra |
| 15+ | 1.1 mm | 4.4 mm | full orchestra |

Set a fixed size with `page.staff-space: 2mm` or `--staff-space 2`.

## Other page settings

| Setting | Effect |
|---|---|
| `page.system-gap` | extra space between systems (staff spaces) |
| `page.page-numbers` | page numbers from page 2 |
| `page.title-block` | print the header fields above the music |

Music that does not fit on one page runs onto the next. Page numbers start on
page 2, at the foot of the page, and the `copyright` line goes at the foot of
the first:

```rastrum
#set info(title: [Perpetuum], copyright: [© 2026 A. Composer])
#set page(paper: "a6") #set bar-numbers(show: all)
#time(4/4)
#part(violin)[
  c8 d e f g a b c | c b a g f e d c | 
  c8 d e f g a b c | c b a g f e d c | 
  c8 d e f g a b c | c b a g f e d c | 
  c8 d e f g a b c | c b a g f e d c | 
  c8 d e f g a b c | c b a g f e d c | 
  c8 d e f g a b c | c b a g f e d c | 
  c8 d e f g a b c | c b a g f e d c | 
  c8 d e f g a b c | c b a g f e d c | 
  c8 d e f g a b c | c b a g f e d c | 
  c8 d e f g a b c | c b a g f e d c | 
  c1 |.
]
```
