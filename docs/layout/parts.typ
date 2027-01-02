#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Full score and part scores")

One project gives both the full score and a part score for every player. Part
scores are per player, not per instrument: a player who doubles gets one part
score with all their instruments (see #cross-link("/guide/doublings.typ")[Players and doublings]),
and several players can share one (see
#link(<part-scores-of-several-players>)[Part scores of several players]). Other
scores of the same music, such as a vocal score, are #link(<layouts>)[layouts]. You
write each part once, and Rastrum builds every output from the same files:

```sh
rastrum build score.ras        # score.pdf and score.parts/<label>.pdf for every part
```

Part scores are engraved:

- at written pitch, unless the score uses `#transpose(concert)`

- uncondensed

- with consecutive empty bars combined into multi-bar rests

- with the part's #cross-link("/guide/cues.typ")[cues]

- without instrument names before the systems: the part's name is at the top
  of the page instead (see #link(<the-part-layout>)[the part layout])

Everything else comes from the main file, so a house style applies to the parts
too. In a work with #cross-link("/guide/movements.typ")[movements], a part score runs
through every movement, each under its heading, and prints #emph[tacet] for a
movement the player sits out. Each part score is named after its #cross-link("/guide/parts.typ", reference: <labels>)[label]:
`#part(horn1, name: "Horn 1")[ … ]` becomes `score.parts/horn1.pdf`.

= The part layout
<the-part-layout>
A part score's pages are laid out as in Dorico's part layouts:

- On the first page, the part's name is at the top left, in a frame, level with
  the title. The composer and the other credits are under the title as in the
  full score, and the copyright line at the foot.
- The systems have no instrument names before them: the reader knows which
  part they hold.
- The first system, and the first of every movement, is indented by 6 staff
  spaces, as Gould advises. `#set part(layout: (first-indent: 0))` turns that
  off: see
  #cross-link("/layout/templates.typ", reference: <first-system-indent>)[Indent of the first system].
- On every later page, a small running header in the middle of the top margin
  gives the part's name and the title, and the page number is in the outer top
  corner: on the right of a right-hand page and on the left of a left-hand one.

A part score has later pages when it has a
#cross-link("/layout/pages.typ", reference: <paper>)[paper size]; without one, its page is fitted to the
music like any other.

#example(page: true, part: "violin", ```rastrum
#set info(title: [Perpetuum], composer: [A. Composer], copyright: [© 2026 A. Composer])
#set page(paper: "a6")
#meter(4/4)
#part(violin, name: "Violin I")[
  c'4 d e f | g a b c | d c b a | g f e d | c d e f | g a b c |
  d c b a | g f e d | c d e f | g a b c | d c b a | g f e d | c1 |.
]
#part(cello)[ R*12 | c1 |. ]
```)

The music above takes two pages, so it starts on a left-hand page: page 2 faces
page 1 on the stand, and there is no page turn. With an odd number of pages the
music starts on a right-hand page, as a book does. See #cross-link("/layout/pages.typ", reference: <facing-pages-and-binding>)[facing pages and
binding] for the rules, for title pages and
for printing a part as a booklet.

The part's name is the `instrument` header field, which a part score fills in
with the part's `name` when the file does not give one. A part score that
several players share keeps the names before their staves, to tell them apart,
and puts their names together at the top, unless its
#link(<layouts>)[layout] has a `name`. So does a player with
#cross-link("/guide/doublings.typ", reference: <percussionists>)[a staff for each instrument].

#table(
  columns: 2,
  table.header([Setting], [Effect]),
  [`#set part(names: (show: full))`],
  [instrument names before the systems after all],
  [`#show score: it => { show names: none; it }`],
  [no instrument names before the full score's systems],
  [`#set page(part-name-border: false)`],
  [the part's name without its frame],
  [`#set page(running-header: off)`],
  [no running header; `on` gives the full score one too],
  [`#set page(number-position: bottom)`],
  [page numbers at the foot of the page, centred],
  [`#show part-name: set text(weight: "bold")`],
  [the part's name in bold (the element is `part-name`; rules for `instrument`, the header field, apply too)],
  [`#show running-header: set text(style: "normal")`],
  [the running header upright (it is italic by default)],
)

Pages end where the player has time to turn them, if there is such a place: see
#cross-link("/layout/templates.typ", reference: <page-turns>)[page turns].

= Settings per output
<settings-per-output>
`#set score(…)` changes the full score only, and `#set part(…)` the part scores
only. Both go at the top level of a file or in a movement, never in music. Each
argument names what a set rule names, with its settings in a dictionary:
`#set page(paper: "a3")` for one output is `#set score(page: (paper: "a3"))`.

#example(render: false, ```rastrum
#set info(title: [Chorale])
#include "house.ras"
#include "parts/winds.ras"
#include "parts/strings.ras"

#set score(                     // the full score only
  transpose: concert,
  page: (paper: "a3"),
  bar-numbers: (show: all),
)

#set part(                      // every part score
  page: (paper: "a4", staff-space: 1.75mm),
)

#set part(@horn1,               // one part score, on top of the rule above
  info: (subtitle: [Horn in F 1]),
  page: (paper: "letter"),
)
```)

#table(
  columns: 2,
  table.header([Argument], [What it holds]),
  [`page`, `info`, `layout`, `notation`, `engraving`, any element or style group],
  [the settings its set rule takes, in a dictionary: `mark: (enclosure: circle)`],
  [`transpose`],
  [`concert` or `written`, as in `#transpose(concert)`],
  [`@label`, in `#set part(…)` only],
  [the part scores the settings are for; none means every one],
)

Show rules for one output work as in Typst: `#show score: …` for the full
score, `#show part: …` for every part score, and
`#show part.where(label: "horn1"): …` for one. A set rule after the colon
styles the whole output. For more, write a function that applies its rules to
what it is given and ends with it:

#example(page: true, ```rastrum
#set info(title: [Evening Song])
#show score: set text(fill: navy)
#show score: it => {
  show tempo: set text(fill: maroon)
  show fingering: none
  it
}
#part(violin)[ #tempo(4=72)[Andante] c'4-1 d e f | g1 |. ]
```)

The function holds any set or show rule that the top of a file takes, so
`show @oboe: none` hides a part and `show names: none` the instrument names. It
can hold nothing else: a score is not a text to put in a box.

The same setting may be given in several rules: a later one wins. The blocks
`#score[ … ]` and `#parts[ … ]` of earlier versions are errors that show the
rules to write.

Settings stack from general to specific:

+ the main file (and what it includes)
+ `#set score(…)` and `#show score: …`, or for part scores `#set part(…)` and `#show part: …`
+ `#set part(@label, …)` and `#show part.where(label: …): …`
+ the project's #link(<layouts>)[layout], if the output is one
+ `--set` on the command line, or `style:` in Typst

Which of them applies depends on the output's template: `#set score(…)` for the
score template, `#set part(…)` for the parts template, and
#cross-link("/layout/templates.typ", reference: <the-melody-of-an-ensemble-score>)[`#set lead-sheet(…)`]
for the lead-sheet template. A file can choose its own
template with `#set layout(template: …)`; see #cross-link("/layout/templates.typ")[templates and
layout].

`#set part(@oboe, @horn1, @horn2, …)`, with several parts, applies its settings
to those parts and, where no #link(<layouts>)[layouts] are listed, limits the part scores to them; it may have no settings at
all. With no such rule anywhere, every part gets a part score. Every reference
must name a part:

#example(fail: true, ```rastrum
#part(oboe)[ c1 ]
#set part(@oboe, @hron, page: (paper: "a5"))
```)

= Layouts
<layouts>
A project often needs more than the full score and one part score for each
player: a vocal score, a string score for rehearsals, two flutes on one stand, a
book for the percussion section. Each of these is a #strong[layout]: some of
the project's players, and a template. The project's
#cross-link("/guide/multi-file.typ", reference: <the-project-file>)[`rastrum.toml`] lists them,
and `rastrum build` writes exactly what it lists. The `.ras` files hold the music and
how it looks, not what is made of it:

```toml
[project]
main = "score.ras"
output = "build/"

[layouts.score]                        # the full score

[layouts.parts]                        # a part score for each player
template = "parts"
per-player = true

[layouts.flutes]                       # one that two players share instead
template = "parts"
parts = ["flute1", "flute2"]
name = "Flutes 1–2"

[layouts.vocal]                        # a score of some of the players
parts = ["soprano", "alto", "piano"]
info.subtitle = "Vocal score"
style.page.size = "a4"
```

This gives `build/score.pdf`, `build/score-vocal.pdf`, `build/score.parts/flutes.pdf`, and
in `build/score.parts/` a file for each player but the two flutes. `rastrum layouts` prints
the list, with the players and the file of each, without engraving anything:

```text
score.ras gives, as rastrum.toml lists them:

LAYOUT  TEMPLATE  PLAYERS               FILE
score   score     all                   build/score.pdf
flutes  parts     flute1, flute2        build/score.parts/flutes.pdf
parts   parts     soprano               build/score.parts/soprano.pdf
parts   parts     alto                  build/score.parts/alto.pdf
parts   parts     piano                 build/score.parts/piano.pdf
vocal   score     soprano, alto, piano  build/score-vocal.pdf
```

A project that lists no layouts, and a score that belongs to no project, give the
first two of these: the full score, and a part score for each player.

#table(
  columns: 3,
  table.header([Key], [Default], [Meaning]),
  [`template`],
  [`"score"`],
  [`"score"`, `"parts"`, `"lead-sheet"` or `"blank"`: see #cross-link("/layout/templates.typ", reference: <templates>)[Templates]],
  [`parts`],
  [every part],
  [the #cross-link("/guide/parts.typ", reference: <labels>)[labels] of the players it shows, which appear in score order],
  [`per-player`],
  [`false`],
  [with the `parts` template: a part score of its own for each player in `parts`, or without `parts` for everyone whom no other part score in the list shows],
  [`name`],
  [the players' names, in a part score],
  [what the title block calls it (the `instrument` header field)],
  [`movements`],
  [all],
  [the #cross-link("/guide/movements.typ")[movements] it holds, by handle or number: `["adagio", "3"]`],
  [`transpose`],
  [as the score says],
  [`"concert"` or `"written"`],
  [`info`],
  [],
  [header fields as in `#set info(…)`, in plain text: `info.subtitle = "Study score"`],
  [`style`],
  [],
  [any #cross-link("/reference/style.typ")[style settings], over the score's own: `style.condense.enabled = true`],
)

- A layout with the `score` template is a full score of its players, and follows
  `#set score(…)`. One with the `parts` template is a part score, and follows
  `#set part(…)`. `#set part(@flute1, …)` is for that player's own part score, so
  a layout of `flute1` alone follows it, and a shared one does not.
- The layout's own settings win over those in the files, and `--set` on the
  command line wins over the layout.
- `[layouts.score]` is the full score that `rastrum compile` and the previews show too,
  so settings in it change that one. A layout named after a part, such as
  `[layouts.horn1]` with `template = "parts"` and `parts = ["horn1"]`, is that player's part score.
- With layouts in the list, the files do not choose outputs: `#set layout(template: …)`
  in the main file is an error, and a list of parts in `#set part(@oboe, @horn1, …)`
  says only whom its settings are for.
- The name is also the file's name. It has letters, digits, `-` and `_`.
- A label that no part has, an unknown template or setting, and any other mistake
  in a layout is an error at its line of `rastrum.toml`, on the command line and in editors.

== Part scores of several players
<part-scores-of-several-players>
Players who read from the same stand, such as two flutes or a percussion
section, share a layout with the `parts` template. Each has their own staff,
with their name before it:

#example(file: "parts/flute1.ras", ```rastrum
#part(flute1, name: "Flute 1", short: "Fl. 1")[ c'4 d e | f2. | #cue(@oboe)[R*2] | g4 f e |. ]
```)

#example(file: "parts/flute2.ras", ```rastrum
#part(flute2, name: "Flute 2", short: "Fl. 2")[ a4 b c | d2. | R*2 | e4 d c |. ]
```)

#example(file: "parts/oboe.ras", ```rastrum
#part(oboe, name: "Oboe", short: "Ob.")[ R*2 | f'4 e d | c2. | R |. ]
```)

```toml
[layouts.flutes]
template = "parts"
parts = ["flute1", "flute2"]
name = "Flutes 1–2"
```

#example(page: true, layout: (template: "parts", parts: ("flute1", "flute2"), name: "Flutes 1–2"), ```rastrum
// score.ras
#set info(title: [Shared stand])
#meter(3/4)
#include "parts/flute1.ras"
#include "parts/flute2.ras"
#include "parts/oboe.ras"
```)

- A layout's #cross-link("/guide/cues.typ")[cues] read the whole project, so the flutes cue the
  oboe here although the oboe is not in the layout.
- A `per-player` layout without `parts` skips the players who share a part score. To write
  one of their own as well, give the player a layout too:
  `[layouts.flute1]` with `template = "parts"` and `parts = ["flute1"]`.
- To put the players on one staff, #cross-link("/layout/condensing.typ")[condensed] as in a full
  score, add `style.condense.enabled = true`.
- In a work with movements, a movement in which none of the players has a part is
  #emph[tacet].

A single file that belongs to no project can be engraved with the same template:
`rastrum compile duet.ras --template parts`; see
#cross-link("/layout/templates.typ")[Templates and layout].

= Hiding a part
<hiding-a-part>
`#show @label: none` leaves a part's staff out of an output and keeps its music
for cues, as `#show element: none` hides an element in Typst. To choose the
players of an output, write a #link(<layouts>)[layout] instead; this rule is for a
part that should not show in the outputs you get by default:

#example(page: true, part: "flute1", ```rastrum
#set info(title: [Playing to a tape])
#meter(3/4)
#include "parts/flute1.ras"
#include "parts/oboe.ras"
#show part: it => { show @oboe: none; it }
```)

Here the oboe is in the full score and in the flute's cues, and gets no part
score.

- A hidden part gets no staff and no part score. Only cues read it, so
  nothing else in it is drawn: its own cues, lyrics and texts are left out with
  it. `rastrum check` still checks its music.
- A full score leaves cues out, so a part hidden
  from every output while a full score is engraved shows nowhere, and Rastrum
  warns (#cross-link("/reference/diagnostics/warnings.typ", reference: <w0019>)[W0019]).
- Like any rule, it applies to the block it is written in: the whole file, a
  #cross-link("/guide/movements.typ")[movement], or one output, `#show score: it => { show @oboe: none; it }`.
- An output that names the part always shows that player: `--part oboe`,
  `part: "oboe"`, or a layout with `oboe` among its `parts`.
- The label must name a part. A rule written in music, a transform other than
  `none`, and a file whose every part is hidden are errors.
- In a work with movements, a movement where only hidden parts play is tacet in
  the part score, and left out of the full score.

= Score-only and part-only marks
<score-only-and-part-only-marks>
`#only(in: parts)[…]` keeps commands in the part scores and drops them from the
full score; `#only(in: score)[…]` does the opposite. Use it for line breaks and
page-turn notes in parts, or marks that only make sense in the score:

#example(part: "trumpet", page: true, ```rastrum
#meter(4/4)
#part(trumpet)[ c4 d e f | g1 #only(in: parts)[break] | e4 d c d | c1 |. ]
```)

Only commands may go inside, never notes or rests, so the score and the parts
always have the same bars.

= On the command line
<on-the-command-line>
```sh
rastrum build score.ras                     # full score + every part score
rastrum build score.ras -o out/score.pdf    # out/score.pdf + out/score.parts/
rastrum compile score.ras --part horn1      # one part score
rastrum parts score.ras                     # every part score, into score.parts/
rastrum parts score.ras --part oboe --part horn1 -o parts/
rastrum compile score.ras --only oboe --only horn1   # a full score of two parts
rastrum compile --layout flutes             # one layout of the project
rastrum build --layout flutes               # the same, into the project's output folder
```

= In Typst
<in-typst>
`part:` engraves a part score, and `part-scores` typesets every part score of a
project in one document, each starting on a new page with its own title block
and page numbers:

```typst
#import "@local/rastrum:0.2.0": score, part-scores, part-labels

#score(read("score.ras"), loader: path => read(path), part: "horn1")

#part-scores(read("score.ras"), loader: path => read(path), paper: "a4")
#part-labels(read("score.ras"), loader: path => read(path))   // ("oboe", "horn1", …)
#score(read("score.ras"), loader: path => read(path), layout: toml("rastrum.toml").layouts.flutes)
```

`layout:` takes one of the project's #link(<layouts>)[layouts] as Typst reads it from
`rastrum.toml`, or a dictionary with the same keys.

`parts: ("oboe", "horn1")` is different: it engraves a smaller full score of just
those parts, without the part settings or cues.

= Multi-bar rests
<multi-bar-rests>
```rastrum
#set rests(multi-rests: on)
#meter(4/4)
#part(trumpet)[ c4 d e f | R*12 | g1 ]
```

`rests.multi-rests` is `auto` by default. Auto turns multi-bar rests on for
single-part scores and part scores, and off in full scores. Bars with a cue
in them and `#partial` pickup bars are never folded into a multi-bar rest. Any bar whose rest fills it counts as an
empty bar, whether it was written `R` or as a rest of the bar's length such as
`r1` in 4/4 (see #cross-link("/guide/notes.typ", reference: <rests>)[Rests]).

The number stands `rests.number-gap` above the staff, 0.6 staff spaces by default.

== Old-style rests
<old-style-rests>
Older editions write a few bars of rest with the traditional symbols instead of
the H-bar: a longa rest for four bars, a breve rest for two and a whole rest for
one, longest first, adding up to the number above the staff.
`rests.multi-rest-style` chooses them:

```rastrum
#set rests(multi-rests: on, multi-rest-style: "old-style")
#meter(4/4)
#part(trumpet)[
  c4 d e f | R*2 | g1 | R*3 | g1 | R*4 | g1 | R*5 | g1 | R*6 | g1 |
  R*7 | g1 | R*8 | g1 | R*9 | g1 | R*10 | c1 |.
]
```

As Gould advises (#emph[Behind Bars], p. 564), a rest of more than nine bars is
still an H-bar. `rests.old-style-limit` moves that limit: with `2`, only two bars of
rest get a symbol, as in many editions.

```rastrum
#set rests(multi-rests: on, multi-rest-style: "old-style", old-style-limit: 2)
#meter(4/4)
#part(trumpet)[ c4 d e f | R*2 | g1 | R*5 | c1 |. ]
```

The symbols hang from the lines in the middle of the staff, so staves of one, two
or four lines, such as percussion on a single line, and tab staves keep the
H-bar. Gould finds the H-bar simplest to read, and it is the default.

To set the style for the part scores only, use
`#set part(rests: (multi-rest-style: "old-style"))`.
