#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Noteheads, shape notes and colour")

A notehead can take another shape, a shape note can show the note's degree in
the key, a note's name can be written inside its head, and any note can be
drawn in colour. Each of these is a setting of the `noteheads` group (and
`notes.color` for colour), so it can be set for the whole score, and also in
music, from where it is written to the end of the block it is in. One note or
one passage changes with `#notehead(…)`.

#table(
  columns: 2,
  table.header([Write], [Means]),
  [`#set noteheads(shape: diamond)`],
  [every notehead a diamond],
  [`#set noteheads(shape-notes: four)`],
  [four-shape notes (fa sol la mi)],
  [`#set noteheads(shape-notes: aikin)`],
  [seven-shape notes (do re mi fa sol la ti)],
  [`#set noteheads(names: letters)`],
  [the note's letter inside its head],
  [`#set noteheads(names: solfege)`],
  [the note's syllable inside its head],
  [`#set notes(color: blue)`],
  [notes and rests in blue],
  [`#set noteheads(color: red)`],
  [noteheads in red, stems and the rest unchanged],
  [`c4 #notehead(x)`],
  [one note's heads],
  [`<c g' #notehead(diamond)>`],
  [one head of a chord],
  [`#notehead(slash)[ c4 c c c ]`],
  [a passage],
)

= Notehead shapes
<notehead-shapes>
`#notehead(shape)` after a note or chord changes its heads; inside a chord,
after a pitch, it changes that pitch's head only, as for an artificial
harmonic. With music in brackets it changes every note of the passage:

```rastrum
#part(violin)[
  c4 #notehead(x) d e #notehead(triangle) f |
  <c g' #notehead(diamond)>2 <d a' #notehead(diamond)> |
  #notehead(slash)[ b4 b b b ] | c1 |.
]
```

The shapes are `normal`, `x` (also `cross`), `circle-x`, `diamond` (also
`harmonic`), `triangle`, `triangle-down`, `slash`, `square`, `plus` and
`circled`. Each has a breve, whole, half and black form, chosen by the note's
value. `#notehead` is written `#head` too.

On a tab staff, notes with slash noteheads are drawn as slashes instead of fret
numbers (see #cross-link("/guide/tablature.typ", reference: <rhythmic-slashes>)[Rhythmic slashes]).

For a whole score, or from a point in the music on, set the shape:

```rastrum
#part(guitar)[ #tab(show: notation)
  c4 d e f |
  #set noteheads(shape: slash)
  b,4 b b b | b b b b |
  #set noteheads(shape: normal)
  c1 |.
]
```

A set rule in music lasts to the end of the block it is written in: the part,
the staff, one voice of `#voices`, or the brackets of `#notehead(…)[ … ]`.
Percussion staves keep their instruments' noteheads (see
#cross-link("/guide/percussion.typ")[percussion]) unless a note asks for another with
`#notehead(…)`.

= Shape notes
<shape-notes>
Shape notes give each degree of the scale its own notehead, so that singers
read the syllable from the shape. Rastrum works out every shape from the key
signature, so the music is written as usual and the shapes follow it:

```rastrum
#set noteheads(shape-notes: four)
#key(g, major)
#part(soprano)[ g4 a b c | d e f g | g2 d | g1 |. ]
```

`noteheads.shape-notes` takes:

- `four` (also `4`): the four shapes of the Sacred Harp, fa sol la fa sol la mi:
  triangle, round, square, triangle, round, square, diamond;
- `aikin` (also `7`): the seven shapes of Jesse Aikin, used in the Christian
  Harmony and most seven-shape books: do is a triangle pointing up, re a
  half-moon, mi a diamond, fa a triangle, sol round, la square and ti a
  rounded triangle;
- `funk` and `walker`: the seven-shape systems of Joseph Funk and William
  Walker, which differ from Aikin's in do, re and ti;
- `none`, the default: round noteheads.

Do is the tonic of the key signature's major key, so a minor key's tonic is la,
as in shape-note books. An accidental does not change a note's shape. Fa's
triangle is drawn with its upright side on the stem's side. A transposing
instrument's shapes follow its written key.

```rastrum
#set noteheads(shape-notes: aikin)
#key(d, major)
#part(alto)[ d,4 e f g | a b c d | d1 |. ]
```

= Note names in noteheads
<note-names-in-noteheads>
`noteheads.names` writes each note's name in its head, for beginners:

- `letters`: C, D, E, with ♯ or ♭ after the letter;
- `german`: as `letters`, with H for B and B for B♭;
- `solfege`: movable do, the syllable of the note's degree in the key (do is
  the tonic of the key signature's major key, as for shape notes);
- `fixed-do`: do is always C, and B is si.

```rastrum
#set noteheads(names: letters)
#key(f, major)
#part(recorder)[ f4 g a b | c d e f | f1 |. ]
```

Named heads are wider than round ones, and the notes are spaced for them. A
note name wins over shape notes, and a shape (`noteheads.shape` or
`#notehead(…)`) wins over both.

= Colour
<colour>
Notes and the rest of the notation can be drawn in colour. A colour is written
as in Typst: a name (`red`, `blue`, `navy`, `green`, …), `rgb("#c00")`,
`rgb(200, 0, 0)`, `luma(40%)` or a hex string, `"#cc0000"`. `auto` is the
default, black, or the colour of what it belongs to.

`#notehead(color: …)` colours one note's heads, or with music in brackets the
whole notes of a passage, stems and all. In music, `#set notes(color: …)` and
`#set noteheads(color: …)` colour the notes from there on:

```rastrum
#part(flute)[
  c4 d #notehead(color: red) e f |
  #notehead(color: blue)[ g8 a b c ] d4 r |
  #set noteheads(color: green)
  e4 d c2 |.
]
```

For the whole score, each group of the notation has a colour setting:

#table(
  columns: 2,
  table.header([Setting], [Colours]),
  [`notes.color`],
  [notes and rests: heads, stems, flags, dots and accidentals],
  [`noteheads.color`],
  [noteheads only],
  [`accidentals.color`],
  [accidentals],
  [`beams.color`],
  [beams (`auto`: their notes' colour, when they share one)],
  [`slurs.color`],
  [slurs and ties],
  [`articulations.color`],
  [articulations, ornaments and fermatas],
  [`dynamics.color`],
  [dynamics and hairpins],
  [`staves.color`],
  [staff lines and ledger lines],
  [`barlines.color`],
  [barlines and repeat dots],
)

```rastrum
#set notes(color: navy)
#set slurs(color: maroon)
#set dynamics(color: maroon)
#part(oboe)[ c4-p( d e f) | g2-< a-f |. ]
```

Text, such as staff text, tempo marks and lyrics, is coloured with a show-set
rule, as in Typst: `#show tempo: set text(fill: red)` (see #cross-link("/layout/rules.typ")[set and show
rules]).

To adjust one note, or its accidental, stem, flag, dots or beam, see
#cross-link("/guide/adjusting.typ")[Adjusting one object].
