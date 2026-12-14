# The style system

Every engraving decision Rastrum makes is controlled by a named **style
setting**: staff line thickness, beam slope, slur shape, dynamics placement,
bracket rules, page size, fonts and more. Settings are grouped (`beams`,
`slurs`, `page`, …), and each has a type, a default and a description. The
[style reference](../reference/style.md) lists them all. That list is
generated from the engraver's source, so it is always complete.

## Three ways to set them

**In the score**, with a [set rule](rules.md) that names the group and gives
its settings:

```rastrum
#set beams(thickness: 0.6)
#set bar-numbers(show: all, enclosure: box)
#set text(font: "Libertinus Serif")
#part(flute)[ c8 d e f g a b c | c1 ]
```

Values are numbers, `true`/`false`, quoted strings, bare words (`all`,
`circle`), lengths (`12mm`) or lists (`[strings, voice]`). Elsewhere, outside
the score, a setting is named `group.setting`: `beams.thickness`.

**On the command line**, with `--set` (repeatable):

```sh
rastrum compile score.ras --set beams.thickness=0.6 --set bar-numbers.show=all
```

**From Typst**, with the `style:` argument. It takes dotted keys or nested
dictionaries:

```typst
#score(read("score.ras"), style: ("beams.thickness": 0.6, bar-numbers: (show: "all")))
```

## Layering

Settings are applied in this order, each layer overriding the one before:

1. the built-in defaults
2. the score's set rules, in order (including ones from included files)
3. the host's overrides: `--set` and the dedicated command-line flags, or Typst's `style:`

A house style can therefore live in its own file of set rules, included at
the top of every score, while one engraving can still be tweaked from the
outside:

```text
#include "house.ras"
```

Before set rules, settings were written in `#style[ … ]` blocks. Such a block
is now an error that shows the set rules to write instead.

## Mistakes

In a set rule, an unknown setting is an error that suggests the closest
valid one. A value a setting does not accept produces a warning, and the
setting keeps its default; the rest of the style still applies:

```rastrum
#set accidentals(duration: baroque)
#part(flute)[ c8 d e f g a b c ]
```

From the outside (`--set`, Typst's `style:`), an unknown key is a warning too.

## Units

Distances are in **staff spaces** (the distance between two staff lines)
unless a setting says otherwise. Music then keeps its proportions at any
staff size. Page settings take lengths with units (`mm`, `cm`, `in`, `pt`).
Text sizes are in staff spaces, except the title-block sizes, which are in points.

## Listing settings

```sh
rastrum style            # every setting, grouped, with defaults
rastrum style slur       # search
rastrum style --json     # machine-readable
```
