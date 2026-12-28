#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "The style system")

Every decision Rastrum makes is controlled by a named #strong[setting]: the page
size, how long an accidental lasts, how thick a beam is, and nearly three
hundred more. Each has a type, a default and a description. The #cross-link("/reference/style.typ")[style
reference] lists them all; that list is generated from
the engraver's source, so it is always complete.

= Three kinds of setting
<three-kinds-of-setting>
As in Dorico, every setting is one of three kinds, and each kind has its own
set rule:

#table(
  columns: 3,
  table.header([Kind], [What it decides], [Examples]),
  [`#set layout(…)`],
  [one output: its template, page, staff size, which staves and names it shows, how bars are spaced and broken into systems],
  [paper, margins, bar-number frequency, multi-bar rests, condensing],
  [`#set notation(…)`],
  [what the music says and the conventions it follows],
  [how long accidentals last, beam grouping, tuplet brackets, cue contents],
  [`#set engraving(…)`],
  [how it is drawn: the house style],
  [line thicknesses, slur shapes, distances, fonts and text sizes],
)

Within a kind, settings are grouped by what they are about (`beams`, `page`,
`bar-numbers`, …). A set rule names each group with its settings in a
dictionary:

```rastrum
#set layout(page: (paper: "a5"), bar-numbers: (show: all))
#set notation(beams: (auto: true), accidentals: (duration: "modernist"))
#set engraving(beams: (thickness: 0.6), bar-numbers: (enclosure: box), text: (font: "Noto Sans"))
#part(flute)[ c8 d e f g f e d | c#1 | c8 d e f g f e d |. ]
```

A group can hold settings of more than one kind. How often bar numbers appear
is layout; how they look is engraving. Writing a setting under the wrong kind
is an error that says where it belongs:

#example(fail: true, ```rastrum
#set notation(beams: (thickness: 0.6))
#part(flute)[ c8 d e f g a b c ]
```)

`rastrum style layout`, `rastrum style notation` and `rastrum style engraving`
list the settings of each kind.

= The short form
<the-short-form>
`#set group(setting: value)` sets one group's settings, whatever their kind.
It is the same setting written another way, not a second system:

```text
#set engraving(beams: (thickness: 0.6))   // the full form
#set beams(thickness: 0.6)                // the short form: the same setting
```

Both set `beams.thickness`, the setting's name everywhere else (`--set`,
Typst's `style:`, the reference). Later rules win whichever form they use. The
short form suits a quick change in one score; the full form says what kind of
setting each one is, which suits house-style files. Elements with settings of
their own take both forms too: `#set mark(enclosure: circle)` is
`#set engraving(mark: (enclosure: circle))`, and `#set page(paper: "a5")` is
`#set layout(page: (paper: "a5"))`. Only the #cross-link("/guide/header.typ")[header fields],
`#set info(…)`, have no full form.

Outside the score, `--set` and Typst's `style:` take the same settings by
name, `beams.thickness`, or under their kind, `engraving.beams.thickness` or
`(engraving: (beams: (thickness: 0.6)))`.

Values are numbers, `true`/`false`, quoted strings, bare words (`all`,
`circle`), lengths (`12mm`) or lists (`[strings, voice]`).

= Where each kind applies
<where-each-kind-applies>
Every setting can go at the top of a file, in a #cross-link("/guide/movements.typ")[movement],
or for #cross-link("/layout/parts.typ", reference: <settings-per-output>)[one output], in `#set score(…)` and
`#set part(…)`. Each kind has a natural place, as in Dorico, where layout options
belong to a layout and notation options to a flow:

- #strong[layout] settings usually differ between the full score and the parts, so
  they often go in `#set score(…)` and `#set part(…)`;
- #strong[notation] settings belong to the music, so they go at the top of the file
  or in a movement;
- #strong[engraving] settings are the house style, usually a file of rules
  included at the top of every score.

= Other ways to set them
<other-ways-to-set-them>
#strong[On the command line], with `--set` (repeatable), by the setting's name:

```sh
rastrum compile score.ras --set beams.thickness=0.6 --set bar-numbers.show=all
```

#strong[From Typst], with the `style:` argument. It takes dotted keys or nested
dictionaries:

```typst
#score(read("score.ras"), style: ("beams.thickness": 0.6, bar-numbers: (show: "all")))
```

= Layering
<layering>
Settings are applied in this order, each layer overriding the one before:

+ the built-in defaults
+ the score's set rules, in order (including ones from included files)
+ the host's overrides: `--set` and the dedicated command-line flags, or Typst's `style:`

A house style can therefore live in its own file of set rules, included at
the top of every score, while one engraving can still be tweaked from the
outside:

```text
#include "house.ras"
```

Before set rules, settings were written in `#style[ … ]` blocks. Such a block
is now an error that shows the set rules to write instead.

= Mistakes
<mistakes>
In a set rule, an unknown setting is an error that suggests the closest
valid one. A value a setting does not accept produces a warning, and the
setting keeps its default; the rest of the style still applies:

```rastrum
#set accidentals(duration: baroque)
#part(flute)[ c8 d e f g a b c ]
```

From the outside (`--set`, Typst's `style:`), an unknown key is a warning too.

= Units
<units>
Distances are in #strong[staff spaces] (the distance between two staff lines)
unless a setting says otherwise. Music then keeps its proportions at any
staff size. Page settings take lengths with units (`mm`, `cm`, `in`, `pt`).
Text sizes are in staff spaces, except the title-block sizes, which are in points.

= Listing settings
<listing-settings>
```sh
rastrum style            # every setting, grouped, with defaults
rastrum style engraving  # the engraving settings (or layout, notation)
rastrum style slur       # search
rastrum style --json     # machine-readable
```
