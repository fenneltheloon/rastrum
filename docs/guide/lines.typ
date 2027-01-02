#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Lines")

A line marks a stretch of music: a gradual change (#emph[rit. - - -], #emph[sul pont.
→ ord.], bow pressure), a bracket over a theme, a voice moving between notes.
Lines have no fixed meaning and don't change the music: give them text to say
what they mean. (#emph[cresc. - - -] and #emph[dim. - - -] have their own commands,
#cross-link("/guide/dynamics.typ", reference: <cresc-and-dim-in-words>)[`#cresc` and `#dim`], which go on the
dynamics line and end at the next dynamic.) They are drawn like #cross-link("/guide/dynamics.typ", reference: <hairpins>)[hairpins], start
and end on notes the same way, and overlap the same way.

= A line over the music
<a-line-over-the-music>
`#line[ … ]` draws a line over the music in the brackets, from its first note
to the end of its last, just before the next note or barline:

```rastrum
#part(violin)[ c4 #line[ d e f | g a ] b c | d1 |. ]
```

Its options go in parentheses. The first one is the line's style; `start:`
and `end:` choose its caps, and `text:` puts text at its start:

```rastrum
#part(violin)[ #line(dashed, end: arrow, text: "rit.")[ c4 d e f | g2 e ] | c1 |. ]
```

= Starting and ending a line at notes
<starting-and-ending-a-line-at-notes>
A line can also start at a note and run to a later one, as a hairpin does:
`#line` after a note starts a line there, and `#endline` after a note ends it
at the end of that note. Written with no options, both may drop the `#`:

```rastrum
#part(violin)[ c4 d #line(wavy) e f | g a b c | d #endline e f g |. ]
```

```rastrum
#part(violin)[ c4 line d e f | g a endline b c |. ]
```

Starting a line ends the line that was open, so unnamed lines follow each
other, each from where the last stopped. A line that is never ended runs to
the end of its music, with a warning.

= Overlapping lines
<overlapping-lines>
Give a line a name with `@name` to let it overlap others, as with
#cross-link("/guide/dynamics.typ", reference: <overlapping-hairpins>)[named hairpins]. It ends at
`#endline@name`, or where another line with the same name starts. The name
goes after the command, before or after its options:

```rastrum
#part(violin)[
  c4 #line(text: "sul pont.", end: arrow)@bow d e #line(dashed, text: "accel.")@tempo f |
  g a #endline@bow b c | d e f #endline@tempo g |.
]
```

Overlapping lines are stacked in lanes away from the staff, as overlapping
hairpins are: the line that starts first stays nearest the staff. Lines over
bracketed music nest the same way:

```rastrum
#part(violin)[ #line(end: hook, start: hook)[ c4 d #line(dotted)[ e f | g ] a b c ] | d1 |. ]
```

Lines also overlap texts: a text and a line at the same notes stack outward,
each clear of the other.

= Styles
<styles>
The line's body is `solid` (the default), `dashed`, `dotted`, `wavy`, `zigzag`,
`double`, or `none` for its caps and texts alone:

```rastrum
#part(violin)[
  #line(solid)[ c4 d e f ] | #line(dashed)[ c4 d e f ] | #line(dotted)[ c4 d e f ] |
  #line(wavy)[ c4 d e f ] | #line(zigzag)[ c4 d e f ] | #line(double)[ c4 d e f ] |.
]
```

`dash-length:`, `dash-gap:` and `dot-gap:` set the dashes and dots of one line, in
staff spaces. `dash:` gives a pattern of its own, a dash and the gap after it, as
many pairs as you like:

```rastrum
#part(violin)[
  #line(dashed, dash-length: 2, dash-gap: 0.5)[ c4 d e f ] | #line(dotted, dot-gap: 1)[ c4 d e f ] |
  #line(dash: (1.5, 0.4, 0.3, 0.4))[ c4 d e f ] |.
]
```

== A line made of a glyph
<a-line-made-of-a-glyph>
`glyph:` repeats a sign of the music font along the line, by its
#link("https://w3c.github.io/smufl/latest/index.html")[SMuFL] name. The font's wiggles
are made for this, such as `wiggleSawtooth`, `wiggleSquareWave`, `wiggleCircular`,
`wiggleVibratoWide` and `wiggleRandom1`:

```rastrum
#part(violin)[
  #line(glyph: "wiggleSquareWave")[ c4 d e f ] | #line(glyph: "wiggleCircular", text: "vib.")[ c4 d e f ] |
  #line(glyph: "wiggleSawtoothWide")[ c4 d e f ] |.
]
```

Editors list the names as you type, and a name that the font lacks is an error that
suggests the nearest one.

= Caps
<caps>
Each end of a line can have a cap: `start:` at its start and `end:` at its
end.

#table(
  columns: 2,
  table.header([Cap], []),
  [`none`],
  [no cap (the default)],
  [`arrow`],
  [a filled arrowhead],
  [`open-arrow`],
  [an arrowhead of two strokes],
  [`hook`],
  [a short stroke bent toward the staff: down above it, up below it],
  [`hook-up`, `hook-down`],
  [a hook that bends up or down, wherever the line is],
  [`bar`],
  [a stroke across the end],
)

```rastrum
#part(violin)[
  #line(end: arrow)[ c4 d e f ] | #line(end: open-arrow)[ c4 d e f ] |
  #line(start: hook, end: hook)[ c4 d e f ] | #line(start: bar, end: bar)[ c4 d e f ] |.
]
```

A line that crosses a system break has no cap at the break. It carries on in
the next system without a start cap, and ends with its end cap.

= Text on a line
<text-on-a-line>
A line can carry text at its start (`text:`), in its middle (`middle:`) and
at its end (`end-text:`). The line starts after its start text and stops before
its end text, and it breaks round its middle text:

```rastrum
#part(violin)[
  #line(dashed, text: "rit.")[ c4 d e f ] | #line(dotted, middle: "cresc.")[ c4 d e f | g1 ] |
  #line(end: arrow, end-text: "ord.", text: "sul pont.")[ c4 d e f | g1 ] |.
]
```

`along:` puts text anywhere on the line, as many as you like, each at a place in
percent of its length. `before:` goes in front of the start text and `after:`
behind the end text:

```rastrum
#part(violin)[
  #line(dashed, before: "poco", text: "accel.", along: (40%: [*più*], 75%: "molto"), after: "al fine")[
    c4 d e f | g a b c | d c b a
  ] | g1 |.
]
```

`spread:` spaces words evenly over the line, broken at their spaces, and `repeat:`
puts one text or symbol again and again along it, about every `repeat-gap:` staff
spaces (4 by default). `#glyph("…")` in markup is a
#cross-link("/guide/text.typ", reference: <glyphs-of-the-music-font>)[sign of the music font]:

```rastrum
#part(violin)[
  #line(none, spread: "cre - scen - do")[ c4 d e f | g a b c ] |
  #line(dashed, repeat: [#glyph("stringsUpBow")], repeat-gap: 6)[ d4 c b a | g f e d ] |.
]
```

A text in quotes is printed as written. A text in brackets is Typst markup,
like #cross-link("/guide/text.typ")[staff text]: `text: [*poco* rit.]`. After a system break,
the start text is repeated in parentheses where the line goes on; turn that
off with `#set line(continuation-text: false)`.

Line texts are the `line` element, italic by default. Style them with a
show rule, as other texts are:

```rastrum
#show line: set text(style: "normal", weight: "bold", fill: maroon)
#part(violin)[ #line(dashed, text: "rit.", end: arrow)[ c4 d e f ] | g1 |. ]
```

= Line types of your own
<line-types-of-your-own>
A piece often uses the same line many times. Give it a name with `#let` and
`.with(…)`, as you would a function in Typst, and use the name as you would
`#line`, over music in brackets or from a note to `#endline`:

```rastrum
#let pressure = line.with(glyph: "wiggleSawtooth", text: "press.")
#let to-pont = line.with(dashed, text: "ord.", end-text: "s.p.", end: arrow)
#part(violin)[ #pressure[ c4 d e f ] | g4 #to-pont a b c | d1 #endline | #pressure(text: "più press.", color: maroon)[ c4 b a g ] |. ]
```

Options given where the line is used add to those of the type, and win over them.
`#vline`, `#cresc` and `#dim` can have types of their own in the same way:
`#let niente = dim.with(hairpin, after: [#n])`. Put them in a file of their own to
#cross-link("/guide/multi-file.typ")[include] in every score.

= Above or below
<above-or-below>
A line goes above the staff, except in the lower voice of a staff with
several voices, whose lines go below. `placement:` puts it on either side:

```rastrum
#part(violin)[ #line(dashed, placement: below, text: "pizz.")[ c4 d e f ] | #line(end: arrow)[ g1 ] |. ]
```

`#set line(placement: below)` puts every line below by default.

= Lines between beats
<lines-between-beats>
A line can start or end where no note does: write it on a
#cross-link("/guide/dynamics.typ", reference: <marks-between-notes>)[dynamics line], on the spacers that keep
time there. Its lines go on the dynamics line's side of the staff:

```rastrum
#part(violin)[ #dynamics[ s4 s4 #line(dashed, text: "accel.", end: arrow) s2 | s2. #endline s4 ] c1 | d1 |. ]
```

= Lines from note to note
<lines-from-note-to-note>
`attach: notes` draws the line from notehead to notehead, angled when the
notes are, instead of level above the staff: a voice moving between notes, say.
(A glissando is #cross-link("/guide/articulations.typ", reference: <slides-and-vibrato>)[`#slide`].) Its texts go above its ends and its middle:

```rastrum
#part(violin)[ c4 #line(attach: notes, end: arrow) d e g' #endline | #line(attach: notes, dashed)[ c,2 a' ] |. ]
```

= Vertical lines
<vertical-lines>
`#vline` after a chord draws a line beside it, from its lowest note to its
highest: the notes one hand plays, notes to be played together. It takes the
same styles and caps as a line, and `side: right` puts it on the right of the
chord. Its hooks bend toward the chord:

```rastrum
#part(piano)[
  <c e g>2 #vline(start: hook, end: hook) <d f a> #vline(dashed, side: right) |
  <c e g>2 #vline(start: arrow, end: arrow) <b d g> #vline(wavy) |.
]
```

`before:` puts text above the line and `after:` below it. `along:` puts text beside
it, on the side away from the chord, at places counted from the top. The music makes
room for it:

```rastrum
#part(piano)[
  <c e g>2 #vline(start: hook, end: hook, along: "m.g.") <d f a>2 #vline(before: "l.h.") | <c e g>1 |.
]
```

The line stands left of the chord's accidentals.

= Set rules
<set-rules>
The `lines` style group holds the defaults: `#set line(…)` sets them for the
whole score, and a line's own options win over them:

```rastrum
#set line(style: dashed, end: arrow, thickness: 0.12, color: navy)
#part(violin)[ #line(text: "accel.")[ c4 d e f ] | #line(dotted, end: none)[ g1 ] |. ]
```

#table(
  columns: 2,
  table.header([Setting], [Effect]),
  [`lines.style`],
  [the body: `solid`, `dashed`, `dotted`, `wavy`, `zigzag`, `double` or `none`],
  [`lines.start`, `lines.end`],
  [the caps],
  [`lines.placement`],
  [the side of the staff when a line's placement is `auto`],
  [`lines.thickness`],
  [line thickness],
  [`lines.dash-length`, `lines.dash-gap`],
  [dashes],
  [`lines.dot-gap`],
  [the distance between dots],
  [`lines.wave-length`, `lines.wave-height`],
  [waves and zigzags],
  [`lines.hook-length`],
  [hooks, and bars across the end],
  [`lines.arrow-length`, `lines.arrow-width`],
  [arrowheads],
  [`lines.text-gap`],
  [the gap between a line and its text],
  [`lines.staff-distance`],
  [the least distance from the music, and between stacked lines],
  [`lines.continuation-text`],
  [repeat the start text after a system break],
  [`lines.color`],
  [the colour of the lines (their text is coloured by a show rule)],
)

Every option and setting is in the
#cross-link("/reference/marks/lines.typ")[reference].
