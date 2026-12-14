# Set and show rules

Rastrum styles a score the way Typst styles a document. A **set rule**
changes the settings of an element, and a **show rule** changes how an
element is shown:

```rastrum,page
#set info(title: [Sonatina _in G_], composer: "A. Composer", copyright: "© 2026")
#set page(paper: "a5", margin: (x: 12mm, y: 15mm))
#set tempo(weight: "regular", style: "italic")
#set rehearsal(enclosure: none)
#show rehearsal: box.with(stroke: 0.6pt, inset: 2pt, radius: 2pt)
#show "pizz.": smallcaps
#part(violin)[
  #tempo(4=96)[Allegretto] g4_"pizz." a b c | #mark d1 |
  e4^"arco" d c b | #mark a1 |.
]
```

## Set rules

`#set element(setting: value, …)` takes the settings by name. What an
element takes depends on what it is:

- **Text elements** are typeset by Typst: titles, tempo marks, staff text,
  lyrics, bar numbers and the rest of the [element list](#elements). They take
  Typst's [`text()`](https://typst.app/docs/reference/text/text/) arguments
  (`size`, `weight`, `style`, `font`, `fill`, `tracking`, …), as Typst values:
  `fill: red`, `size: 1.2em`, `font: "Libertinus Serif"`. Some also take
  engraving settings of their own: `#set rehearsal(enclosure: circle)`,
  `#set bar-numbers(show: all)`, `#set lyrics(distance: 3)`.
- **Engraved elements** are drawn by the engraver: beams, slurs, notes,
  dynamics, barlines and every other [style group](../reference/style.md).
  They take that group's settings: `#set beams(thickness: 0.6)` is the same as
  `#style[ beams.thickness: 0.6 ]`.
- **`page`** takes Typst's page arguments, `paper`, `width`, `height`,
  `flipped`, `margin` (one length, or a dictionary of `top`, `bottom`, `left`,
  `right`, `x`, `y` and `rest`) and `numbering` (`none` hides the page
  numbers), and Rastrum's own `page` settings, such as `staff-space`,
  `system-gap` and `title-block`. See [pages](pages.md).
- **`info`** takes the [header fields](../guide/header.md): `title`,
  `subtitle`, `composer`, `copyright`, …. A value in brackets is Typst markup,
  `title: [*Bold* and _emphasis_]`; a value in quotes is plain text, shown
  as it is written.
- **`instrument`**, in a player's music, changes the instrument: see
  [doubling](../guide/doublings.md).

A setting written as an argument of one command still wins over set rules,
as in Typst: `#markup(fill: red)[…]` is red whatever `#set markup(…)` says.

## Show rules

`#show selector: transform` changes how text is shown. The selector is:

- a text element: `#show tempo: upper`, `#show title: set text(fill: navy)`;
- a piece of text or a regex, in any text: `#show "pizz.": smallcaps`,
  `#show regex("\d+"): set text(red)`;
- a Typst element inside text, such as `strong` or `emph`;
- nothing, for every text: `#show: set text(tracking: 0.02em)`.

The transform is any Typst code that a Typst show rule takes: a function
(`upper`, `it => [(#it)]`, `box.with(stroke: 1pt)`), a set rule
(`set text(blue)`) or content. It runs to the end of its line, so write the
music on the next line. Typst evaluates it on every text it selects, so it may
use anything in Typst's standard library; in the [Typst
package](../integration/typst.md) the `scope:` argument adds your own
functions.

Show rules change text only. The engraver places each text before Typst sets
it, so a show rule that makes a text much wider or taller than it was (a
bigger size, a long replacement) can crowd its neighbours. Prefer the size
settings of the [text style](text.md) for size.

## Where rules apply

As in Typst, a rule applies to what follows it within its block:

- at the top of a file, to the whole score;
- in a [movement](../guide/movements.md), to that movement;
- in `#score[ … ]` or `#parts[ … ]`, to [that output](parts.md);
- in music, from where it is written to the end of the block it is in: the
  part, the staff, one voice of `#voices`, `#global[ … ]`.

```rastrum
#part(violin)[
  g4^"dolce" a b c |
  #set markup(style: "italic", fill: blue)
  d4^"espr." c b a | #voices[ #show markup: upper
    g2^"div." a ][ d2 e ] | g1^"unis." |.
]
```

Rules at the top of a file, a movement or an output block apply to the whole
of it, wherever they are written. Rules in music cover staff and system text,
tempo and rehearsal marks from where they are written. The part's other texts,
its name, lyrics, chord symbols, ottava and cue labels, follow the rules
written before its first note.

Engraving settings, `page` and `info` apply to the whole score or movement,
so they are set outside music; in music they are an error that shows where
to write them.

## Default rules

Rastrum's own defaults are rules too, applied before the score's. Override
any of them with a rule of your own:

| Rule | |
|---|---|
| `#set tempo(weight: "bold")` | tempo text is bold |
| `#set rehearsal(weight: "bold")` | rehearsal marks are bold |
| `#set volta(weight: "bold")` | volta labels are bold |
| `#set ottava(style: "italic")` | *8va* |
| `#set tacet(style: "italic")` | *tacet* |
| `#set movement-heading(weight: "bold")` | movement headings are bold |
| `#set title(weight: "bold")` | the title is bold |
| `#set lyricist(style: "italic")`, `#set poet(style: "italic")` | the lyricist and poet are italic |
| `#set dedication(style: "italic")` | the dedication is italic |

Bar numbers are italic by their style setting, `#set bar-numbers(style: normal)`.
Everything else, staff text included, is upright and regular unless a rule
says otherwise.

## Elements

{{#rastrum elements}}
