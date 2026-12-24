#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Pages and paper sizes")

`#set page(…)` sets the paper, orientation, margins and the staff size, with
Typst's names, as in a Typst document:

#example(page: true, ```rastrum
#set info(title: [Étude])
#set page(paper: "a6", flipped: true, margin: (x: 10mm, rest: 12mm), numbering: none)
#part(flute)[ c4 d e f | g1 | a4 g f e | d1 |. ]
```)

#table(
  columns: 2,
  table.header([Argument], [Effect]),
  [`paper: "a5"`],
  [the paper size],
  [`width: 9in`, `height: 12in`],
  [a custom size, or one dimension of the paper],
  [`flipped: true`],
  [landscape],
  [`margin: 15mm`, `margin: (x: 12mm, top: 20mm)`],
  [the margins: one length or `auto`, or `top`, `bottom`, `left`, `right`, `x`, `y` and `rest`],
  [`numbering: none`],
  [no page numbers],
  [`staff-space: 1.5mm`, `system-gap: 5`, `title-block: false`, `auto-width: 120mm`],
  [Rastrum's own page settings, below],
)

`--set` and Typst's `style:` argument name the same settings as dotted keys
(`page.size`, `page.margin-left`); see the #cross-link("/reference/style.typ")[style reference].

= Paper
<paper>
```text
#set page(paper: "a4")                // the default
#set page(paper: "us-letter")         // a named size
#set page(width: 9in, height: 12in)   // a custom size
#set page(paper: "auto")              // fit the page to the music
#set page(paper: "ipad-pro-13")       // a tablet screen
```

```rastrum
#set info(title: [Étude])
#set page(paper: "a5")
#time(4/4)
#part(flute)[ c4 d e f | g1 | a4 g f e | d1 |. ]
```

`paper` accepts the ISO A and B series, the US sizes and presentation
sizes, with common aliases (`letter`, `legal`, `tabloid`, `b4`). It also takes
the music sizes `concert` (9 × 12 in, customary for scores) and `part`
(9.5 × 12.5 in), and tablet screens such as `ipad`, `ipad-pro-13`,
`galaxy-tab-s` and `remarkable`, for reading parts on a tablet. See the #cross-link("/reference/papers.typ")[paper sizes]. An unknown
name gives a warning and falls back to A4.
`flipped: true` rotates the paper. `width` and `height` override one
dimension: `#set page(height: auto)` gives a page as tall as the music, for
scrolling.

On the command line: `--paper letter`, `--paper "230mm x 305mm"`,
`--paper auto`, `--landscape`.

```rastrum
#set info(title: [Landscape])
#set page(paper: "a5", flipped: true)
#time(3/4)
#part(oboe)[ c'4 d e | f2. | e4 d c | b,2. |. ]
```

A tablet size makes a PDF that fills the screen with no white border. Screens
are smaller than paper, so narrower margins help:

```rastrum
#set info(title: [Air])
#set page(paper: "ipad-mini", margin: 8mm)
#time(4/4)
#part(violin)[ e'4 d c b | a2 g | f4 e d c | b,1 |. ]
```

= Auto size for snippets
<auto-size-for-snippets>
With `#set page(paper: "auto")` the page shrinks around the music, which suits examples
for documents, slides and web pages. Systems are as wide as their content, up
to `auto-width` (170mm by default); longer music wraps onto more systems.
Use `#set page(auto-width: none)` to keep everything on one line.

```sh
rastrum compile motif.ras --paper auto -o motif.svg
```

The margins shrink too, to 4 mm on every side, so that the snippet brings little
white space of its own; #cross-link("/layout/pages.typ", reference: <margins>)[set them] for more or less, such as
`margin: 0mm` for none.

Most examples in this book are engraved this way: the box around one is the
edge of its page. Examples about the page itself are shown on their paper.

#example(page: false, ```rastrum
#set info(title: [Motif])
#set page(paper: "auto")
#part(violin)[ g8 a b c d4 g |. ]
```)

= Margins
<margins>
`margin` takes one length for every side, or a dictionary of sides, as in
Typst: `top`, `bottom`, `left`, `right`, `x` (left and right), `y` (top and
bottom) and `rest` (the sides not named). Lengths are `15mm`, `0.75in` and so
on.

The default is `auto`, for each side on its own: 15 mm on paper, with 18 mm at
the bottom, and 4 mm when the paper is `auto`
(#cross-link("/layout/pages.typ", reference: <auto-size-for-snippets>)[a snippet]). A snippet's top or bottom margin is 10 mm where
something is printed in it: the `copyright` line, or the page numbers and
running header when movements start new pages. A page with a set width and
`height: auto` keeps the margins of paper.

```rastrum
#set page(paper: "a6", margin: (left: 30mm, top: 40mm))
#time(4/4)
#part(clarinet)[ c4 d e f | g1 |. ]
```

= Staff size
<staff-size>
`staff-space` is the distance between two staff lines; a five-line staff is
four spaces tall. `auto` chooses a conventional size from the number of staves:

#table(
  columns: 4,
  table.header([Staves], [Staff space], [Staff height], [Typical use]),
  [1–4],
  [1.75 mm],
  [7.0 mm],
  [solo, chamber, piano],
  [5–8],
  [1.5 mm],
  [6.0 mm],
  [small ensembles, choir with piano],
  [9–14],
  [1.25 mm],
  [5.0 mm],
  [band, chamber orchestra],
  [15+],
  [1.1 mm],
  [4.4 mm],
  [full orchestra],
)

Set a fixed size with `#set page(staff-space: 2mm)` or `--staff-space 2`.

= Other page settings
<other-page-settings>
#table(
  columns: 2,
  table.header([`#set page(…)`], [Effect]),
  [`system-gap: 5`],
  [extra space between systems (staff spaces)],
  [`numbering: none`],
  [no page numbers (they start on page 2)],
  [`number-position: top`],
  [page numbers in the outer top corner; `bottom` (the full score's default) centres them at the foot],
  [`running-header: on`],
  [the title (and a part's name) at the top of every page after the first],
  [`title-block: false`],
  [leave out the header fields above the music],
)

Music that does not fit on one page runs onto the next. In a full score, page
numbers start on page 2, at the foot of the page, and the `copyright` line goes
at the foot of the first:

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

A part score puts its page numbers in the outer top corners instead, with a
running header: see #cross-link("/layout/parts.typ", reference: <the-part-layout>)[the part layout].

= Facing pages and binding
<facing-pages-and-binding>
Printed music is read two pages at a time: a left-hand page (verso) and a
right-hand page (recto) face each other on the stand, and the player turns the
page after the right-hand one. Rastrum decides which side each page is on, puts
page numbers in the outer corners, and can add a title page or impose the pages
as a booklet.

#table(
  columns: 2,
  table.header([`#set page(…)`], [Effect]),
  [`first-side: auto`],
  [the music starts on a left-hand page when it has an even number of pages, else on a right-hand page: the default],
  [`first-side: right`, `first-side: left`],
  [always on that side],
  [`binding: none`],
  [loose sheets, laid out side by side: the default],
  [`binding: duplex`],
  [printed on both sides and bound at the left: odd pages are right-hand pages],
  [`binding: booklet`],
  [as `duplex`, folded and stapled in the middle: `rastrum compile` writes the sheets],
  [`title-page: auto`],
  [a title page when the binding needs a right-hand page before music that starts on the left: the default],
  [`title-page: on`, `title-page: off`],
  [always, or never (a blank page instead)],
  [`gutter: 5mm`],
  [with a binding: extra margin on the bound edge],
)

== Which side the music starts on
<which-side-the-music-starts-on>
Music with an even number of pages has one page turn fewer when it starts on
a left-hand page: two pages are one spread with no turn, four pages are two
spreads with one turn between them. With an odd number of pages, starting on
either side needs the same turns, so the music starts on the right, as a book
does. `first-side: auto` chooses this way; `left` or `right` decides for the
file. Nothing moves on the page: the side only decides which corner the page
number goes in, and with a binding, which edge is the inner one.

== Title pages
<title-pages>
Loose sheets can start on either side: the first sheet is laid on the left of
the stand. Pages bound at the left can not: page 1 is a right-hand page. So
with `binding: duplex` or `booklet`, music that starts on the left gets a page
before it, and `title-page: auto` makes that page a title page: the title,
subtitle and part name in large type in the upper third, the credits under
them and the copyright at the foot. The music then starts on page 2, a
left-hand page, and keeps its own title block. With `title-page: off` the page
before it is left blank.

`title-page: on` adds a title page whatever the side. Music that starts on the
right then follows a blank page 2, on page 3.

#example(page: true, part: "viola", ```rastrum
#set info(title: [Perpetuum], composer: [A. Composer], copyright: [© 2026 A. Composer])
#set page(paper: "a6", binding: "duplex")
#time(4/4)
#part(viola, name: "Viola")[
  #clef(alto) c4 d e f | g a b c | d c b a | g f e d | c d e f | g a b c |
  d c b a | g f e d | c d e f | g a b c | d c b a | g f e d | c1 |.
]
#part(cello)[ R*12 | c1 |. ]
```)

== Booklets
<booklets>
`binding: booklet` prints the pages as a saddle-stitched booklet: sheets of
twice the page's width, each holding four pages, two on each side. The pages
are padded with blank ones to a multiple of four, and placed so that printing
every sheet on both sides (flipped on the short edge), stacking the sheets in
order and folding them in the middle gives the pages in reading order. An A4
part prints on A3 sheets; a `part`-sized (9.5 × 12.5 in) part on 19 × 12.5 in
sheets.

```sh
rastrum compile horn.ras --set page.binding=booklet -o horn-booklet.pdf
```

`rastrum compile` writes the sheets, with its built-in Typst or an installed
one (`--typst`). The #cross-link("/integration/typst.typ", reference: <booklet>)[Typst package] has a
`booklet` function that imposes any PDF the same way, for a document of your
own.

`gutter` widens the margin on the bound edge, on the left of right-hand pages
and the right of left-hand pages, so that the music clears the binding:
`#set page(binding: "duplex", gutter: 6mm)`. It counts only with a binding.
