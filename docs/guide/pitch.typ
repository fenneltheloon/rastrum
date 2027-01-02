#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Pitch, octaves and accidentals")

= Pitch names and accidentals
<pitch-names-and-accidentals>
Pitches are the letters `a` to `g`. A letter on its own #strong[follows the key
signature], just as a player reads it: in D major `f` is F♯ and `c` is C♯, and
in B♭ major `b` is B♭.

```rastrum
#key(d, major)
#part(violin)[ d4 e f g | a b c d ]
```

An accidental written after the letter gives the note that alteration instead
of the key's:

#table(
  columns: 3,
  table.header([Write], [Meaning], [Example]),
  [`s` or `#`],
  [sharp],
  [`fs`, `f#`],
  [`f` or `b`],
  [flat],
  [`bf` or `bb` is B♭, `ef` or `eb` is E♭],
  [`ss`, `x` or `##`],
  [double sharp],
  [`fss` or `fx` is F𝄪],
  [`ff` or `bb`],
  [double flat],
  [`eff` or `ebb` is E𝄫],
  [`sss` or `x#`, `fff` or `bbb`],
  [triple sharp, triple flat],
  [`csss`, `bfff`],
  [`n`],
  [natural],
  [`fn` is F♮ in D major],
  [`!`],
  [always print the accidental],
  [`f!`, `fs!`],
  [`?`],
  [cautionary accidental, in parentheses],
  [`bf?`],
)

```rastrum
#part(violin)[ c4 cs css csss | bf bff bfff bn |. ]
```

Both spellings can be mixed freely, so this is the same music. This manual writes
the letters:

```rastrum
#part(violin)[ c4 c# cx cx# | bb bbb bbbb bn |. ]
```

The letters read on from the note's name, so a line of notes can be typed
without leaving the home position. An `s` or `f` means an accidental only right
after a note's name; elsewhere it keeps its other meanings, and a `#` before a
word starts a command (`fs #p`):

- `ff` among notes is F♭. Fortissimo is attached to its note, `g-ff`, or stands in
  a line of dynamics, `#dynamics[ s2 ff ]` (see #cross-link("/guide/dynamics.typ")[Dynamics]).
- `cs4` is a C♯ quarter. A string number is written with `v`: `cv4`, `csv4`, `c4v4`
  (see #cross-link("/guide/tablature.typ")[Tablature]).
- `c s4`, with a space, is a C and a quarter spacer.
- Chord symbols, Roman numerals and figured bass keep the usual `#` and `b`: `F#m7b5`,
  `bVI`, `<#6>`.

The written accidental replaces the key's: in D major `fn` is F♮, `ff` is F♭
and `fs` is F♯. It is never added to it, so `fs` is not F𝄪 in D major. In C
major, or with `#key(none)`, a letter on its own is natural.

Writing the accidental the key already gives (`fs` in D major, `bn` in C major)
plays the same note as the letter on its own, but prints a cautionary
accidental on it, the way a composer writes a courtesy sharp
(`cautionary.written`, see
#cross-link("/layout/accidentals.typ", reference: <accidentals-written-in-the-key>)[Accidentals written in the key]).

Each note stands on its own: a note without an accidental always takes the
key's alteration, whatever came earlier in the bar. To play F♮ twice in a bar
of D major, write `fn` twice. What you write is the pitch, never the accidental
you see: Rastrum works out which accidentals to print from the key signature
and the notes earlier in the bar:

```rastrum
#key(d, major)
#part(violin)[ d4 e f g | fn g f e | d e f! g | f? e d2 ]
```

By default a printed accidental lasts until the end of the bar, and Rastrum
adds cautionary accidentals where common practice expects them (the F♯ in the
second bar above reminds the player of the F natural before it). The duration
rule (common practice, Second Viennese School or modernist) and every kind of
cautionary are style settings: see
#cross-link("/layout/accidentals.typ")[Accidentals and cautionaries].

== Which key a note follows
<which-key-a-note-follows>
- The key in effect where the note is, in that part: a `#key` written in the
  part, at the top level, or in `#global[ … ]`. After a key change the new key
  applies straight away.
- The #strong[concert] key, since all input is in concert pitch. A clarinet in B♭
  in a D major score reads its notes in D major, and Rastrum transposes them;
  instruments printed without a key signature, such as the horn, read them in
  the concert key too.
- Music in a variable (`#let motif = [ f g a ]`) follows the key where it is
  used, so the same variable can sound different in two keys.
- Only note names in music follow the key. The arguments of commands are
  absolute: the tonic in `#key(fs, minor)`, harp pedals in `#pedals(…)`, levers in
  `#levers(…)`,
  string tunings in `#tuning(…)`, `#trill(upper: …)` and chord symbols such
  as `"F7"`. Tab notes (`2v4`) are given by fret, and drum notes by name.

== Converting older scores
<converting-older-scores>
Before this rule, a letter on its own was always natural, whatever the key.
`rastrum migrate` rewrites such a score so that it engraves exactly as before:
in D major an old `f` becomes `fn`, an old `f#` becomes `f` (so that it does not
print a cautionary), and an old `fn`,
which always printed its natural, becomes `fn!`. It converts the main file and
every file it includes, in the full score and the part scores. Run it once
only, since the rewritten file is read the new way. (A project that is pinned to a version is
newer than this rule: there, `migrate` moves it to the version you run.) For scores written in a
Typst document, run `rastrum migrate notes.typ --old-notes`. See
#cross-link("/integration/cli.typ", reference: <rastrum-migrate>)[`rastrum migrate`].

A bar that writes one note both on its own and with the key's own accidental
(`f` and `fs` in D major) is probably from an older score, so Rastrum warns
about it (#cross-link("/reference/diagnostics/warnings.typ", reference: <w0014>)[W0014]):

```rastrum
#key(d, major)
#part(violin)[ d4 fs e f | d1 ]
```

= Relative octaves
<relative-octaves>
Pitches are #strong[relative]. Each note goes to the octave closest to the previous
note, so a scale or melody needs no octave marks at all:

```rastrum
#part(flute)[ c4 d e f | g a b c | b a g f | e d c2 ]
```

`'` moves a note an octave higher than the closest choice, and `,` an octave
lower. Write several for larger jumps (`c''`, `g,,`):

```rastrum
#part(violin)[ c4 c' c, c | g g' g,, g' ]
```

The first note of each staff is placed relative to the middle line of the clef the staff
starts with: B4 for treble clef, D3 for bass clef, C4 for alto clef. That is the instrument's own
clef, or the one of a `#clef` before the first note and any rest:

```rastrum
#part(cello)[ c4 d e f | g1 ]
#part(cello2)[ #clef(tenor) c4 d e f | g1 ]
```

A `#clef` later in the music changes no pitches.
Chords count from their first note, and the next note counts from the chord's
first note.

= Concert pitch
<concert-pitch>
All input is in #strong[concert pitch] (sounding pitch). A clarinet in B♭ and a
violin playing the same notes have the same source. Rastrum transposes the
clarinet part into written pitch for you. See
#cross-link("/guide/instruments.typ")[Instruments and transposition].
