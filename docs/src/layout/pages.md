# Pages and paper sizes

The `page` style group sets paper, orientation, margins and the staff size.

## Paper

```text
style { page.size: a4 }            // the default
style { page.size: us-letter }     // a named size
style { page.size: "9in x 12in" }  // custom: width x height
style { page.size: auto }          // fit the page to the music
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

## Auto size for snippets

With `page.size: auto` the page shrinks around the music, which suits examples
for documents, slides and web pages. Systems are as wide as their content, up
to `page.auto-width` (170mm by default); longer music wraps onto more systems.
Use `page.auto-width: none` to keep everything on one line.

```sh
rastrum compile motif.ras --paper auto -o motif.svg
```

Every example in this book is engraved this way.

## Margins

`page.margin-top`, `page.margin-bottom`, `page.margin-left` and `page.margin-right`
take lengths (`15mm`, `0.75in`).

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
