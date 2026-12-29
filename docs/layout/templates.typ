#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Templates and layout")

`#set layout(…)` says what kind of output a file is, and how its systems are
laid out. Its main setting is the #strong[template]: a full score, a part score, a lead
sheet or a page of empty staves.

```rastrum
#set layout(template: "lead-sheet")
#set info(title: [Rastrum Blues])
#key(f, major)
#time(4/4)
#part(tenor, instrument: tenor-sax)[
  #chords[
    F7 s1 | Bb7 s1 | F7 s1 | F7 s1 |
    Bb7 s1 | Bb7 s1 | F7 s1 | D7 s1 |
    Gm7 s1 | C7 s1 | F7 s2 D7 s2 | Gm7 s2 C7 s2 |
  ]
  c8 a f af~ af2 | b8 af f d f2 | c'8 a f af~ af2 | r4 a8 c ef d c a |
  b4 d f8 af~ af4 | f4. d8 b4 r | a8 c f a~ a2 | fs4 d c a |
  b4 d8 f~ f2 | e4 g b a8 g | f2 fs2 | g4 b c b |.
]
```

The part is for tenor saxophone, but a lead sheet is at concert pitch, so the
music is printed as it sounds, four bars a system, without the instrument's
name.

= Settings
<settings>
#table(
  columns: 2,
  table.header([`#set layout(…)`], [Effect]),
  [`template: "score"`],
  [a full score: the default],
  [`template: "parts"`],
  [a part score of every part in the file],
  [`template: "lead-sheet"`],
  [a lead sheet],
  [`template: "blank"`],
  [empty staves filling the page: manuscript paper],
  [`blank-pages: 2`],
  [with `blank`: how many pages to fill (1 by default)],
  [`blank-systems: 6`],
  [with `blank`: how many systems instead; `auto` (the default) fills `blank-pages`],
  [`bars-per-system: 4`],
  [four bars in each system; `auto` (the default) fits as many as balance the systems],
)

`--set` and Typst's `style:` argument name them `layout.template` and
`layout.bars-per-system`; see the #cross-link("/reference/style.typ")[style reference].

= Templates
<templates>
A template is a set of defaults for one kind of output. Each one starts from
the same music, so the same parts can be engraved as any of them.

#table(
  columns: 2,
  table.header([Template], [What it changes]),
  [`score`],
  [nothing: the file's own settings and its `#set score(…)`],
  [`parts`],
  [written pitch, uncondensed, multi-bar rests, the file's `#set part(…)` settings and cues, and the #cross-link("/layout/parts.typ", reference: <the-part-layout>)[part layout]: the part's name at the top left instead of before each system, a running header and page numbers in the outer top corners. See also #cross-link("/layout/parts.typ", reference: <part-scores-of-several-players>)[part scores of several players]],
  [`lead-sheet`],
  [concert pitch, `bars-per-system: 4`, no instrument names (`#show names: none`)],
  [`blank`],
  [the parts' staves with their clefs, keys and meters, and no music, repeated to fill the page],
)

The lead-sheet template's settings come before the file's own, so the file can
change any of them: `#transpose(written)` keeps a lead sheet for B♭
instruments at written pitch, and `#set layout(bars-per-system: 2)` or
`#set names(show: full)` overrides the template. A lead sheet does not read
`#set score(…)` or `#set part(…)`.

The parts template is the one a single player's part score uses. Its settings
come after the file's, so a part score is always uncondensed unless the
file's `#set part(…)` says otherwise.

A file that is a shared part score, such as two flutes on one stand, says so
itself:

#example(render: false, ```rastrum
// flutes.ras
#set layout(template: "parts")
#set info(title: [Shared stand], instrument: [Flutes 1–2])
#include "parts/flute1.ras"
#include "parts/flute2.ras"
```)

so `rastrum compile flutes.ras` engraves it as a part score with no
`--template parts`.

== Where the template is set
<where-the-template-is-set>
The template is chosen before anything else is read: it decides whether the
`#set score(…)` or `#set part(…)` applies. So `template:` goes at the top of
the main file, or in a file it includes at the top level. In `#set score(…)`, `#set part(…)` or
a movement it is an error:

#example(fail: true, ```rastrum
#set part(layout: (template: "lead-sheet"))
#part(flute)[ c1 ]
```)

`bars-per-system` and any other layout setting may go wherever other
engraving settings go, including `#set score(…)` and `#set part(…)`:
`#set part(layout: (bars-per-system: 4))` gives every part score four bars
a system.

== The command line and Typst win
<the-command-line-and-typst-win>
What the host asks for wins over the file, from the most to the least
specific:

+ `--part horn1`, or Typst's `part: "horn1"`: that player's part score
+ `--template lead-sheet`, or Typst's `template: "lead-sheet"`
+ `--set layout.template=lead-sheet`, or Typst's `style: ("layout.template": "lead-sheet")`
+ `#set layout(template: …)` in the file
+ the score template

So a lead sheet can still be engraved as a full score, `rastrum compile blues.ras --template score`, and `rastrum build` still writes every part score
of a file whose own template is `lead-sheet`.

= Empty staves
<empty-staves>
The `blank` template turns a file into manuscript paper. Each part keeps its
staves, its name, its clefs and the opening key and meter; the music, lyrics,
chord symbols, tempo marks and bar numbers are left out. The first system is
followed by as many more as fill the page, so name the paper:

#example(page: true, ```rastrum
#set layout(template: "blank")
#set page(paper: "a4")
#set info(title: [Sketches])
#key(d, major)
#time(3/4)
#part(violin)[ d'4 e f ]
#part(piano)[ #staff[ c4 d e ] #staff[ #clef(bass) c,4 d e ] ]
```)

A file with no parts at all gives one treble staff per system:
`#set layout(template: "blank", blank-pages: 4)` with `#set page(paper: "a4")` is
four pages of plain manuscript paper. Systems run the full width, with no barlines inside them.
The blank template's settings come after the file's own: it never shows bar
numbers, condenses staves or folds bars into multi-bar rests. On a page of `auto`
height, the default, it shows eight systems unless `blank-systems` says
otherwise.

= Bars per system
<bars-per-system>
`bars-per-system` gives every system the same number of bars, as lead sheets
and many part scores have. A system ends early at a forced `break`, and the
next one counts from there:

```rastrum
#set layout(bars-per-system: 4)
#time(4/4)
#part(flute)[ g1 | a | b break | c | d | c | b | a | g | f | e |. ]
```

A bar too wide to fit with the others still goes on a system of its own, and
the last system holds what is left. A multi-bar rest counts as the bars it
stands for.
