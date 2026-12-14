# The style system

Every engraving decision Rastrum makes is controlled by a named **style
setting**: staff line thickness, beam slope, slur shape, dynamics placement,
bracket rules, page size, fonts and more. Settings are grouped (`beams`,
`slurs`, `page`, …), and each has a type, a default and a description. The
[style reference](../reference/style.md) lists them all. That list is
generated from the engraver's source, so it is always complete.

## Three ways to set them

**In the score**, with a [set rule](rules.md) for the group:

```rastrum
#set beams(thickness: 0.6)
#set bar-numbers(show: all, enclosure: box)
#part(flute)[ c8 d e f g a b c | c1 ]
```

or with a `#style[ … ]` block, which holds any number of settings:

```rastrum
#style[
  beams.thickness: 0.6
  bar-numbers: (show: all, enclosure: box)
  text.font: "Libertinus Serif"
]
#part(flute)[ c8 d e f g a b c | c1 ]
```

Keys are written `group.setting`. A group can also be written as a Typst
dictionary, `group: (setting: value, …)`. Settings are separated by newlines,
`,` or `;`. Values are numbers, `true`/`false`,
quoted strings, bare words (`all`, `a4`), lengths (`12mm`) or lists
(`[strings, voice]`).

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
2. the score's `#style` blocks, in order (including ones from included files)
3. the host's overrides: `--set` and the dedicated command-line flags, or Typst's `style:`

A house style can therefore live in its own file and be included from every
score, while one engraving can still be tweaked from the outside:

```text
#style[ #include "house.style" ]
```

## Mistakes

An unknown key or a value of the wrong type produces a warning that suggests
the closest valid key. The rest of the style still applies:

```rastrum
#style[ beams.thicknes: 0.6 ]
#part(flute)[ c8 d e f g a b c ]
```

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
