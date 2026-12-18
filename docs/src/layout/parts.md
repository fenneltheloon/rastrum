# Full score and part scores

One project gives both the full score and a part score for every player. Part
scores are per player, not per instrument: a player who doubles gets one part
score with all their instruments (see [Players and doublings](../guide/doublings.md)),
and several players can share one (see
[Part scores of several players](#part-scores-of-several-players)). You
write each part once, and Rastrum builds every output from the same files:

```sh
rastrum build score.ras        # score.pdf and score.parts/<label>.pdf for every part
```

Part scores are engraved:

- at written pitch, unless the score uses `#transpose(concert)`
- uncondensed
- with consecutive empty bars combined into multi-bar rests
- with the part's [cues](../guide/cues.md)

- without instrument names before the systems: the part's name is at the top
  of the page instead (see [the part layout](#the-part-layout))

Everything else comes from the main file, so a house style applies to the parts
too. In a work with [movements](../guide/movements.md), a part score runs
through every movement, each under its heading, and prints *tacet* for a
movement the player sits out. Each part score is named after its [label](../guide/parts.md#labels):
`#part(horn1, name: "Horn 1")[ … ]` becomes `score.parts/horn1.pdf`.

## The part layout

A part score's pages are laid out as in Dorico's part layouts:

- On the first page, the part's name is at the top left, in a frame, level with
  the title. The composer and the other credits are under the title as in the
  full score, and the copyright line at the foot.
- The systems have no instrument names before them: the reader knows which
  part they hold.
- On every later page, a small running header in the middle of the top margin
  gives the part's name and the title, and the page number is in the outer top
  corner: on the right of a right-hand page and on the left of a left-hand one.

```rastrum,page,part=violin
#set info(title: [Perpetuum], composer: [A. Composer], copyright: [© 2026 A. Composer])
#set page(paper: "a6")
#time(4/4)
#part(violin, name: "Violin I")[
  c'4 d e f | g a b c | d c b a | g f e d | c d e f | g a b c |
  d c b a | g f e d | c d e f | g a b c | d c b a | g f e d | c1 |.
]
#part(cello)[ R*12 | c1 |. ]
```

The music above takes two pages, so it starts on a left-hand page: page 2 faces
page 1 on the stand, and there is no page turn. With an odd number of pages the
music starts on a right-hand page, as a book does. See [facing pages and
binding](pages.md#facing-pages-and-binding) for the rules, for title pages and
for printing a part as a booklet.

The part's name is the `instrument` header field, which a part score fills in
with the part's `name` when the file does not give one. A part score that
several players share keeps the names before their staves, to tell them apart,
and puts their names together at the top, unless the file names it:
`#set info(instrument: [Flutes 1–2])`.

| Setting | Effect |
|---|---|
| `#parts[ #set names(show: full) ]` | instrument names before the systems after all |
| `#score[ #show names: none ]` | no instrument names before the full score's systems |
| `#set page(part-name-border: false)` | the part's name without its frame |
| `#set page(running-header: off)` | no running header; `on` gives the full score one too |
| `#set page(number-position: bottom)` | page numbers at the foot of the page, centred |
| `#show part-name: set text(weight: "bold")` | the part's name in bold (the element is `part-name`) |
| `#show running-header: set text(style: "normal")` | the running header upright (it is italic by default) |

## Settings per output

Two optional top-level blocks change one kind of output. They hold what the top
level of a file holds, apart from music: header fields, `#set …()`, and
top-level commands such as `#transpose(concert)`.

```rastrum,no-render
#set info(title: [Chorale])
#include "house.ras"
#include "parts/winds.ras"
#include "parts/strings.ras"

#score[                         // the full score only
  #transpose(concert)
  #set page(paper: "a3") #set bar-numbers(show: all)
]

#parts[                         // every part score
  #set page(paper: "a4", staff-space: 1.75mm)
]

#parts(@horn1)[            // one part score, on top of the block above
  #set info(subtitle: [Horn in F 1])
  #set page(paper: "letter")
]
```

Settings stack from general to specific:

1. the main file (and what it includes)
2. `#score[ … ]`, or for part scores `#parts[ … ]`
3. `#parts(@label)[ … ]`
4. `--set` on the command line, or `style:` in Typst

Which of them applies depends on the output's template: `#score[ … ]` for the
score template, `#parts[ … ]` for the parts template. A file can choose its own
template with `#set layout(template: …)`; see [templates and
layout](templates.md).

`#parts(@oboe, @horn1, @horn2)[ … ]` applies its settings to those parts
and limits the part scores to them. With no such block anywhere, every part
gets a part score. These blocks take only references to parts, and every
reference must name a part:

```rastrum,fail
#part(oboe)[ c1 ]
#parts(@oboe, @hron)[ #set page(paper: "a5") ]
```

## Part scores of several players

A part score is not a different kind of file. The full score is the file that
holds every part, engraved with the *score* template. A part score for one
player is that player's part with the *parts* template. A part score that
several players read from, such as two flutes on one stand or a book of horn
parts, is just a file that holds or `#include`s their parts, engraved with the
parts template:

```rastrum,file=parts/flute1.ras
#part(flute1, name: "Flute 1", short: "Fl. 1")[ c'4 d e | f2. | R*2 | g4 f e | d2. |. ]
```

```rastrum,file=parts/flute2.ras
#part(flute2, name: "Flute 2", short: "Fl. 2")[ a4 b c | d2. | R*2 | e4 d c | b2. |. ]
```

```rastrum,page
// flutes.ras
#set layout(template: "parts")
#set info(title: [Shared stand], instrument: [Flutes 1–2])
#time(3/4)
#include "parts/flute1.ras"
#include "parts/flute2.ras"
```

```sh
rastrum compile flutes.ras      # flutes.pdf, a part score
```

`#set layout(template: "parts")` makes the file a part score wherever it is
engraved. Without it, `rastrum compile flutes.ras --template parts` (or
`template: "parts"` in Typst) does the same; see [templates and
layout](templates.md).

The parts template engraves at written pitch, uncondensed, with multi-bar
rests and the file's `#parts[ … ]` settings, the same as a single player's
part score. Each player gets their own staff. To put them on one staff,
[condensed](condensing.md) as in a full score, turn condensing on in the
file's `#parts[ … ]` block: `#parts[ #set condense(enabled: on) ]`.
The project keeps no list of shared part scores: the files are the list.

### Parts that are only there to be cued

[Cues](../guide/cues.md) read the parts of the file being engraved, so a shared
part score includes every part it cues. `#show @label: none` keeps a part's
music, for cues, and leaves out its staff, as `#show element: none` hides an
element in Typst:

```rastrum,file=parts/oboe.ras
#part(oboe, name: "Oboe", short: "Ob.")[ R*2 | f'4 e d | c2. | R |. ]
```

```rastrum,file=parts/flute1.ras
#part(flute1, name: "Flute 1", short: "Fl. 1")[ c'4 d e | f2. | #cue(@oboe)[R*2] | g4 f e |. ]
```

```rastrum,page
// flutes.ras
#set layout(template: "parts")
#set info(title: [Shared stand], instrument: [Flute 1])
#time(3/4)
#include "parts/flute1.ras"
#include "parts/oboe.ras"
#show @oboe: none
```

- A hidden part gets no staff and no part score. Only cues read it, so
  nothing else in it is drawn: its own cues, lyrics and texts are left out with
  it. `rastrum check` still checks its music.
- Hiding is for part scores. A full score leaves cues out, so a part hidden
  from every output while a full score is engraved shows nowhere, and Rastrum
  warns ([W0019](../reference/diagnostics.md#w0019)). Set `template: "parts"`
  as above, engrave the parts with `rastrum parts` or `--part`, or hide the part
  from one output only with `#score[ … ]` or `#parts[ … ]`.
- Like any rule, it applies to the block it is written in: the whole file, a
  [movement](../guide/movements.md), or one output, `#score[ #show @oboe: none ]`.
  `#parts[ #show @oboe: none ]` hides it from every part score, and from the
  list of part scores.
- A part score asked for by name, `--part oboe` or `part: "oboe"`, always shows
  that player.
- The label must name a part. A rule written in music, a transform other than
  `none`, and a file whose every part is hidden are errors.
- In a work with movements, a movement where only hidden parts play is tacet in
  the part score, and left out of the full score.

## Score-only and part-only marks

`#only(in: parts)[…]` keeps commands in the part scores and drops them from the
full score; `#only(in: score)[…]` does the opposite. Use it for line breaks and
page-turn notes in parts, or marks that only make sense in the score:

```rastrum,part=trumpet,page
#time(4/4)
#part(trumpet)[ c4 d e f | g1 #only(in: parts)[break] | e4 d c d | c1 |. ]
```

Only commands may go inside, never notes or rests, so the score and the parts
always have the same bars.

## On the command line

```sh
rastrum build score.ras                     # full score + every part score
rastrum build score.ras -o out/score.pdf    # out/score.pdf + out/score.parts/
rastrum compile score.ras --part horn1      # one part score
rastrum parts score.ras                     # every part score, into score.parts/
rastrum parts score.ras --part oboe --part horn1 -o parts/
rastrum compile score.ras --only oboe --only horn1   # a full score of two parts
rastrum compile flutes.ras --template parts # a file of parts, as one part score
```

## In Typst

`part:` engraves a part score, and `part-scores` typesets every part score of a
project in one document, each starting on a new page with its own title block
and page numbers:

```typst
#import "@local/rastrum:0.1.0": score, part-scores, part-labels

#score(read("score.ras"), loader: path => read(path), part: "horn1")

#part-scores(read("score.ras"), loader: path => read(path), paper: "a4")
#part-labels(read("score.ras"), loader: path => read(path))   // ("oboe", "horn1", …)
#score(read("flutes.ras"), loader: path => read(path), template: "parts")
```

`parts: ("oboe", "horn1")` is different: it engraves a smaller full score of just
those parts, without the part settings or cues.

## Multi-bar rests

```rastrum
#set rests(multi-rests: on)
#time(4/4)
#part(trumpet)[ c4 d e f | R*12 | g1 ]
```

`rests.multi-rests` is `auto` by default. Auto turns multi-bar rests on for
single-part scores and part scores, and off in full scores. Bars with a cue
in them are never folded into a multi-bar rest. Any bar whose rest fills it counts as an
empty bar, whether it was written `R` or as a rest of the bar's length such as
`r1` in 4/4 (see [Rests](../guide/notes.md#rests)).
