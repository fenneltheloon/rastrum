# Full score and part scores

One project gives both the full score and a part score for every player. Part
scores are per player, not per instrument: a player who doubles gets one part
score with all their instruments (see [Players and doublings](../guide/doublings.md)). You
write each part once, and Rastrum builds every output from the same files:

```sh
rastrum build score.ras        # score.pdf and score.parts/<label>.pdf for every part
```

Part scores are engraved:

- at written pitch, unless the score uses `#transpose(concert)`
- uncondensed
- with consecutive empty bars combined into multi-bar rests
- with the part's [cues](../guide/cues.md)

Everything else comes from the main file, so a house style applies to the parts
too. In a work with [movements](../guide/movements.md), a part score runs
through every movement, each under its heading, and prints *tacet* for a
movement the player sits out. Each part score is named after its [label](../guide/parts.md#labels):
`#part(horn1, name: "Horn 1")[ … ]` becomes `score.parts/horn1.pdf`.

## Settings per output

Two optional top-level blocks change one kind of output. They hold what the top
level of a file holds, apart from music: `#set info(…)` and other set and show rules, and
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

`#parts(@oboe, @horn1, @horn2)[ … ]` applies its settings to those parts
and limits the part scores to them. With no such block anywhere, every part
gets a part score. These blocks take only references to parts, and every
reference must name a part:

```rastrum,fail
#part(oboe)[ c1 ]
#parts(@oboe, @hron)[ #set page(paper: "a5") ]
```

## Part scores of several players

Sometimes several players read from one part: two flutes sharing a stand, the
horns in a band book, a percussion section. `#parts` with a new label, rather
than a reference, declares such a part score, and `of:` lists its players:

```rastrum,part=flutes,page
#set info(title: [Shared stand])
#time(3/4)
#parts(flutes, of: (@flute1, @flute2), name: "Flutes 1–2")
#part(flute1, name: "Flute 1", short: "Fl. 1")[ c'4 d e | f2. | R*2 | g4 f e | d2. |. ]
#part(flute2, name: "Flute 2", short: "Fl. 2")[ a4 b c | d2. | R*2 | e4 d c | b2. |. ]
#part(oboe)[ e4 f g | a2. | b4 a g | f2. | e2. | d2. |. ]
```

- The part score is named after its label, like any other: `flutes.pdf`,
  `--part flutes`, `part: "flutes"` in Typst.
- Each player gets their own staff, in score order. Add
  `#set condense(enabled: on)` in its brackets to put them on one staff,
  [condensed](condensing.md) as in a full score:
  `#parts(flutes, of: (@flute1, @flute2))[ #set condense(enabled: on) ]`.
- `name:` is printed in the title block, where a single player's part score
  shows its `#set info(instrument: […])` header field.
- The brackets are optional. They hold settings for this part score, as
  `#parts(@label)[ … ]` does for one player's, and go on top of `#parts[ … ]`.
- The players no longer get part scores of their own, since they read from the
  shared one. A player named in a `#parts(@label)[ … ]` block still gets one.
- In a work with [movements](../guide/movements.md), it is declared at the top
  level, outside the movements. A movement where none of its players play
  prints *tacet*; one where only some play shows only their staves.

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
```

## In Typst

`part:` engraves a part score, and `part-scores` typesets every part score of a
project in one document, each starting on a new page with its own title block
and page numbers:

```typst
#import "@local/rastrum:0.1.0": score, part-scores, part-labels

#score(read("score.ras"), loader: path => read(path), part: "horn1")

#part-scores(read("score.ras"), loader: path => read(path), paper: "a4")
#part-labels(read("score.ras"), loader: path => read(path))   // ("oboe", "horn1", "flutes", …)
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
in them are never folded into a multi-bar rest.
