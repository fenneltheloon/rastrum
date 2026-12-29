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
  [`c4s3`],
  [play on string 3, printed as a string number],
  [`x8-R` `x-L`],
  [sticking, right and left],
  [`c4^t` `c4_h`],
  [organ pedals: toe above (right foot), heel below (left foot)],
  [`c4-#finger[♭4]`],
  [any other fingering, as text],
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
#time(4/4)
#part(piano)[
  #staff[ c'4-1 d-2 e-3 f-1 | <c e g>2-135 c-43 | g4( f-4 e-3 d-2) | c1 rh ]
  #staff[ c,4-5 g'-1 <c, g'>2-51 | c1-1 | <g d' g>2 lh <c e>2-15 | c1 ]
]
```

Organ pedal marks use `t` (toe) and `h` (heel). By convention a mark above the
note is for the right foot and one below for the left, so they always take `^`
or `_`: `c4^t d_h`.

= Bowed strings
<bowed-strings>
Fingers 0–4 go above the note; 0 is an open string. `s` and a string number
after a note's duration (`g4s4`), or after a `-` (`g-s4`), prints the string as a Roman numeral, once for a run of
notes on the same string. `#sul(g)[ … ]` marks a passage to play on one string,
and `#position(3)` prints a position.

```rastrum
#time(4/4)
#part(violin)[ a4-0 b-1 c-2 d-3 | #position(3) d4-1 e-2 f-3 g-4 | g,4s4 a-s4-1 b-s4-2 c-3 | #sul(g)[ d2-3 e-4 ] |. ]
```

Cello and double bass have thumb position: `-t` prints the thumb-position sign
on a note (a circle on a stem), and `#position(thumb)` prints #emph[thumb pos.] for a
passage. Many editions write the thumb as `T` or `+` instead:
`#set fingering(thumb: "T")` or `#set fingering(thumb: "+")`.

```rastrum
#time(4/4)
#part(cello)[ c4-0 d-1 e-3 f-4 | #position(thumb) a'4-t b-1 <a e'>2-t3 |. ]
```

= Fretted instruments
<fretted-instruments>
Left-hand fingers (0–4, and `t` for the thumb) stand left of the note, the
classical guitar convention. Right-hand fingers are written with `+`: the
letters `p i m a c` (thumb to little finger), or the numbers `+1` to `+5`; they
print as written, in italic, above the note. A note's string, `c4s3`, prints as
a circled number when the part shows notation without tablature (with a tab
staff, the tab already tells the string).

```rastrum
#time(4/4)
#part(guitar)[
  #tab(show: notation)
  e4+p-0 g+i-2 b+m-0 e+a-0 | <e,,-0 b'-2 e-3 gs-1>1 | #barre(5)[ a,4s6 c-4 e-3 a ] | e'4s2 b2s3 r4 |.
]
```

Fingering and tablature work together. `-0` asks for the note on an open string
when one sounds it, and `#barre(5)[ … ]` prints C V over the music and steers the
choice of frets to the fifth fret, like `#position(fret: 5)`. `#position(5)`
prints V and steers the same way; `#position(fret: 5)` steers without printing.

= Brass
<brass>
On valved brass a fingering is a valve combination, printed 1–3 by default
(see `fingering.valves` below). `t` is a thumb valve, `T1` on horn. On trombone
the numbers are slide positions 1–7; an inflected position is text,
`c-#finger[♭6]`.

```rastrum
#time(4/4)
#part(trumpet)[ c4-0 d-13 e-12 f-1 ]
#part(horn)[ c4-t1 d-t e-12 f-1 ]
#part(trombone)[ f,4-1 g-4 a-2 bf-1 | c-#finger[♭6] d-5 e-4 f-1 ]
```

= Woodwinds, harp and percussion
<woodwinds-harp-and-percussion>
Woodwind alternate fingerings are text, written with `#fingering` (or
`#finger`), and styled like any other fingering: `c4^#finger[T + 1]`. Harp
fingers are 1–4 (harpists do not use the little finger). Marimba, vibraphone
and the other pitched percussion take mallet numbers 1–4 and sticking `R` and
`L`; unpitched percussion takes sticking.

```rastrum
#time(4/4)
#part(snare)[ x8-R x-L x-R x-R x4-L x ]
```

= Text fingerings
<text-fingerings>
`#fingering[…]` (or `#finger[…]`) prints anything as a fingering. It attaches
like the shorthand, `c4-#finger[…]`, `c4^#finger[…]`, `c4_#finger[…]`, and
takes `placement` (`auto`, `above`, `below`, `left`, `right`), `editorial: true`
for an editor's suggestion in parentheses, and Typst `text()` arguments.

= Styling
<styling>
Each kind of mark is an #cross-link("/reference/elements.typ")[element] that set and show
rules reach:

#table(
  columns: 3,
  table.header([Element], [Covers], [Settings]),
  [`fingering`],
  [fingers, substitutions, valves, positions, sticking],
  [`placement`, `size`, `gap`, `stack-gap`, `substitution`, `valves`, `editorial`, `thumb`],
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
  [`labels`],
)

```rastrum
#set fingering(valves: stacked)
#set hand(labels: italian)
#show fingering: set text(fill: blue)
#time(4/4)
#part(trumpet)[ c4-0 d-13 e-12 f-123 ]
#part(piano)[ c'4-1 rh d-2 e-3 f-1 ]
```

Fingerings are often left out of a conductor's score; a show rule in the
score's settings does that, and the part scores keep them:

```text
#show score: it => { show fingering: none; it }
```

See the #cross-link("/reference/style.typ", reference: <fingering-fingering>)[style reference] for every setting.
