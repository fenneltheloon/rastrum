#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "A large project")

#let folder = "/examples/passacaglia/"
#let players = (
  "flute", "oboe", "clarinet", "bassoon",
  "horn1", "horn2", "trumpet1", "trumpet2", "trombone", "tuba",
  "timpani",
  "violin1", "violin2", "viola", "cello", "double-bass",
)
#let source(path) = read(folder + path)
#let files = ("house.ras", "global.ras", ..players.map(p => "parts/" + p + ".ras")).map(p => (p, source(p))).to-dict()

`examples/passacaglia` in the repository is a score at the size of real
orchestral work: sixteen players, 200 bars and twenty files. Copy its layout for
a large piece of your own, or use it to try Rastrum's speed on your machine.

The music is written by a script to fill the pages, not by a composer. An
eight-bar ground is heard twenty-five times, as a theme and twenty-four
variations, with solos, tuttis, a change of key and long rests.

```text
passacaglia/
├── rastrum.toml      names the main file, the output folder and the layouts
├── score.ras         the title, the players, and the page sizes
├── house.ras         how everything looks
├── global.ras        key, meter, tempo and rehearsal marks
└── parts/
    ├── flute.ras     one file per player, sixteen in all
    ├── oboe.ras
    └── …
```

= The main file
<the-main-file>
`score.ras` holds no music. It lists the players in score order and includes
each one's file:

#raw(source("score.ras"), lang: "ras", block: true)

= The layouts
<the-layouts>
`rastrum.toml` lists the scores and part scores to make, the project's
#cross-link("/layout/parts.typ", reference: <layouts>)[layouts]. The horns read from one stand, everyone else has a
part score of their own, and the strings have a score for their rehearsals:

#raw(source("rastrum.toml"), lang: "toml", block: true)

= What the players share
<what-the-players-share>
The key, meter, tempo and rehearsal marks are written once, in `global.ras`. A
#cross-link("/guide/parts.typ")[`#global` block] applies them to every part, so
no player's file repeats them and no two parts can disagree:

#raw(source("global.ras"), lang: "ras", block: true)

= One player's file
<one-players-file>
Each file holds only that player's music. A comment names the variation and its
bars before each passage, four bars to a line, so a bar is easy to find. Long
rests are one `R*n`. This is all of `parts/horn1.ras`:

#raw(source("parts/horn1.ras"), lang: "ras", block: true)

= The result
<the-result>
#example(source("score.ras"), files: files, hide-source: true, page: true, pages: (1, 5))

The strokes between the systems of a page are
#cross-link("/layout/spacing.typ", reference: <system-dividers>)[system dividers],
which a score this large gets by itself. Staves with nothing to play are hidden after the first system
(`#set staves(hide-empty: true)` in `house.ras`), so quiet variations take less
room. The first horn's part, with its rests combined:

#example(source("score.ras"), files: files, part: "horn1", hide-source: true, page: true, pages: (1,))

And the part that both horns share, from its layout:

#example(source("score.ras"), files: files, layout: toml(folder + "rastrum.toml").layouts.horns, hide-source: true, page: true, pages: (1,))

= Working on it
<working-on-it>
From the project's folder:

#table(
  columns: 2,
  table.header([Command], [What it does]),
  [`rastrum build`], [writes the full score, the string score and the parts to `build/`: one for both horns, and one each for the others],
  [`rastrum layouts`],
  [lists them with their players and files],
  [`rastrum preview --layout strings`],
  [shows the string score in the browser],
  [`rastrum compile parts/horn1.ras`], [engraves one player's file in context, with the project's key, marks and style],
  [`rastrum preview`], [shows the score in the browser and follows your edits in any of the files],
  [`rastrum profile`], [shows how long each phase takes on your machine],
)

This piece is one movement. A work in several is quicker to edit, because only
the movement you change is laid out again: see
#cross-link("/guide/multi-file.typ", reference: <works-with-movements>)[Works with movements].
