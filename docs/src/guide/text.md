# Staff and system text

Text written against the music comes in two kinds:

- **Staff text** belongs to one staff: *dolce*, *pizz.*, *sul tasto*. It is
  set in italics next to the staff.
- **System text** belongs to the whole system: *Fine*, *D.C. al Coda*,
  *rit.*. It is printed once, above the top staff of each system (or below
  the bottom one), and in every part score.

Either kind is **Typst markup**: Typst sets the text, so `*strong*`,
`_emphasis_`, `#underline[…]`, `#smallcaps[…]`, symbols and any font you have
work as they do in a Typst document.

## The shorthand

Write the text in quotes right after its note, with a prefix that says where
it goes. Like an attached dynamic (`c4-f`), it touches the note, with no space:

| Write | Placement |
|---|---|
| `c4^"dolce"` | above |
| `c4_"pizz."` | below |
| `c4-"cantabile"` | automatic |

```rastrum
#part(<violin>)[ c4^"dolce" d e_"pizz." f | g-"cantabile" a b c | d1^"molto *espressivo*" ]
```

**Automatic** placement puts staff text above the staff, except in the lower
voice of a staff with two or more voices, whose text goes below. System text
goes above.

A note can carry several texts, and articulations before them:
`c4^"dolce"_"pizz."`, `c4>^"marc."`. Texts at the same note stack outwards
in the order they are written. A text
that would run into an earlier one moves out a row, so long texts on nearby
notes don't collide.

The prefixes differ from the articulation shorthands by what follows them: a
`^` or `_` is text only before a quote or `#markup`. So `c4^` is a marcato,
`c4_` a tenuto, `c4^"…"` and `c4_"…"` are text, and `c4^^"…"` is a marcato
with text above. Text separated from its note (`c4 ^"dolce"`) is an error
that shows the attached spelling.

## Staff text or system text

Where the text is written decides its kind:

- In a part (`#part[ … ]`, `#staff[ … ]`, `#voice[ … ]`) it is **staff text**.
- In `#global[ … ]`, the timeline shared by every part, it is **system text**.
  Move through time there with spacers and attach the text to them
(`s1*2_"attacca"` is at the start of the two bars):

```rastrum
#global[ s1^"Allegro *con brio*" s1*2_"attacca" s1^"Fine" ]
#part(<violin>)[ c4 d e f | g a b c | d e f g | a1 ]
#part(<cello>)[ c,4 d e f | g a b c | d e f g | a1 ]
```

System text is upright, in `text.tempo-size`, and bold when
`marks.tempo-bold` is on (as it is by default). `system: true` turns a
`#markup` in a part into system text, placed at its note.

## Typst markup

Inside the quotes or brackets everything is Typst markup:

| Write | Result |
|---|---|
| `^"*sub.* #p"` | **sub.** and a piano dynamic (see below) |
| `^"poco _a_ poco"` | the *a* upright: emphasis toggles italics in italic text |
| `^"#smallcaps[Solo]"` | small capitals |
| `^"#text(fill: red)[tutti]"` | coloured text |
| `^"\*"` | a literal `*`: a backslash escapes as in Typst |

In quotes, `\"` is a quote mark. Every other backslash goes to Typst unchanged.

```rastrum
#part(<flute>)[ c4^"#smallcaps[Solo]" d e f | g_"*sub.* _p_" a b c | d1^"#text(fill: red)[tutti]" ]
```

## Dynamics in text

A dynamic inside text, as in *sub.* **p** or *cresc. poco a poco* … **f**,
is written like a Typst variable: `#p`, `#mf`, `#sfz`. It is drawn with the
same music-font glyphs as the dynamics under the staff, at the same size,
sitting on the text's baseline. Any dynamic Rastrum knows works (`#pp`, `#fp`,
`#sfzp`, `#n`, …); `\#p` is a literal `#p`.

```rastrum
#part(<cello>)[ c4_"*sub.* #p" d e f | g1_"#mf _espressivo_" | c,1_"poco a poco #f" ]
```

If the markup itself has an error (an unknown function, an unclosed
bracket), Typst reports it when the score is typeset.

## `#markup` for options

`#markup(options)[content]` is the same text with options. Like other
commands it is a word of its own after the note (`c4 #markup(…)[…]`), or it
takes a prefix and attaches like the shorthand: `c4_#markup(size: 9pt)[…]`.
`#text` is another name for it.

```rastrum
#part(<violin>)[
  c4 #markup(placement: above, weight: "bold")[solo] d e f |
  g_#markup(size: 9pt, fill: gray)[sul tasto] a b c |
  d1 #markup(align: center, style: "normal")[_flautando_]
]
```

| Option | Values | Effect |
|---|---|---|
| `placement` | `above`, `below`, `auto` | where the text goes (same as `^`, `_`, `-`) |
| `system` | `true`, `false` | `true` makes text in a part system text |
| `align` | `start`, `center`, `end` | text starts at the note (default), is centred on it, or ends at it |
| `size` | `11pt`, `4mm`, `1.2em` | text size; `em` is relative to the default size |
| `style` | `normal`, `italic`, `oblique` | font style |
| `weight` | `"bold"`, `"regular"`, `600`, … | font weight |

Any other Typst `text()` argument may be given too, written as a Typst value:
`font`, `fill`, `stroke`, `tracking`, `spacing`, `baseline`, `stretch`, `lang`,
`region`, `features`, `ligatures` and `number-type`. For example
`#markup(font: "Libertinus Serif", tracking: 0.5pt)[espr.]`.

To restyle every staff or system text at once, set the role's style in the
Typst package (`expression` for staff text, `system-text` for system text,
see [Text and fonts](../layout/text.md)), or set `text.expression-size` and
`text.tempo-size`.
