#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Instruments and transposition")

Every part names the instrument its player starts on, with `instrument:` or
through its label (see #cross-link("/guide/parts.typ", reference: <labels>)[Labels]), and a player can change
instrument partway through (see #cross-link("/guide/doublings.typ")[Players and doublings]). The
instrument sets:

- the full and short names, shown before the first system and the ones after
  it (`#set names(show: full)` keeps the full names; `#show names: none` hides
  them)
- the clef (or clefs, for multi-staff instruments)
- the transposition
- the usual range (notes outside it give a warning)
- the number of staff lines
- the family, used for brackets and condensing

```rastrum
#part(clarinet)[ c4 d e f | g1 ]
#part(horn)[ c4 d e f | g1 ]
#part(viola)[ c4 d e f | g1 ]
```

All three parts above are entered at the same concert pitches. The clarinet in
B♭ is written a major second higher, with a key signature to match. The horn in
F is written a fifth higher, without a key signature (the convention for horns).
The viola reads alto clef.

Note names follow the concert key signature (see
#cross-link("/guide/pitch.typ", reference: <which-key-a-note-follows>)[Pitch]): in a D major score, `f` is F♯ for
the clarinet and the horn too, although the clarinet's part is written in E
major and the horn's has no key signature.

Written keys and notes are spelled for easy reading: concert B major on a
clarinet in B♭ is written in D♭ major (five flats) rather than C♯ major (seven
sharps), and a note that would come out as a double sharp or double flat is
respelled. Both are settings of the `transposition` group (see
#cross-link("/layout/accidentals.typ", reference: <transposing-instruments>)[Transposing instruments]).

= Concert-pitch scores
<concert-pitch-scores>
Write `#transpose(concert)` at the top level, pass `--transpose concert` on the
command line, or use `transpose: "concert"` in Typst to engrave every part at
sounding pitch. Octave-transposing instruments, such as piccolo, guitar and
double bass, keep their octave transposition, as is customary. Strings that are
#cross-link("/guide/scordatura.typ", reference: <transposing>)[retuned as a whole], such as a
double bass in solo tuning, follow the same rule.

= Fretted instruments
<fretted-instruments>
Guitars, bass guitar, ukulele, mandolin, banjo, bouzouki and lute also know
their strings. They can be shown as notation, tablature or both, entered either
way, and given other tunings and capos: see #cross-link("/guide/tablature.typ")[Fretted instruments and
tablature].

= Harp and organ
<harp-and-organ>
Harp parts know their pedals: `#pedals` sets them, and every note is checked
against them. Lever harps (`lever-harp`) have `#levers`, string by string, and
`#salzedo` prints Salzedo's harp signs. Organ parts take registrations, stop-jamb diagrams, manual and stop changes, and
drawbar organs (`drawbar-organ`) take drawbar settings. See #cross-link("/guide/harp-and-organ.typ")[Harp and
organ].

= Sketch staves
<sketch-staves>
For a sketch, an exercise, or music not tied to one instrument, use a sketch
staff: `sketch-treble`, `sketch-bass`, `sketch-alto` or `sketch-tenor`. A sketch
staff is a single staff in that clef, at concert pitch. Plain `sketch` starts
from the treble clef and moves to the bass clef, or takes an octave line, where
#cross-link("/guide/clefs.typ", reference: <automatic-clefs>)[the music calls for it]. It has no usual range, so it never gives range warnings, and it
shows no instrument name unless you give the part one.

```rastrum
#part(sketch-treble)[ c''4 d e f | g1 ]
#part(sketch-bass, name: "Bass line")[ c,,4 b a g | c1 ]
```

Music written at the top level of a file with no `#part` blocks goes on a
sketch staff too, in the clef of a `#clef` written before its first note. See
#cross-link("/guide/parts.typ", reference: <music-without-a-part>)[Music without a part].

= The instrument list
<the-instrument-list>
More than a hundred instruments are built in, from the orchestra, bands, jazz,
popular music, choirs and traditions around the world. Run
`rastrum instruments` to search them, or see the
#cross-link("/reference/instruments.typ")[instrument reference].
