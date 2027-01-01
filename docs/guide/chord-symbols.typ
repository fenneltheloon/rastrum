#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Chord symbols")

Chord symbols go in a `#chords[ … ]` block, the way dynamics between notes go
in a `#dynamics[ … ]` block. Each symbol is written as it is, without quotes,
before the spacer it belongs to, and the spacers keep time beside the music. Rastrum reads
each symbol (its root, quality, intervals, alterations and bass note) and
draws it in the house style the `chords` settings describe, with real
superscripts, stacked alterations and the music font's accidentals. Unlike
note names, chord symbols do not follow the key signature: `F7` is F7 in
any key.

```rastrum
#key(f, major)
#meter(4/4)
#part(voice, name: "")[
  #chords[ F7 s1 | Bb7 s1 | F7 s1 | Gm7 s2 C7 s2 ]
  c8 a f af~ af2 | b8 af f d f2 | c'8 a f af~ af2 | g4 b c b |
]
```

Because the symbols sit on spacers, a chord can change anywhere, even in the
middle of a held note, and the music itself needs no ties or splits for it.

A chords block holds only spacers, so the `s` can be left out: a duration on
its own is a spacer, and `*n` passes over `n` whole bars, as `S*n` does:
`#chords[ F7 1 | Bb7 1 | *2 | Gm7 2 C7 2 ]`. See #cross-link("/guide/notes.typ", reference: <spacers>)[Spacers].

A chords block holds spacers, bars and symbols. A note or rest in it is an
error (#cross-link("/reference/diagnostics/structure.typ", reference: <e0117>)[E0117]). Notes are lowercase and chord
symbols start with a capital letter, so a chord symbol in ordinary music (`C7`,
or a quoted `"C7"`) is an error too, and the error shows how to move it into a
`#chords` block.

= On a staff
<on-a-staff>
Written in music, a chords block is a line of the staff it is in. It starts
where it is written, so it can cover a few bars in the middle of the music.
Write it first to cover the whole staff, and in a part with several staves put
it inside the `#staff[ … ]` it belongs to:

```rastrum
#part(piano)[
  #staff[ #chords[ C s2 Am s2 | Dm7 s2 G7 s2 | C s1 ] e2 e | f d | e1 |. ]
  #staff[ c2 a | d g, | c1 |. ]
]
```

It can also be one of the voices of `#voices`, in a block of its own. Like a
dynamics line, it never counts as a voice for stems or rests:

```rastrum
#part(guitar)[ #voices[ e2 g | f1 ][ #chords[ C s2 Em s2 | F s1 ] ] |. ]
```

`place` chooses the side of the staff: `above`, `below`, or `auto` (the
default), which follows the `chords.place` setting (above, unless set to
`below`):

```rastrum
#part(cello)[ #chords(place: below)[ C s1 | G7 s1 ] c1 | g |. ]
```

= For the whole score
<for-the-whole-score>
A `#chords[ … ]` block at the top level, outside every part, is the score's
own chord line. It is written once, like `#global[ … ]`, and drawn like a
separate part that shows only the chord symbols: by default above the top
staff of each bracketed group of instruments, and above each part that is not
in a group:

```rastrum
#key(c, major)
#meter(4/4)
#chords[ C s1 | Am7 s2 Dm7 s2 | G7 s1 | C s1 ]
#part(flute)[ e2 g | a f | d1 | c1 |. ]
#part(oboe)[ c2 e | c a | b1 | c1 |. ]
#part(violin)[ g1 | a2 d | g,1 | e'1 |. ]
#part(cello)[ c1 | a2 d | g,1 | c1 |. ]
```

The setting `chords.system` chooses the staves:

#table(
  columns: 2,
  table.header([Value], [The system-wide chord symbols go]),
  [`groups`],
  [above the top staff of each bracketed group, and of each part outside a group (the default)],
  [`top`],
  [above the top staff of each system only],
  [`parts`],
  [above the top staff of every part],
  [`none`],
  [nowhere: the line is not drawn],
  [`(@guitar, @piano)`],
  [above the top staff of each of these parts only],
)

```rastrum
#set chords(system: top)
#key(c, major)
#meter(4/4)
#chords[ C s1 | G7 s1 | C s1 ]
#part(trumpet)[ e'1 | d | c |. ]
#part(trombone)[ c1 | b | c |. ]
#part(piano)[ #staff[ <c e g>1 | <b d f> | <c e g> |. ] #staff[ c1 | g, | c |. ] ]
```

When the staff that would show the symbols is hidden because it is empty, they
go on the highest staff of the group that is shown. The groups are the ones the brackets draw (see
`brackets.by-family`); with `#set brackets(show: off)` every part is its own group.

== Only some parts
<only-some-parts>
A big band or pit score often wants chord symbols over the rhythm section only.
Name those parts by their #cross-link("/guide/parts.typ", reference: <labels>)[labels], one (`@guitar`) or several in
parentheses. Each shows the line above its top staff, and the other parts show
none, in the full score and in their part scores:

```rastrum
#set chords(system: (@guitar, @piano))
#key(f, major)
#meter(4/4)
#chords[ F7 s1 | Bb7 s2 Bdim7 s2 | F7 s1 ]
#part(trumpet)[ c'4 a f2 | b2 af | f1 |. ]
#part(guitar)[ #tab(show: notation) <f a ef'>1 | <f af d'> | <f a ef'> |. ]
#part(piano)[ #staff[ <a ef'>1 | <af d'> | <a ef'> |. ] #staff[ f,1 | b2 b | f1 |. ] ]
```

A part named here that is hidden in a system, because it rests, shows no
symbols there. A staff that players share in a #cross-link("/layout/condensing.typ")[condensed score] shows them if
any of its players is named. A label that no part has is an error.

== In part scores
<in-part-scores>
A part score shows the line above the part's own top staff. `chords.part-scores`
chooses which part scores do:

#table(
  columns: 2,
  table.header([Value], [Part scores that show the system-wide line]),
  [`auto`],
  [those of the parts that `system` names, or every one when it names none (the default); with `system: none`, none],
  [`all`],
  [every one, whatever `system` says],
  [`none`],
  [none],
  [`(@guitar, @piano)`],
  [those of these parts],
)

Together the two settings make the choices Dorico gives for a player: chord
symbols in the full score and the parts, in the full score only, or in the
parts only. Here the full score shows the line once, at the top, and only the
guitarist's and the pianist's parts have it:

```text
#set chords(system: top, part-scores: (@guitar, @piano))
```

`#set chords(system: none, part-scores: all)` leaves it out of the full score.
Neither setting changes a part's own `#chords[ … ]` lines, which are part of its
music. The horn's part score without the line, whose rests then make one
multi-bar rest:

#example(part: "horn", ```rastrum
#set chords(part-scores: (@guitar))
#chords[ F s1 | Bb s1 | C7 s1 | F s1 ]
#part(horn)[ R | R | R | f1 |. ]
#part(guitar)[ #tab(show: notation) f1 | b | c | f |. ]
```)

A system-wide chords block has no `place`. In a work with movements, write it
inside the movement it belongs to, as with `#global[ … ]`.

= In variables
<in-variables>
A `#let` variable may hold chord symbols, to be used in a chords block:

```rastrum
#let changes = [ F7 s1 | Bb7 s1 | F7 s1*2 | ]
#part(guitar)[ #chords[ #changes ] f1 | bf | f | f |. ]
```

= Writing chord symbols
<writing-chord-symbols>
A symbol is a root, then what the chord is, then an optional bass note. Write
it the way it is usually spoken; Rastrum understands the common spellings and
draws each one in the house style, whatever spelling was used:

#table(
  columns: 2,
  table.header([Write], [For]),
  [`C`, `Bb`, `F#`, `Cb`],
  [the root: a capital letter, `b` or `#` (`x` and `bb` for doubles)],
  [`Cm`, `Cmin`, `Cmi`, `C-`],
  [minor],
  [`Cdim`, `C°`, `Co`, `Cmb5`],
  [diminished; `Cdim7`, `C°7`, `Co7` the diminished seventh],
  [`Cm7b5`, `Cø`, `Cø7`, `Ch`],
  [half-diminished],
  [`Caug`, `C+`, `C+5`, `C(#5)`],
  [augmented; `Caug7`, `C+7`, `C7#5` with a seventh],
  [`C7`, `C9`, `C11`, `C13`],
  [dominant chords; `Cm7`, `Cm9` … minor ones],
  [`Cmaj7`, `CM7`, `CMA7`, `CΔ`, `C^7`, `Cmaj9`],
  [major sevenths],
  [`Cm(maj7)`, `CmM7`, `CmΔ7`],
  [minor with a major seventh],
  [`C6`, `Cm6`, `C6/9`, `C69`, `C6add9`],
  [sixths, and 6/9 chords],
  [`Csus`, `Csus4`, `Csus2`, `C7sus4`, `C2`, `C4`],
  [suspensions],
  [`C5`],
  [root and fifth only],
  [`C7(b9)`, `C7b9#11`, `C7(b9, #11)`, `C7(9 11)`],
  [alterations, and unaltered upper notes in parentheses],
  [`Cadd9`, `Cadd#11`, `C(add9)`],
  [added notes],
  [`Comit3`, `C(no3)`],
  [omitted notes],
  [`C7alt`],
  [an altered dominant],
  [`C/E`, `Cm7/Bb`],
  [a bass note after the last `/`],
  [`D|C`],
  [a polychord: one chord over another],
  [`F ped`, `F pedal`],
  [a pedal note],
  [`G bass`, `G only`],
  [a root without a chord],
  [`C dorian`, `F mixo`, `C mel. min.`],
  [a mode or scale (ionian, dorian, phrygian, lydian, mixolydian, aeolian, locrian, lydian dominant, melodic minor, harmonic minor, whole tone), full or abbreviated],
  [`(C7)`],
  [an optional chord, in parentheses],
  [`N.C.`],
  [no chord],
)

```rastrum
#part(voice, name: "")[
  #chords[ Cmaj7 s4 Am7 s4 Dm7b5 s4 G7(b9,#11) s4 | Co7 s4 C+7 s4 Cm(maj7) s4 C6/9 s4 | F/A s4 D|C s4 (G7sus4) s4 N.C. s4 ]
  r1 | r1 | r1 |.
]
```

In a chords block, a symbol starts with a capital `A` to `G`, `N.C.`, or `(`
and one of those, and runs to the next space, bar line or bracket. A space
inside parentheses (`C7(b9, #11)`) stays in the symbol, a `|` between two
chords makes a polychord (`D|C`, so write a bar line with spaces around it),
and the words of a pedal, a bass note or a mode join the root after a space
(`F ped`, `G bass`, `C melodic minor`).

A symbol may also be written in quotes, as in `#chords[ "C7" s1 ]`; anything
else, such as text that starts with a lowercase letter, needs them. Text that
is not a chord symbol Rastrum can read is shown as written, with `b` and `#`
after a capital letter as ♭ and ♯.

= Presets
<presets>
`chords.preset` sets every appearance setting at once, in one of nine
conventions, like Dorico's appearance presets. Settings written in the same set
rule, in any order, or in a later one, change the preset. A preset replaces the
appearance settings of the rules before it, as a later rule always does:

```rastrum
#set chords(preset: indiana, alteration-parentheses: always)
#part(voice, name: "")[ #chords[ Cm7 s4 F7(b9) s4 Bbmaj7 s4 Em7b5 s4 ] r1 |. ]
```

The same progression in each preset:

`default`:

#example(hide-source: true, ```rastrum
#set chords(preset: default)
#key(f, major)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Dm7 s4 Gm7b5 s4 C7(b9,#11) s4 | Bdim7 s4 Bbm(maj7) s4 Caug7 s4 F6/9 s4 | C7sus4 s4 Db7alt s4 F/A s4 Eb|F s4 ] r1 | r1 | r1 |. ]
```)

`boston`:

#example(hide-source: true, ```rastrum
#set chords(preset: boston)
#key(f, major)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Dm7 s4 Gm7b5 s4 C7(b9,#11) s4 | Bdim7 s4 Bbm(maj7) s4 Caug7 s4 F6/9 s4 | C7sus4 s4 Db7alt s4 F/A s4 Eb|F s4 ] r1 | r1 | r1 |. ]
```)

`brandt-roemer`:

#example(hide-source: true, ```rastrum
#set chords(preset: brandt-roemer)
#key(f, major)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Dm7 s4 Gm7b5 s4 C7(b9,#11) s4 | Bdim7 s4 Bbm(maj7) s4 Caug7 s4 F6/9 s4 | C7sus4 s4 Db7alt s4 F/A s4 Eb|F s4 ] r1 | r1 | r1 |. ]
```)

`indiana`:

#example(hide-source: true, ```rastrum
#set chords(preset: indiana)
#key(f, major)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Dm7 s4 Gm7b5 s4 C7(b9,#11) s4 | Bdim7 s4 Bbm(maj7) s4 Caug7 s4 F6/9 s4 | C7sus4 s4 Db7alt s4 F/A s4 Eb|F s4 ] r1 | r1 | r1 |. ]
```)

`new-york`:

#example(hide-source: true, ```rastrum
#set chords(preset: new-york)
#key(f, major)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Dm7 s4 Gm7b5 s4 C7(b9,#11) s4 | Bdim7 s4 Bbm(maj7) s4 Caug7 s4 F6/9 s4 | C7sus4 s4 Db7alt s4 F/A s4 Eb|F s4 ] r1 | r1 | r1 |. ]
```)

`nashville`:

#example(hide-source: true, ```rastrum
#set chords(preset: nashville)
#key(f, major)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Dm7 s4 Gm7b5 s4 C7(b9,#11) s4 | Bdim7 s4 Bbm(maj7) s4 Caug7 s4 F6/9 s4 | C7sus4 s4 Db7alt s4 F/A s4 Eb|F s4 ] r1 | r1 | r1 |. ]
```)

`jazz-standards`:

#example(hide-source: true, ```rastrum
#set chords(preset: jazz-standards)
#key(f, major)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Dm7 s4 Gm7b5 s4 C7(b9,#11) s4 | Bdim7 s4 Bbm(maj7) s4 Caug7 s4 F6/9 s4 | C7sus4 s4 Db7alt s4 F/A s4 Eb|F s4 ] r1 | r1 | r1 |. ]
```)

`ross`:

#example(hide-source: true, ```rastrum
#set chords(preset: ross)
#key(f, major)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Dm7 s4 Gm7b5 s4 C7(b9,#11) s4 | Bdim7 s4 Bbm(maj7) s4 Caug7 s4 F6/9 s4 | C7sus4 s4 Db7alt s4 F/A s4 Eb|F s4 ] r1 | r1 | r1 |. ]
```)

`japanese`:

#example(hide-source: true, ```rastrum
#set chords(preset: japanese)
#key(f, major)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Dm7 s4 Gm7b5 s4 C7(b9,#11) s4 | Bdim7 s4 Bbm(maj7) s4 Caug7 s4 F6/9 s4 | C7sus4 s4 Db7alt s4 F/A s4 Eb|F s4 ] r1 | r1 | r1 |. ]
```)

#table(
  columns: 2,
  table.header([Preset], [Convention]),
  [`default`],
  [Rastrum's defaults: C, Cm, Cmaj7, Cm7♭5, Cdim7, Caug, C7sus4; alterations raised and stacked in parentheses.],
  [`boston`],
  [As taught at Berklee: C–7, CMaj7, C–7(♭5), C°7, C+; alterations in a row, in parentheses.],
  [`brandt-roemer`],
  [After Brandt and Roemer's #emph[Standardized Chord Symbol Notation]: Cmi7, CMA7, Cmi7(♭5), C°7, C+; 6/9 stacked.],
  [`indiana`],
  [As in Jamey Aebersold's play-alongs: C–7, CΔ, Cø, C°, C+, and alterations with plus and minus: C7+9.],
  [`new-york`],
  [In the style of Jazz at Lincoln Center: C–7, CΔ7, Cø7, C°7, C+7, C7sus.],
  [`nashville`],
  [Nashville numbers: roots as scale degrees of the key.],
  [`jazz-standards`],
  [As in the Real Book: C–7, CΔ7, Cø7, C°7, C+7, C6/9.],
  [`ross`],
  [After Ted Ross: everything on the baseline: Cm7(♭5), Cdim7, C7(♭9).],
  [`japanese`],
  [As in Japanese publications: CM7, Cm7(−5), C7(−9), C on E.],
)

These are Rastrum's readings of each convention. A preset only chooses how
symbols look; where they go and how big they are stay as they are set.

= Appearance
<appearance>
Every part of a symbol has its own setting in the `chords` group. Each example
below changes the settings it names; the rest keep their defaults.

== Roots
<roots>
`root` names the root with a letter (`letters`), in solfège (`solfege`) or as a
Nashville number (`nashville`): a scale degree of the key in force, with the
key's tonic as 1. `root-accidental` raises or lowers the root's accidental
(`baseline`, `superscript`, `subscript`).

```rastrum
#set chords(root-accidental: superscript)
#part(voice, name: "")[ #chords[ C# s4 Bbm7 s4 Ebmaj7 s4 F#7 s4 ] r1 |. ]
```

`accidentals: german` writes accidentals as German suffixes (Cis, Es, As).
`b-names` chooses the names of B and B♭: `b` (B, B♭), `h` (H, B♭), `h-b` (H, B)
or `natural` (B♮, B♭):

```rastrum
#set chords(accidentals: german, b-names: h-b)
#part(voice, name: "")[ #chords[ C# s4 Eb s4 B s4 Bb7 s4 ] r1 |. ]
```

In solfège, `solfege-c` (`do`, `ut`), `solfege-d` (`re`, `re-acute`),
`solfege-g` (`so`, `sol`) and `solfege-b` (`ti`, `si`) choose the syllables:

```rastrum
#set chords(root: solfege, solfege-g: sol, solfege-b: si, solfege-d: re-acute)
#part(voice, name: "")[ #chords[ C s4 Dm7 s4 G7 s4 Bb s4 ] r1 |. ]
```

Nashville numbers put the accidental `before` or `after` the degree
(`nashville-accidental`), as `symbols` or `plus-minus` (`nashville-accidentals`):

```rastrum
#set chords(root: nashville, nashville-accidental: after, nashville-accidentals: plus-minus)
#key(g, major)
#part(voice, name: "")[ #chords[ G s4 Em7 s4 Eb s4 D7/F# s4 ] r1 |. ]
```

`pedal-text` is the word after a pedal note (`ped.`, `ped`, `pedal`), and
`root-only-text` the word after a root without a chord (`bass`, `only`):

```rastrum
#set chords(pedal-text: "pedal", root-only-text: "only")
#part(voice, name: "")[ #chords[ F ped s2 G bass s2 ] r1 |. ]
```

== Major and minor
<major-and-minor>
`major` marks major triads: `none`, `triangle`, `M`, `ma` or `maj`. `minor`
marks minor chords: `m`, `min`, `mi`, `minus` or `MI` (small capitals).
`quality-position` raises or lowers both:

```rastrum
#set chords(major: triangle, minor: minus, quality-position: superscript)
#part(voice, name: "")[ #chords[ Bb s4 Fm s4 Fm7 s4 Cm6 s4 ] r1 |. ]
```

== Diminished and half-diminished
<diminished-and-half-diminished>
`diminished` draws diminished triads (`m-flat-5`, `dim`, `dim-dot`, `circle`),
`diminished-seventh` diminished sevenths (`dim7`, `dim`, `dim-dot`, `circle`,
`circle-7`), and `half-diminished` half-diminished chords (`m7-flat-5`,
`slashed-circle`, `slashed-circle-7`). `diminished-position` places `dim`
written as text, `circle-position` the circle and `half-diminished-position`
the slashed circle:

```rastrum
#part(voice, name: "")[ #chords[ Abdim s4 Abdim7 s4 Abm7b5 s4 Ebdim s4 ] r1 |. ]
```

```rastrum
#set chords(diminished: circle, diminished-seventh: circle-7, half-diminished: slashed-circle, circle-position: baseline, half-diminished-position: baseline)
#part(voice, name: "")[ #chords[ Abdim s4 Abdim7 s4 Abm7b5 s4 Ebdim s4 ] r1 |. ]
```

```rastrum
#set chords(diminished: dim-dot, diminished-seventh: dim, half-diminished: slashed-circle-7, diminished-position: superscript)
#part(voice, name: "")[ #chords[ Abdim s4 Abdim7 s4 Abm7b5 s4 Ebdim s4 ] r1 |. ]
```

== Augmented and suspended
<augmented-and-suspended>
`augmented` draws the augmented quality as `aug`, `plus`, `plus-5` or
`sharp-5`; `augmented-position` places it, and `augmented-order` puts it
`before` (Caug7) or `after` (C7aug) the interval. `sus4` (`sus4`, `sus`, `4`)
and `sus2` (`sus2`, `sus`, `2`) draw suspensions, `sus-position` places them,
and `sus-case` writes `sus` and `aug` in `lower` case or `upper` (small
capitals):

```rastrum
#set chords(augmented: plus, augmented-order: after, sus4: sus, sus2: 2, sus-position: superscript)
#part(voice, name: "")[ #chords[ Dbaug s4 Caug7 s4 Dsus4 s4 Gsus2 s4 ] r1 |. ]
```

```rastrum
#set chords(augmented-position: superscript, sus-case: upper)
#part(voice, name: "")[ #chords[ Dbaug s4 Caug7 s4 Dsus4 s4 G7sus4 s4 ] r1 |. ]
```

== Intervals
<intervals>
`interval-position` raises or lowers intervals (the 7 of G7). `open-fifth`
draws a chord of root and fifth as `omit3` (Comit3) or `5` (C5):

```rastrum
#set chords(interval-position: superscript, open-fifth: 5)
#part(voice, name: "")[ #chords[ G7 s4 Dm9 s4 C5 s4 F13 s4 ] r1 |. ]
```

`six-nine` draws 6/9 chords: `add` (C6add9), `linear` (C6/9), `diagonal`,
`six-over-nine-line`, `six-over-nine`, `nine-over-six-line` or
`nine-over-six`. With `six-nine-altered: off`, a 6/9 chord with alterations
becomes a sixth with an added ninth:

```rastrum
#set chords(six-nine: diagonal)
#part(voice, name: "")[ #chords[ C6/9 s2 F6/9(#11) s2 ] r1 |. ]
```

```rastrum
#set chords(six-nine: six-over-nine-line, six-nine-altered: off)
#part(voice, name: "")[ #chords[ C6/9 s2 F6/9(#11) s2 ] r1 |. ]
```

== Major sevenths
<major-sevenths>
`major-seventh` draws the major seventh: `maj7`, `Maj7`, `MA7`, `triangle`,
`sharp-7` or `M7` (a small capital M). `major-seventh-position` places it.
`triangle-seven: off` leaves out the 7 after a triangle. `major-extended`
writes a major ninth `implicit` (Cmaj9) or `explicit` (C9maj7).
`interval-number` raises the number after `maj` on the baseline
(`inline`, `superscript`); `interval-number-subscript` does the same when
`maj` is lowered:

```rastrum
#set chords(major-seventh: triangle, triangle-seven: off)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Cmaj9 s4 Ebmaj7(#11) s4 Bbmaj13 s4 ] r1 |. ]
```

```rastrum
#set chords(major-seventh: MA7, major-extended: explicit, interval-number: superscript)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Cmaj9 s4 Ebmaj7(#11) s4 Bbmaj13 s4 ] r1 |. ]
```

```rastrum
#set chords(major-seventh-position: subscript, interval-number-subscript: superscript)
#part(voice, name: "")[ #chords[ Fmaj7 s4 Cmaj9 s4 ] r1 |. ]
```

In minor and augmented chords, `minor-major`, `minor-major-position`,
`minor-triangle-seven` and `minor-major-extended` do the same, and
`minor-major-parentheses` puts the mark in parentheses (Cm(maj7)):

```rastrum
#set chords(minor-major: triangle, minor-major-position: superscript, minor-major-parentheses: off, minor-major-extended: explicit)
#part(voice, name: "")[ #chords[ Cm(maj7) s4 Cm(maj9) s4 Caug(maj7) s4 Ebm(maj7) s4 ] r1 |. ]
```

== Alterations
<alterations>
Alterations (♭9, ♯11) and added notes are raised by default
(`alterations-position`). Two or more are `stacked`, highest on top, or
`linear` (`alterations`). Stacked, they are centred on the root or sit on its
baseline (`alterations-stack: center`, `bottom`), left aligned or centred
(`alterations-align`):

```rastrum
#part(voice, name: "")[ #chords[ C7(b9) s4 C7(b9,#11) s4 Bbmaj7(#9,#11)/F s4 G13(b9,#11) s4 ] r1 |. ]
```

```rastrum
#set chords(alterations-stack: bottom, alterations-align: center)
#part(voice, name: "")[ #chords[ C7(b9) s4 C7(b9,#11) s4 Bbmaj7(#9,#11)/F s4 G13(b9,#11) s4 ] r1 |. ]
```

In a row, `alteration-separator` puts a `space` between them or a comma
(`comma-unaltered` when an unaltered note is added, `comma-additions` when any
note is added, `comma` always). `alteration-accidental` writes the accidental
`before` or `after` the number, and `alteration-accidentals` writes `symbols`,
`plus-minus` or `plus-flat`. `alteration-parentheses` puts them in parentheses
`always`, for `multiple` alterations, or `never`:

```rastrum
#set chords(alterations: linear, alteration-separator: comma, alteration-accidentals: plus-flat, alteration-parentheses: multiple)
#part(voice, name: "")[ #chords[ C7(b9) s4 C7(b5,#9) s4 C7(9,11) s4 Abm7b5 s4 ] r1 |. ]
```

```rastrum
#set chords(alterations: linear, alterations-position: baseline, alteration-accidental: after, alteration-parentheses: never)
#part(voice, name: "")[ #chords[ G7(b9) s4 C7(b5,#9) s4 Abm7b5 s4 F7(#11) s4 ] r1 |. ]
```

`add` chooses where the word `add` goes: `always`, `implicit` (left out in
chords that have a sixth or seventh) or `never`. `omit-text` is the word for
omitted notes (`omit`, `no`), and `add-case` writes both in `lower` case or
`upper` (small capitals):

```rastrum
#set chords(add: implicit, omit-text: "no", add-case: upper)
#part(voice, name: "")[ #chords[ Cadd9 s4 C7add13 s4 C(no3) s4 C7(add11,add13) s4 ] r1 |. ]
```

== Altered dominants
<altered-dominants>
`alt` decides which dominant chords are written `alt` instead of their
alterations: `double-both` (both fifths and both ninths altered),
`double-either` (both fifths or both ninths, and the other altered),
`single-both` (an altered fifth and an altered ninth) or `never`. A symbol
written with `alt` is always drawn so. `alt-text` is its text, `alt-position`
its position, and `alt-parentheses` puts it in parentheses:

```rastrum
#part(voice, name: "")[ #chords[ C7(b5,#5,b9,#9) s4 C7(b5,b9,#9) s4 C7(#5,#9) s4 C7alt s4 ] r1 |. ]
```

```rastrum
#set chords(alt: single-both, alt-text: "alt", alt-position: superscript, alt-parentheses: on)
#part(voice, name: "")[ #chords[ C7(b5,#5,b9,#9) s4 C7(b5,b9,#9) s4 C7(#5,#9) s4 C7alt s4 ] r1 |. ]
```

== Bass notes and polychords
<bass-notes-and-polychords>
`bass-separator` puts a `slash` between a chord and its bass note, or `text`
(the word in `bass-text`). `bass-arrangement` sets them `linear` (C/E),
`stacked` over a line or `diagonal`. A chord that comes again over a new bass
shows only the new bass (`repeated-bass: bass-only`), when the chord before is
within `repeated-bass-within` bars or beats (`repeated-bass-unit`);
`repeated-bass: full` always writes the whole chord:

```rastrum
#part(voice, name: "")[ #chords[ C s4 C/B s4 C/Bb s4 F/A s4 ] r1 |. ]
```

```rastrum
#set chords(bass-arrangement: stacked, repeated-bass: full)
#part(voice, name: "")[ #chords[ C s4 C/B s4 C/Bb s4 F/A s4 ] r1 |. ]
```

```rastrum
#set chords(bass-arrangement: diagonal, bass-separator: text)
#part(voice, name: "")[ #chords[ C/E s2 Am7/G s2 ] r1 |. ]
```

Polychords (`D|C`) are `stacked`, `diagonal` or `linear` (`polychords`).
`stacked-align` lines up stacked bass notes and polychords with the rest of
the line at their `bottom`, `middle` or `top`:

```rastrum
#set chords(stacked-align: middle)
#part(voice, name: "")[ #chords[ C s4 Ab|Eb s4 D|C s4 F#|C s4 ] r1 |. ]
```

```rastrum
#set chords(polychords: diagonal)
#part(voice, name: "")[ #chords[ C s4 Ab|Eb s4 D|C s4 F#|C s4 ] r1 |. ]
```

== Modes and scales
<modes-and-scales>
`mode-case` writes mode names: `modes-title` (Phryg., but mel. min.), `title`
or `lower`. `mode-period` ends abbreviations with a period, `mode-position`
places the name, and `mode-gap` is the gap after the root:

```rastrum
#part(voice, name: "")[ #chords[ C phrygian s4 C melodic minor s4 F mixolydian s4 G lydian s4 ] r1 |. ]
```

```rastrum
#set chords(mode-case: lower, mode-period: off, mode-position: baseline)
#part(voice, name: "")[ #chords[ C phrygian s4 C melodic minor s4 F mixolydian s4 G lydian s4 ] r1 |. ]
```

== Parentheses
<parentheses>
A symbol written in parentheses (`(C7)`) gets parentheses as tall as the
symbol, `paren-height` times its height, `paren-gap` from it.
`paren-scale-linear: off` makes them as tall as the root unless the symbol
has stacked alterations. `paren-suppress` leaves out the parentheses round its
alterations: of the `final` chord (of a polychord), of the final chord when
nothing follows them (`final-closing`), of `all` chords, `all-closing`, or
`never`. `paren-bass-alterations` keeps them when a bass note follows:

```rastrum
#part(voice, name: "")[ #chords[ (C7(b9)) s4 (G7(b9,#11)) s4 (C7(b9)/E) s4 (Bb/C) s4 ] r1 |. ]
```

```rastrum
#set chords(paren-suppress: never, paren-height: 1.3, paren-gap: 0.3)
#part(voice, name: "")[ #chords[ (C7(b9)) s4 (G7(b9,#11)) s4 (C7(b9)/E) s4 (Bb/C) s4 ] r1 |. ]
```

== Sizes and gaps
<sizes-and-gaps>
`superscript-offset` and `subscript-offset` raise and lower superscripts and
subscripts, drawn at `script-scale` of the root's size; stacked alterations
are drawn at `stack-scale`, `stack-gap` apart. In a row, alterations are
`alteration-gap` apart (`separator-gap` after a comma), and
`alteration-paren-gap` from their parentheses; `alteration-before-gap` comes
before them. `separator-thickness` and `separator-padding` are the line of
stacked bass notes and polychords and its gaps. All are in staff spaces:

```rastrum
#set chords(superscript-offset: 1, script-scale: 0.8, stack-scale: 0.55, stack-gap: 0.1, bass-arrangement: stacked, separator-thickness: 0.2)
#part(voice, name: "")[ #chords[ C7(b9) s4 C7(b9,#11) s4 Abm7b5 s4 C/E s4 ] r1 |. ]
```

= Capo chord symbols
<capo-chord-symbols>
On a fretted part with a capo (`#capo(fret: 2)`), each chord symbol has the
chord shape the player fingers above it, drawn `italic`, `normal` or in
`parentheses` (`capo-style`), at `capo-scale`, `capo-distance` above the
sounding chord and `center`ed on it or `left` aligned (`capo-align`).
`capo-chords: sounding` shows only the sounding chords, and `capo` only the
shapes:

```rastrum
#set tab(show: notation)
#key(e, major)
#part(guitar, name: "")[ #capo(fret: 2) #chords[ E s2 C#m7 s2 | A s2 B7 s2 ] e2 e | e e |. ]
```

= Transposition
<transposition>
Chord symbols name sounding chords, so on a transposing instrument at written
pitch they are transposed with the music, and follow the key signature's
spelling. `transposed-roots` chooses which roots are allowed there and in capo
chords: `all` (the root that suits the key), `no-double` (no double sharps or
flats) or `no-double-uncommon` (no B♯, C♭, E♯ or F♭ either). When respelling
makes the interval from root to bass complex (D♯/G), `bass-interval: simpler`
respells the root (E♭/G) and `complex` keeps it:

```rastrum
#key(e, major)
#chords[ E s2 C#m7 s2 | B7/D# s1 ]
#part(flute, name: "Flute")[ e2 c | b1 |. ]
#part(clarinet, name: "Clarinet in B♭")[ #chords[ E s2 C#m7 s2 | B7/D# s1 ] e2 c | b1 |. ]
```

= Position
<position>
`align` places a symbol at its note: its root at the notehead (`left`, moved by
`offset`), `center`ed on it, or ending at its `right`. Symbols sit
`staff-distance` from the outer staff line, and `protrusion-distance` from
notes and other things that reach out of the staff (with `avoid-collisions`
on). `align-system` keeps a staff's symbols in a system on one line; off, each
goes as close to the staff as it can. Two lines of chord symbols on the same
side of a staff (the staff's own and the system-wide line) are `line-gap`
apart:

```rastrum
#set chords(align-system: off, align: center, staff-distance: 1.5)
#part(voice, name: "")[ #chords[ C s4 Am7 s4 Dm7 s4 G7(b9) s4 ] c'4 a f g |. ]
```

= Style
<style>
Every setting of chord symbols, each linked to its description and default:

#settings-links("chords")

The font and size of chord symbols are `text.chord-font` and `text.chord-size`.
In Typst you can restyle them with
`styles: (chord: (font: "Inter", weight: "bold"))`.

`#show chords: none` leaves out every chord symbol and the room it takes; in
`#set score(…)` or `#set part(…)`, only from that output. `#set chords(system: none)` leaves
out the system-wide line alone.

A bar with a chord symbol is never part of a multi-bar rest. Cues show the
cued part's chord symbols, at cue size, when `cues.chord-symbols` is on: see
#cross-link("/guide/cues.typ", reference: <chord-symbols-in-a-cue>)[Chord symbols in a cue].

To change one symbol, write it as `#chord-symbol(color: red)[C7]`: see
#cross-link("/guide/adjusting.typ", reference: <lyrics-and-chord-symbols>)[Adjusting one object].
