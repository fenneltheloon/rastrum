#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Fingering")

A fingering attaches to its note like a dynamic, with no space and no `#`:
`c4-3`. What the number means depends on the instrument playing it: a finger on
piano, a finger or open string on violin, a left-hand finger on guitar, a valve
combination on trumpet, a slide position on trombone. The instrument also
decides where the fingering goes and how it is checked, following common
engraving practice (Gould, #emph[Behind Bars]). One syntax covers them all.

#table(
  columns: 2,
  table.header([Write], [Means]),
  [`c4-3`],
  [finger 3, placed by the instrument's convention],
  [`c4^3` `c4_3`],
  [finger 3 above / below the note],
  [`c1-4-3` or `c1-43`],
  [a substitution on a held note, printed 4⁀3],
  [`c4-x2`],
  [on bowed strings: finger 2 in an extension, x2],
  [`c4-/1`],
  [on strings: finger 1, with a line for the shift to it],
  [`<c-1 e-3 g-5>4`],
  [one finger on each note of a chord],
  [`<c e g>4-135` or `<c e g>4-1-3-5`],
  [the same, written after the chord, lowest note first],
  [`c4-13`],
  [on valved brass: valves 1 and 3],
  [`c4-t`],
  [thumb: thumb position on cello and bass, `T` on brass and guitar],
  [`e4+i` `e4+2`],
  [a right-hand (plucking) finger on a fretted instrument],
  [`c4v3`],
  [play on string 3, printed as a string number],
  [`x8-R` `x-L`],
  [sticking, right and left],
  [`c4^t` `c4_h`],
  [organ pedals: toe above (right foot), heel below (left foot)],
  [`c4-#finger[♭4]`],
  [any other fingering, as text],
  [`c4-#fingering-diagram`, `c4-#fingering-diagram("123 | 1--")`],
  [a woodwind's holes and keys, as a diagram],
)

Fingerings go after the duration and any articulation shorthand, and combine
with the other attached marks in any order: `c4*-3-p^"dolce"` is staccato,
finger 3, #emph[piano] and text.

A run of digits means different things on different instruments, because a
finger is always one digit while a valve combination is several. On piano
`<c e g>4-135` puts 1, 3 and 5 on the chord, and on a single note `c1-43` is the
substitution 4⁀3; on a trumpet `d4-13` is one combination of valves 1 and 3.
After a chord, a fingering gives one finger per note, so it must have as many
fingers as the chord has notes; a substitution inside a chord is written on its
pitch, `<c-4-3 e g>1`. When a player changes instrument with
`#instrument-change(…)`, the fingerings that follow are read for the new
instrument.

A fingering the instrument does not use (a sixth finger on piano, thumb
position on a violin) is printed as written with a warning, so unusual
practice still engraves.

= Keyboard
<keyboard>
Fingers 1–5 go above the notes on the upper staff and below them on the lower
staff, stacked over chords with the highest note's finger on top. `rh` and `lh`
mark which hand plays a note.

```rastrum
#meter(4/4)
#part(piano)[
  #staff[ c'4-1 d-2 e-3 f-1 | <c e g>2-135 c-43 | g4( f-4 e-3 d-2) | c1 rh ]
  #staff[ c,4-5 g'-1 <c, g'>2-51 | c1-1 | <g d' g>2 lh <c e>2-15 | c1 ]
]
```

`#set hand(labels: …)` changes the words to `italian` (m.d., m.s.), `french` or
`german`. With `labels: bracket`, an open bracket stands beside the notes instead:
up from the lowest of them for the right hand, and down from the highest for the
left. Where a hand takes only part of a chord, `#rh(notes: 2)` is its top two
notes and `#lh(notes: 2)` its bottom two.

```rastrum
#set hand(labels: bracket)
#meter(4/4)
#part(piano)[
  #staff[ c'4 e <b, d g>2 #lh(notes: 1) | <c e>4 lh d c2 |. ]
  #staff[ <c, g' e' g>2 #rh(notes: 2) <g g'> | c'1 |. ]
]
```

Organ pedal marks use `t` (toe) and `h` (heel). By convention a mark above the
note is for the right foot and one below for the left, so they always take `^`
or `_`: `c4^t d_h`.

= Bowed strings
<bowed-strings>
Fingers 0–4 go above the note; 0 is an open string. `v` and a string number right
after a note (`g4v4`, or `gv4`) prints the string as a Roman numeral, once for a run of
notes on the same string. `#sul(g)[ … ]` marks a passage to play on one string,
and `#position(3)` prints a position.

```rastrum
#meter(4/4)
#part(violin)[ a4-0 b-1 c-2 d-3 | #position(3) d4-1 e-2 f-3 g-4 | g,4v4 av4-1 bv4-2 c-3 | #sul(g)[ d2-3 e-4 ] |. ]
```

A `/` before the finger draws the line of a shift, `e'4-/1`: see
#cross-link("/guide/fingering.typ", reference: <shifts>)[Shifts and guide fingers].

Cello and double bass have thumb position: `-t` prints the thumb-position sign
on a note (a circle on a stem), and `#position(thumb)` prints #emph[thumb pos.] for a
passage. Many editions write the thumb as `T` or `+` instead:
`#set fingering(thumb: "T")` or `#set fingering(thumb: "+")`.

```rastrum
#meter(4/4)
#part(cello)[ c4-0 d-1 e-3 f-4 | #position(thumb) a'4-t b-1 <a e'>2-t3 |. ]
```

An `x` before a finger marks an extension, where the hand opens to reach a note
without shifting: `fs4-x2` prints x2, for a forward extension to the second
finger, and `-x1` an extension back to the first. In a chord it goes before the
finger it belongs to, `<c g'>4-1x4`. Editions that write it another way can
change what is printed before the finger with
`#set fingering(extension: "ext.")` or `#set fingering(extension: "×")`.

```rastrum
#meter(4/4)
#part(cello)[ e4-1 fs-x2 gs-x4 a-0 | g-4 ef-x1 d2-0 | <ef, c'>2-x14 <d b'>-13 |. ]
```

== Double bass extension
<double-bass-extension>
Many basses have an extension that takes the E string down to C, or to B. The
player sets it before a low passage: each closer stops the string at one note,
which then sounds as the open string. `#extension(d)` marks such a change, with
the note the string is set to in a circle. The notes are `e`, `ef`, `d`, `df`,
`c` and `b`.

`#extension(auto)` works the changes out from the notes. Each goes in the rest
before the low notes that need it, and sets the string to the lowest note until
the next rest that is long enough for a change. An E after that sets it back to
E, and music that needs neither leaves it alone. The string starts at E.

```rastrum
#meter(4/4)
#part(double-bass)[ #extension(auto) g,4 a b r | d,2 e | r4 g2 a4 | r2 r4 c,8 d | ef2 r | r4 e2. |. ]
```

A change needs a quarter rest; `#set extension(rest: 0.5)` lets it go in an
eighth rest too. `auto` goes on until the next `#extension`, so you can write a
change yourself and then `#extension(auto)` to go on from there. After a written
change, a note below its setting gives a warning.

`#set extension(style: x)` prints xD instead of the circle. For an extension that
has only one closer, or a machine, `style: open-closed` prints xO where it opens
and xC where it closes at E. `placement: above` or `below` chooses the side.

With `#tuning(preset: c-extension)` or `b-extension` the bass
#cross-link("/guide/scordatura.typ", reference: <double-bass>)[has an extension] for the whole
part: its low notes are in range, and its harmonics are known. In solo tuning the
notes of `#extension` are the ones the player fingers.

= Fretted instruments
<fretted-instruments>
Left-hand fingers (0–4, and `t` for the thumb) stand left of the note, the
classical guitar convention. Right-hand fingers are written with `+`: the
letters `p i m a c` (thumb to little finger), or the numbers `+1` to `+5`; they
print as written, in italic, above the note. A note's string, `c4v3`, prints as
a circled number when the part shows notation without tablature (with a tab
staff, the tab already tells the string).

```rastrum
#meter(4/4)
#part(guitar)[
  #tab(show: notation)
  e4+p-0 g+i-2 b+m-0 e+a-0 | <e,,-0 b'-2 e-3 gs-1>1 | #barre(5)[ a,4v6 c-4 e-3 a ] | e'4v2 b2v3 r4 |.
]
```

Fingering and tablature work together. `-0` asks for the note on an open string
when one sounds it, and `#barre(5)[ … ]` prints C V over the music and steers the
choice of frets to the fifth fret, like `#position(fret: 5)`. `#position(5)`
prints V and steers the same way; `#position(fret: 5)` steers without printing.

When a part has both staves, the notation has the fingering. A tab staff alone
prints the right hand above the staff, outside stems and beams, or below it for
a lower voice. The left hand is left out unless you ask for it:
`#set fingering(tab: beside)` prints small fingers next to the fret numbers, and
`tab: above` or `tab: below` puts them outside the staff.

```rastrum
#set fingering(tab: beside)
#meter(4/4)
#part(guitar)[
  #tab(show: tab)
  3v5 8+p-3 2v4+i-2 0v3+m-0 1v2+a-1 0v1 4+a-0 1v2+m-1 | <3v5 2v4 0v3 1v2>1+pima |.
]
```

A shift line would look like a slide on a tab staff, so only the finger prints
there.

= Shifts and guide fingers
<shifts>
On bowed and fretted instruments, `/` before a finger shows that the hand shifts
to it, or that a guide finger stays on its string: `c4-/1`, `c4^/1`, `c4_/1`.
After a chord it goes before each finger that has a line, `<c e>4-/1/2` or
`<c e>4-1/2`.

```rastrum
#meter(4/4)
#part(violin)[ d8-1 e-/1 f-2 g-3 a4-1 e'-/1 | d4-3 g,-/1 a2-2 |. ]
#part(guitar)[
  #tab(show: notation)
  e8-1 g-/1 a-3 g-1 <e c'>4-12 <g ef'>-/1/2 | a4-1 c-3 g-/1 r |.
]
```

The line leans the way the pitch goes. It joins the two fingerings where they
are near each other, and otherwise is a short line before the second, which is
also what it is at the start of a system and after a note without a fingering.
On a fretted instrument the pitch it goes by is that of the last note the same
finger played, for a guide finger may rest while others play; elsewhere it is
the note before.

`#set fingering(shift: short)` always gives the short line, and `shift: line`
joins the fingerings at any distance. `shift-length` and `shift-thickness` set
its size. For a slide that is heard, write
#cross-link("/guide/tablature.typ", reference: <playing-techniques>)[a glissando or slide]
between the notes instead.

= Brass
<brass>
On valved brass a fingering is a valve combination, printed 1–3 by default
(see `fingering.valves` below). `t` is a thumb valve, `T1` on horn. On trombone
the numbers are slide positions 1–7; an inflected position is text,
`c-#finger[♭6]`.

```rastrum
#meter(4/4)
#part(trumpet)[ c4-0 d-13 e-12 f-1 ]
#part(horn)[ c4-t1 d-t e-12 f-1 ]
#part(trombone)[ f,4-1 g-4 a-2 bf-1 | c-#finger[♭6] d-5 e-4 f-1 ]
```

= Woodwinds
<woodwinds>
Most woodwind parts have no fingerings: the player knows them. The ones to give
are those of multiphonics, microtones and special tone colours (Gould, p. 258),
and those of teaching music. Write a short one as text, `c4^#finger[T + 1]`, and
any other as a diagram with `#fingering-diagram`: the holes and keys of the
instrument, filled where they are pressed. On its own it is the note's basic
fingering.

```rastrum
#meter(4/4)
#part(flute)[ f2-#fingering-diagram g-#fingering-diagram | a-#fingering-diagram c-#fingering-diagram |. ]
#part(clarinet)[ c2-#fingering-diagram d-#fingering-diagram | ef-#fingering-diagram f-#fingering-diagram |. ]
```

The fingering is that of the note the player reads, so a clarinet's or a
saxophone's is right in a score at concert pitch too. A note beyond the usual
range has none, and Rastrum then asks you to write it. A diagram attaches like a fingering: `c4-#fingering-diagram`,
`c4^#fingering-diagram` above the staff, `c4_#fingering-diagram` below it.

== Other fingerings
<woodwind-fingerings>
Write any other fingering in the order of the diagram, from the top of the
instrument: the keys and holes of the left hand, a `|`, and those of the right.

```rastrum
#meter(4/4)
#part(oboe)[
  c2-#fingering-diagram("1-- | 1--") c-#fingering-diagram("12- | --- C")
  | d1-#fingering-diagram("023 | 123 C#") |.
]
#part(bassoon)[
  c2-#fingering-diagram("W 123 | ---") fs,-#fingering-diagram("W ¼23 | F# 123 F")
  | bf1-#fingering-diagram("b 123 | 12 Bb -") |.
]
```

#table(
  columns: 2,
  table.header([Write], [Means]),
  [`123 | 12-`],
  [the left hand's three holes and the first two of the right; `-` is an open hole, and may be left out],
  [`¼23` `½23` `¾23`],
  [a quarter, half or three quarters of hole 1 is covered; `1/23` is the same as `½23`],
  [`-0-`],
  [the ring of hole 2 is down, and the hole in it open; `2o` is the same],
  [`023`],
  [on an oboe or a low clarinet, the first finger is on the half-hole plate],
  [`T`],
  [the left thumb: its hole on clarinets and recorders (`t` or `T/` half covers it), its key on flutes and saxophones],
  [`G#` `Eb`],
  [a key, with the hand that presses it: `123 G# | 12- Eb`],
  [`| 123`],
  [nothing in the left hand],
)

The notation, the arrangement of the keys and the basic fingerings are those of
the #link("https://www.wfg.woodwind.org/")[Woodwind Fingering Guide] by Timothy
Reichard, which has charts of alternate, trill and quarter-tone fingerings to
copy from.

Keys that lie together, such as those of the left little finger, are drawn
together when one of them is pressed, and the others are left empty. The
instrument also decides how the diagram runs: along the staff for flutes, and
one hole under the other for the other woodwinds, as Gould recommends. What is
above the holes of the one is on the right in the other.

== The keys
<woodwind-keys>
A key named after a note takes any spelling of it: `G#`, `gs` and `Ab` are one
key. Write them where they are in the diagram, for two keys of a hand can have
the same name: on an oboe, `1 B 23` is the trill key and `123 B` the low B. The
table has them in their order, with other names in parentheses.

#table(
  columns: 3,
  table.header([Instrument], [Left hand], [Right hand]),
  [flute, alto flute, bass flute],
  [`Bb` `T` (`B`) 1 2 3 `G#`],
  [`Bb` `C#` 1 `D` (`tr1`) 2 `D#` (`tr2`) 3 `Eb` `gizmo` `B` `C` `C#`],
  [piccolo],
  [as the flute],
  [`Bb` `C#` 1 `D` 2 `D#` 3 `Eb`, and `X` for the closed end],
  [oboe, oboe d'amore, English horn],
  [`III` `I` `II` 1 `B` `D` 2 `C#` 3 `G#` `Eb` `B` `Bb` `F`],
  [`A` `G#` 1 `D` 2 `F` `c` (`banana`) 3 `C` `C#` `Eb`],
  [clarinets],
  [`R` (register key) `T` `A` `G#` 1 2 `Eb` 3 `E` `F` `F#` `C#` `G#`],
  [`side1` `side2` `side3` `side4` 1 2 `B` 3 `E` `F` `F#` `G#`],
  [alto, bass and lower clarinets],
  [also `D` with the little finger],
  [also `D` `C#` `C` with the thumb, `Eb` `D` with the little finger],
  [bassoon],
  [`d` `b` `a` (flick keys) `C#` `W` (whisper key) `Bb` `B` `C` `D` `e` 1 `eb` 2 3 `Eb` `C#`],
  [`Bb` `E` `F#` `G#` 1 2 `Bb` 3 `F` `F#` `G#`],
  [contrabassoon],
  [as the bassoon, with `eb` after 2, and `A` with the little finger],
  [as the bassoon],
  [saxophones],
  [`T` (`oct`) `Eb` `D` `F` (palm keys) `f` (`frontF`) 1 `Bb` (`bis`) 2 3 `G#` `C#` `B` `Bb`; baritone also `A` with the thumb],
  [`E` `C` `Bb` (`sideE` `sideC` `sideBb`) 1 `f#` (`highF#`) 2 `F#` 3 `Eb` `C`],
  [recorders],
  [`^` (the window) `T` 1 2 3],
  [4 5 6 7, and `X` for the closed end; `6/` and `7/` cover the lower one of a double hole],
)

Any other name is printed as written, with a warning if the instrument's keys are
listed here. Other wind instruments have three holes for each hand and print
the names of their keys.

== Direction and size
<woodwind-diagram-style>
The diagrams of a staff stand in one line above or below it, and wide ones move
their notes apart. `#set fingering-diagram(…)` changes them all, and
`direction` and `placement` in the command change one:

```rastrum
#set fingering-diagram(direction: horizontal, scale: 1.2)
#part(alto-sax)[
  bf1-#fingering-diagram
  | f-#fingering-diagram("T 123 | 123 Eb", direction: vertical) |.
]
```

= Harmonica
<harmonica>
The number is the hole, with `b` for blow or `d` for draw after it: `c4-4b`,
`d4-4d`. Each `'` is a semitone of a bend, `o` an overblow or overdraw, and `s`
the slide of a chromatic harmonica, which puts the hole in a ring. After a
chord, give one hole for each note, `<c e g>4-4b-5b-6b`.

```rastrum
#meter(4/4)
#part(harmonica)[ c4-4b d-4d e-5b f-5d | g-6b bf-6bo fs-6d af-10b'' | <c, e g>2-4b-5b-6b cs4-4bs ds-5ds |. ]
```

They go below the staff, with an arrow up for blow and down for draw. Books
differ here: `#set fingering(harmonica: signs)` prints +4 and −4, and
`harmonica: letters` prints 4B and 4D.

= Accordion
<accordion>
The right hand has a keyboard's fingers. On the lower staff, the left hand's
chord buttons go above the staff as letters, in the notation of the American
Accordionists' Association: `-M` major, `-m` minor, `-7` seventh and `-dim`
diminished (printed d). Fingers go below. A `c` before the finger puts it on the
counter-bass row, which prints a line under it: `e4-c3`. One note can have both,
`g4-M-2`. Print a letter only where the chord changes, as is usual.

`bellows-open` and `bellows-close` after a note mark the bellows. For a bass solo
without chords, write the text: `c4^"B.S."`.

```rastrum
#meter(4/4)
#part(accordion)[
  #staff[ e4-1 bellows-open g-2 c-5 b-4 | a-3 bellows-close c-5 b2-4 | c1 |. ]
  #staff[ c4-4 g'-M g-7-3 g-dim | e,-c3 a'-m b,-c2 g'-M | c,1-4 |. ]
]
```

= Harp and percussion
<harp-and-percussion>
Harp
fingers are 1–4 (harpists do not use the little finger). Marimba, vibraphone
and the other pitched percussion take mallet numbers 1–4 and sticking `R` and
`L`; unpitched percussion takes sticking.

```rastrum
#meter(4/4)
#part(snare)[ x8-R x-L x-R x-R x4-L x ]
```

= Another instrument's fingering
<fingering-kind>
A sketch staff, or an instrument that none of the sections above covers, has no
convention, so its fingerings go above the notes, unchecked.
`#set fingering(kind: …)` reads them as another kind of instrument's, with its
checks, places and signs. At the top of the file it is for the whole score. In a
part it is for the notes after it, to the end of the part, staff or voice it is
written in:

```rastrum
#meter(4/4)
#part(sketch-treble1, name: "Guitar")[ #set fingering(kind: fretted) e4-0 g+i-3 <c e>2-12 |. ]
#part(sketch-treble2, name: "Trumpet")[ #set fingering(kind: valves) c4-0 d-13 e-12 f-1 |. ]
```

The kinds are `keyboard`, `bowed`, `fretted`, `harp`, `valves`, `slide`,
`woodwind`, `mallets`, `sticking`, `harmonica` and `accordion-bass`. `any` prints
fingerings as written, without checks, on any instrument, and `auto` goes back to
the instrument's own.

= Text fingerings
<text-fingerings>
`#fingering[…]` (or `#finger[…]`) prints anything as a fingering. It attaches
like the shorthand, `c4-#finger[…]`, `c4^#finger[…]`, `c4_#finger[…]`, and
takes `placement` (`auto`, `above`, `below`, `left`, `right`), `editorial: true`
for an editor's suggestion in parentheses, `shift: true` for a shift line, and Typst `text()` arguments.

= Styling
<styling>
Each kind of mark is an #cross-link("/reference/elements.typ")[element] that set and show
rules reach:

#table(
  columns: 3,
  table.header([Element], [Covers], [Settings]),
  [`fingering`],
  [fingers, substitutions, valves, positions, sticking],
  [`kind`, `placement`, `size`, `gap`, `stack-gap`, `substitution`, `valves`, `editorial`, `thumb`, `extension`, `harmonica`, `tab`, `shift`, `shift-length`, `shift-thickness`],
  [`fingering-diagram`],
  [`#fingering-diagram("…")`],
  [`direction`, `placement`, `scale`, `gap`],
  [`extension`],
  [`#extension(d)`, `#extension(auto)`],
  [`style`, `rest`],
  [`pluck`],
  [right-hand fingers],
  [`placement`, `style`, `pinky`],
  [`string-number`],
  [`s3`],
  [`show`, `style`, `placement`],
  [`position`],
  [`#position(3)`],
  [`style`],
  [`barre`],
  [`#barre(5)[ … ]`],
  [`label`, `line`],
  [`sul`],
  [`#sul(g)[ … ]`],
  [`style`],
  [`hand`],
  [`rh`, `lh`],
  [`labels`, `bracket-length`, `bracket-hook`, `bracket-thickness`],
)

```rastrum
#set fingering(valves: stacked)
#set hand(labels: italian)
#show fingering: set text(fill: blue)
#meter(4/4)
#part(trumpet)[ c4-0 d-13 e-12 f-123 ]
#part(piano)[ c'4-1 rh d-2 e-3 f-1 ]
```

Fingerings are often left out of a conductor's score; a show rule in the
score's settings does that, and the part scores keep them:

```text
#show score: it => { show fingering: none; it }
```

See the #cross-link("/reference/playing/fingering.typ")[reference] for every setting.
