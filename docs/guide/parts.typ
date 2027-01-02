#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Parts, staves and voices")

= Players and parts
<players-and-parts>
A #strong[player] is a person in the ensemble: the second flautist, the first horn,
the pianist. A player plays one or more #strong[instruments] over the course of a
work. A #strong[part] is one player's music: `#part(label)[ music ]`. Its first
argument is its label, a bare name that names the player; `name:` gives an
optional full name and `short:` an optional short name, which is used on later
systems. The music goes in the square brackets:

```rastrum
#part(violin1, name: "Violin I", short: "Vln. I")[ c4 d e f | g1 ]
#part(violin2, name: "Violin II", short: "Vln. II")[ a,4 b c d | e1 ]
```

An empty name, `#part(voice, name: "")[ … ]`, hides the name entirely: useful for lead
sheets. Names follow the `names` style group: full then short (the default),
always full, always short, or none.

`instrument:` says which instrument the player starts on. Without it, the
label names the instrument (see below). A player can pick up another
instrument partway through with `#instrument-change(…)`; see
#cross-link("/guide/doublings.typ")[Players and doublings].

```rastrum
#part(reed1, name: "Reed 1", instrument: clarinet)[ c4 d e f | g1 ]
```

= Music without a part
<music-without-a-part>
A file with no `#part` blocks can hold its music at the top level. Rastrum
puts it on one #cross-link("/guide/instruments.typ", reference: <sketch-staves>)[sketch staff]: a single staff at
concert pitch, with no name and no range warnings. This is handy for
exercises, snippets and quick ideas:

```rastrum
#meter(3/4)
c4 d e | f2. | g4 f e | d2. |.
```

Music commands such as `#clef`, `#ottava` or `#fermata` can go at the top level
too, and apply to that sketch staff. A `#clef` before the first note picks the
sketch staff's clef, so the first note is placed from that clef's middle line,
as on #cross-link("/guide/instruments.typ", reference: <sketch-staves>)[`sketch-bass`]:

```rastrum
#clef(bass)
c4 d e f | g1 |.
```

Commands that apply to every part, such as `#key` and `#meter`, stay where they
are. Top-level music written in several stretches, split by a `#let` or a set
rule, continues the same staff. In a work with
#cross-link("/guide/movements.typ")[movements], each movement without `#part` blocks gets its own
sketch staff.

Once a file has a `#part` block, all of its music must be inside parts: music
or a music command at the top level would belong to none of them, and is an
error (#cross-link("/reference/diagnostics/syntax.typ", reference: <e0007>)[E0007]):

#example(fail: true, ```rastrum
#clef(bass)
#part(cello)[ c,4 d e f ]
```)

= Labels
<labels>
The label identifies the player. When the part has no `instrument:`, the label
also names the instrument: it is then an instrument id from the
#cross-link("/reference/instruments.typ")[instrument list], optionally followed by
a number, such as `oboe`, `horn3` or `alto-sax2`. Rastrum drops the number to find
the instrument; no instrument id ends in a digit, so this is never ambiguous.
With `instrument:`, the label can be any name: `reed1`, `perc2`, `doubler`.
A label that is not an instrument, on a part without `instrument:`, gives a
warning and a plain treble staff.

Labels are unique across a project, including included files, so two players of
the same instrument need numbers:

#example(fail: true, ```rastrum
#part(violin, name: "Violin I")[ c1 ]
#part(violin, name: "Violin II")[ c1 ]
```)

Everything else refers to a player by their label with `@`, as Typst refers to a
label: #cross-link("/guide/cues.typ")[cues]
(`#cue(@violin1)`), #cross-link("/layout/parts.typ")[output settings]
(`#set part(@violin1, …)`); and, without the `@`, part scores on the command line
(`--part violin1`, which writes `violin1.pdf`) and in Typst
(`part: "violin1"`). Renaming a part's display name, or changing its
instrument, changes none of these.

The older spellings, such as `part <violin> "Violin I" { … }` or
`part violin { … }`, are errors that show the command form.

= Staves
<staves>
An instrument with more than one staff, such as piano, harp or organ, has one
`#staff[ … ]` block per staff. They are joined by a brace, except that an
#cross-link("/guide/harp-and-organ.typ", reference: <organ-staves>)[organ's pedal staff] stands apart from its manuals:

```rastrum
#part(piano)[
  #staff[ c4 d e f | g1 ]
  #staff[ c2 g | c1 ]
]
```

= Voices
<voices>
Music without `#voices` is one voice. Two or more independent lines on one
staff go in `#voices[ … ][ … ]`, one bracketed block per voice, the blocks
touching as in Typst. In a bar where both voices have something, the first takes
stems up and the second stems down, for the whole bar: a voice keeps its stems
also where the other has stopped or not yet started (a spacer, `s`). In a bar
that one voice has to itself, its notes are stemmed as a single voice, up or
down by their pitch. Rests are moved out of the way, and notes that would
collide are offset horizontally:

```rastrum
#part(piano)[
  #staff[
    #voices[ e2 f4 g | a2 g | c1 ][ c2 d4 b | c4 e d b | c1 ]
  ]
]
```

`#voices` can also go in the middle of the music, for a bar or a passage. It
starts where it is written; the first voice carries on the music around it, and
the others last as long as their blocks:

```rastrum
#part(violin)[ c4 d e f | #voices[ e4 f g a | b1 ][ c4 d e c | d1 ] | c1 |. ]
```

The end of the block ends its voices, in the middle of a bar too: the notes
after it have normal stems again. Here the lower voice stops after beat 3 of the
second bar. In the first line the block goes on to the barline, and the last
note keeps its stem up; in the second it ends with the lower voice:

```rastrum
#part(double-bass)[
  #key(D)
  #voices[ d4 e ~ 4 c | d8 e f4 ~ 4 d ][ g, s a s | b s f s ] | #break
  #voices[ d4 e ~ 4 c | d8 e f4 ~ 4 ][ g, s a s | b s f ] d |.
]
```

Each `#voices` sets the sides afresh, so a second `#voices` later in the same
bar again puts its first voice above and its second below. Here the lower
voices last a beat each, and the rest of each half bar is one voice:

```rastrum
#part(violin)[
  #voices[ c'8. b16 ][ <c, a' f'>4 ] a16 gs a f
  #voices[ a8. gs16 ][ <bs, f'>4 ] f16 es f c |.
]
```

A block can also hold a #cross-link("/guide/dynamics.typ", reference: <marks-between-notes>)[dynamics line],
`#voices[ c1 | d1 ][ #dynamics[ s2 s2-< | s1-f ] ]`, for marks at beats
where no note starts, or a #cross-link("/guide/chord-symbols.typ", reference: <on-a-staff>)[chords line],
`#voices[ c1 | d1 ][ #chords[ C s2 G7 s2 | C s1 ] ]`. A #cross-link("/guide/roman-numerals.typ")[numerals] or
#cross-link("/guide/figured-bass.typ")[figured bass] line can go there too. None of them changes
the stems of the other voices.

A section that splits into lines, such as violins playing #emph[div.], is written
with #cross-link("/guide/divisi.typ")[`#divisi`] rather than `#voices`: it chooses between chords,
voices and separate staves, and marks the split and the return to #emph[unis.]

Where only one voice has notes in a bar, for example while the other has a
full-bar rest or spacers all through it, its stems follow the normal rules. Force a direction with
`#set note(stem: up)` in the voice, or `#note(stem: up)[ … ]` on some of its
notes (see #cross-link("/guide/adjusting.typ", reference: <stem-direction>)[stem direction]).

Voices that touch or cross are offset following the usual engraving
conventions (Gould, #emph[Behind Bars]):

- Notes a second apart sit side by side: the down-stem note on the left and
  the up-stem note on the right, so both stems are on the outside and the
  noteheads nest into each other.
- When voices cross, the order stays the same: the down-stem note on the
  left, the up-stem note on the right, so neither stem runs through the other
  voice's notehead. Voices crossed by a third or more nest closer, with the
  noteheads overlapping a little.
- A unison shares its notehead when both heads look the same: two black notes
  (a quarter and an eighth share), two halves or two whole notes, with the
  same number of dots.
- Other unisons (a half against a quarter, a dotted note against an undotted
  one) sit side by side, down-stem note on the left.
- At a unison or a second where only the down-stem note is dotted, that note
  goes on the right instead, so its dot is not caught between the noteheads.
  When both notes are dotted, the left note's dots move out to the right
  note's dots.
- In the down-stem voice, a dot on a line goes in the space below rather than
  above, so the two voices' dots stay apart.

```rastrum
#part(violin)[
  #voices[ d4 c b c8. d16 | e4. d8 c4 b | g2 a4 b ][ c4 d a b8. c16 | c4 b4. a8 g4 | a2 b4. c8 ]
]
```

These rules are switched by `notes.voice-offset` and `notes.rest-avoidance`.

== Rests in several voices
<rests-in-several-voices>
Each voice is written with all its rests, but only the rests a reader needs are
printed (Gould, #emph[Behind Bars], pp. 37, 312 and 528):

- A voice's full-bar rest is left out where the other voices fill the bar. The
  music that is left takes the stems and slurs of a staff with one voice.
  In a pickup bar this goes for a voice that only rests there, however its rests
  are written.
- Voices that rest together for the same value share one rest, in its normal
  place on the staff. Where every voice rests for the whole bar, there is one
  full-bar rest.
- Voices that rest for different values each keep their own rests, above and
  below the middle line, and so does a voice that rests for part of a bar.

```rastrum
#part(violin)[
  #voices[ r1 | r4 d' c b | r2 c | r1 | c1 ][ c4 d e f | r4 f g8 a g4 | r4 e d c | r1 | e1 ]
]
```

A rest with a fermata or another articulation of its own is always printed, and
a full-bar rest stays where spacers leave part of the bar empty in the other
voices. In a bar with a cue, the part's own rests stay too.

Strict counterpoint shows every voice's rests throughout. Two settings do that,
one for each rule:

```rastrum
#set rests(voice-bar-rests: true, share: false)
#part(violin)[
  #voices[ r1 | r4 d' c b | r1 | c1 ][ c4 d e f | r4 f g8 a g4 | r1 | e1 ]
]
```

= Brackets and grouping
<brackets-and-grouping>
Parts are bracketed by instrument family: woodwinds, brass, percussion and
strings each get a bracket, and keyboards get braces. Barlines connect the
staves of each group, but an organ's pedal staff has barlines of its own. Change this with the `brackets` and `barlines.connect`
settings:

```rastrum
#set barlines(connect: all) #set brackets(by-family: false)
#part(flute)[ c4 d e f ]
#part(oboe)[ c4 d e f ]
#part(violin)[ c4 d e f ]
#part(cello)[ c4 d e f ]
```
