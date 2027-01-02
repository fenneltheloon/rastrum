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
#meter(4/4)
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
  [`melody: @voice`],
  [with `lead-sheet`: the part it shows; `(@voice, @flute)` for several, `all` (the default) for every part: see #link(<the-melody-of-an-ensemble-score>)[below]],
  [`blank-pages: 2`],
  [with `blank`: how many pages to fill (1 by default)],
  [`blank-systems: 6`],
  [with `blank`: how many systems instead; `auto` (the default) fills `blank-pages`],
  [`bars-per-system: 4`],
  [four bars in each system; `auto` (the default) fits as many as balance the systems, and a list gives the systems theirs one by one: see #link(<bars-per-system>)[below]],
  [`systems-per-page: 8`],
  [at most eight systems on a page: see #link(<systems-per-page>)[below]; `auto` (the default) for as many as fit],
  [`page-turns: auto`],
  [where the pages end that are turned: see #link(<page-turns>)[below]],
  [`first-indent: 8`],
  [how far a movement's first system is indented, in staff spaces or as a length (`12mm`); `auto` by default: see #link(<first-system-indent>)[below]],
  [`indent: 4`],
  [how far the systems after the first are indented (`0` by default)],
)

`--set` and Typst's `style:` argument name them `layout.template` and
`layout.bars-per-system`; see the #cross-link("/reference/layout/systems.typ")[reference].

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
  [concert pitch, `bars-per-system: 4`, no instrument names (`#show names: none`), the `melody` part alone if one is set, and the file's `#set lead-sheet(…)`],
  [`blank`],
  [the parts' staves with their clefs, keys and meters, and no music, repeated to fill the page],
)

The lead-sheet template's settings come before the file's own, so the file can
change any of them: `#transpose(written)` keeps a lead sheet for B♭
instruments at written pitch, and `#set layout(bars-per-system: 2)` or
`#set names(show: full)` overrides the template. A lead sheet does not read
`#set score(…)` or `#set part(…)`. Its own rules are `#set lead-sheet(…)` and
`#show lead-sheet: …`, which take the same things and are read by nothing else.

The parts template is the one a single player's part score uses. Its settings
come after the file's, so a part score is always uncondensed unless the
file's `#set part(…)` says otherwise.

In a project, each further score or part score is a
#cross-link("/layout/parts.typ", reference: <layouts>)[layout] in `rastrum.toml`, which names its template and
its players. `#set layout(template: …)` in a file is for a score that is a
single file, such as a lead sheet.

== The melody of an ensemble score
<the-melody-of-an-ensemble-score>
A lead sheet of a score for a band would show every player. `melody:` names
the part that carries the tune, and the lead sheet shows it alone, with its
lyrics and the chord symbols:

#example(page: true, ```rastrum
#set layout(template: "lead-sheet")
#set lead-sheet(layout: (melody: @voice), info: (subtitle: [Lead sheet]))
#set info(title: [Morning Light])
#key(e, minor)
#meter(4/4)
#part(voice)[
  r4 e8 e g4 a8 b~ | b2 r | r4 e,8 e g4 b8 a~ | a1 |.
  #lyrics[ I've been wait- ing so | long for morn- ing light ]
]
#part(electric-guitar)[
  #chords[ Em s1 | C s1 | G s1 | D s1 ]
  <e b' e>2 <e b' e> | <c g' c> <c g' c> | <g d' g> <g d' g> | <d a' d>1 |.
]
#part(bass-guitar)[ e4 e e e | c c c c | g g g g | d'1 |. ]
```)

The chord symbols come from the system-wide `#chords[ … ]` line at the top of
the file or from the melody's own. When there are neither, as here, they come
from the first other part that has some.

With several parts, `melody: (@voice, @flute)`, each has a staff, in score
order. In a work in movements, each movement shows those of them that play in
it, and a movement in which none of them plays is left out.

`melody:` goes at the top of the main file, in `#set layout(…)` or
`#set lead-sheet(…)`. It changes nothing in the full score or the part scores,
so the file can be all three: leave out `template:` and ask for the lead sheet
with `rastrum compile song.ras --template lead-sheet`. In a project,
`rastrum build` writes one beside the score and the part scores when
`rastrum.toml` has a #cross-link("/layout/parts.typ", reference: <layouts>)[layout] for it:

```toml
[layouts.lead-sheet]
template = "lead-sheet"
```

A layout that names its `parts` shows those instead of the melody.

== Where the template is set
<where-the-template-is-set>
The template is chosen before anything else is read: it decides whether the
`#set score(…)` or `#set part(…)` applies. So `template:` goes at the top of
the main file, or in a file it includes at the top level. In `#set score(…)`,
`#set part(…)`, `#set lead-sheet(…)` or a movement it is an error:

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
+ `--layout flutes`, or Typst's `layout:`: that #cross-link("/layout/parts.typ", reference: <layouts>)[layout]'s template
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
#meter(3/4)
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
#meter(4/4)
#part(flute)[ g1 | a | b break | c | d | c | b | a | g | f | e |. ]
```

A bar too wide to fit with the others still goes on a system of its own, and
the last system holds what is left. A multi-bar rest counts as the bars it
stands for.

A list gives the systems of each movement their bars one by one, and its last
number goes on for the systems after it. Here the first system has three bars,
the second two, and every other one four:

```rastrum
#set layout(bars-per-system: (3, 2, 4))
#meter(4/4)
#part(flute)[ g1 | a | b | c | d | c | b | a | g | f | e | d | c |. ]
```

End the list with `auto` to lay out only the first systems by hand, and leave
the others to Rastrum: `bars-per-system: (3, 2, auto)`.

= Systems per page
<systems-per-page>
`systems-per-page` is the most systems that go on a page. Every page that more
music follows gets that many, as long as they fit, and the systems move apart to
#cross-link("/layout/spacing.typ", reference: <filling-the-page>)[fill it]:

#example(page: true, ```rastrum
#set info(title: [Study])
#set page(paper: "a6", flipped: true)
#set layout(systems-per-page: 2, bars-per-system: 2)
#meter(4/4)
#part(cello)[ c4 d e f | g a b c | c b a g | f e d c | c d e f | g f e d | c1 |. ]
```)

Where they do not fit as they are, the systems and their staves first come a
little closer, as far as `staves.least-gap` lets them. A page on which they
still do not fit, such as a first page with a large title block, gets fewer. With
the #link(<empty-staves>)[`blank` template], the staves are spread over the whole
page: `#set layout(template: "blank", systems-per-page: 12)` is manuscript paper
with twelve staves.

= Page turns
<page-turns>
A player needs a hand free to turn a page, so the pages of a part should end at
a rest (Gould, #emph[Behind Bars], pp. 559–561; Ross, #emph[The Art of Music Engraving and
Processing], p. A-4). Only right-hand pages are turned: a left-hand page and the
right-hand page after it lie open together (see
#cross-link("/layout/pages.typ", reference: <facing-pages-and-binding>)[facing pages]).

#table(
  columns: 2,
  table.header([`page-turns`], [Where the pages end that are turned]),
  [`auto` (default)],
  [in part scores: after the system with the best rest for it, when that takes no more pages; in other outputs, wherever the page is full],
  [`rests`],
  [in any output, at the best rest, even if a page stays partly empty or the music takes another page for it; systems also end at long rests where they can],
  [`none`],
  [wherever the page is full],
)

Here the flute rests for three bars after the third. The first page has room
for another system, but ends before the rest, so that the player can turn in it:

#example(page: true, part: "flute", ```rastrum
#set info(title: [Turning])
#set page(paper: "a6")
#meter(4/4)
#tempo(4=120)
#part(flute)[
  c8 d e f g f e d | c8 d e f g f e d | c8 d e f g f e d | 
  R1*3 |
  c8 d e f g f e d | c8 d e f g f e d | c8 d e f g f e d |
  c8 d e f g f e d | c8 d e f g f e d | c8 d e f g f e d |
  c8 d e f g f e d | c8 d e f g f e d | c8 d e f g f e d |
  c8 d e f g f e d | c1 |.
]
```)

What counts is the time there is to turn, by the tempo: the rests at the end of
the page and at the start of the next, together. Four seconds are enough, as in
Gould's table; where no rest is that long, the longest one is taken. Of a piano
or harp part, one hand that rests is enough. Of several players who read one
part score, all of them rest. Cue notes count as rests, and a movement's end is
always a good place, unless the next one follows `attacca`.

With `first-side: auto`, the music ends on a right-hand page, so how many
pages there are decides which of them are turned. In a piece with an odd number of
pages, it may help to start on a left-hand page instead:
`#set page(first-side: left)`.

To turn somewhere else, use `none` and decide with
#link(<bars-per-system>)[`bars-per-system`] and
#link(<systems-per-page>)[`systems-per-page`].

= Indent of the first system
<first-system-indent>
The first system of a piece, and of every movement, starts farther to the right
than the ones after it, so that a new movement is easy to find on the page.
Gould (#emph[Behind Bars], p. 486) asks for this in scores and parts alike,
with or without instrument names to fill the space:

#example(page: true, part: "violin", ```rastrum
#set info(title: [Sonatina])
#set page(paper: "a5", flipped: true)
#movement(title: "Allegro")[
  #meter(4/4)
  #part(violin, name: "Violin")[
    c'4 d e f | g f e d | e d c b | a2 g | c4 d e f | g f e d | e c d b | c1 |.
  ]
]
#movement(title: "Adagio")[
  #meter(3/4)
  #part(violin)[ g4 a b | c2. | d4 c b | a2. | g4 a b | c d e | d c b | a b c | b2 a4 | g2. |. ]
]
```)

`#set layout(first-indent: …)` changes how far, measured from where the later
systems start:

#table(
  columns: 2,
  table.header([`first-indent`], [The first system is indented]),
  [`auto` (default)],
  [6 staff spaces, as in Dorico, where the later systems have no instrument names, as in part scores and solos; elsewhere by as much as the full names are longer than the short ones],
  [`8`],
  [at least 8 staff spaces],
  [`12mm`],
  [at least that length: `mm`, `cm`, `in` or `pt`],
  [`0`],
  [only as far as the instrument names need],
)

Full names that need more room than the indent push the system farther in. An
indent is never more than half the line.

`indent` moves the systems after the first, which otherwise start at the margin
or after their short names: `#set layout(indent: 4)` starts them at least 4 staff
spaces in, and the first one its `first-indent` from there.

With `auto`, only music on paper is indented: a
#cross-link("/layout/pages.typ", reference: <paper>)[page with a width]. A page
sized to fit the music, a score placed in a Typst document with `score`, a lead
sheet and empty staves are not, unless the file sets `first-indent` itself:

```rastrum
#set layout(first-indent: 10, bars-per-system: 4)
#meter(4/4)
#part(flute)[ g1 | a | b | c | d | c | b | a |. ]
```

Like the other layout settings, it can differ between the outputs and the
movements: `#set part(layout: (first-indent: 0))` leaves the part scores
without an indent, and in a movement, `#set layout(first-indent: 0)` changes
that movement only.
