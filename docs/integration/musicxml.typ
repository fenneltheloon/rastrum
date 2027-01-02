#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "MusicXML import and export")

#link("https://www.w3.org/2021/06/musicxml40/")[MusicXML] is the format notation programs
exchange scores in. Rastrum writes MusicXML 4.0, for Dorico, MuseScore,
Sibelius, Finale, practice apps and anything else that reads it, and turns the
files of those programs into source you can edit.

```sh
rastrum import score.musicxml                          # writes score.ras
rastrum compile score.ras -o score.musicxml            # writes MusicXML
```

The editors do both too (#cross-link("/integration/editors.typ")[Other editors]), and so do the
Typst package (#cross-link("/integration/typst.typ", reference: <musicxml-function>)[`musicxml`]
and #cross-link("/integration/typst.typ", reference: <import-score>)[`import-score`])
and the Rust library (`rastrum_core::musicxml::export` and `rastrum_core::musicxml::import`).

= Import
<musicxml-import>
`rastrum import` reads MusicXML of every version, plain (`.musicxml`, `.xml`) or
compressed (`.mxl`), and writes the source a person would: relative octaves,
durations only where they change, tempos and rehearsal marks in one `#global`
for all parts.

```xml
<measure number="1">
  <attributes>
    <divisions>2</divisions>
    <key><fifths>1</fifths></key>
    <time><beats>3</beats><beat-type>4</beat-type></time>
    <transpose><diatonic>-1</diatonic><chromatic>-2</chromatic></transpose>
  </attributes>
  <note><pitch><step>E</step><octave>5</octave></pitch><duration>2</duration><type>quarter</type></note>
  …
```

becomes

```rastrum
#key(F)
#meter(3/4)

#part(clarinet)[
  d4 f8 e d c |
]
```

- #strong[Instruments] are known by the part's name, in English, German, Italian or
  French (`Violino II`, `Klarinette in A`), by its MusicXML sound or by its MIDI
  program. The name printed in the file is kept.
- #strong[Pitches] become concert pitch, as everywhere in Rastrum. A file at
  concert pitch gives a score with `#transpose(concert)`.
- #strong[Accidentals, beams, clefs and octave lines] are written only where
  Rastrum would engrave them otherwise than the file has them.
- #strong[Rhythms] that programs round are made exact: tuplets by their written
  values, and lengths that no note has as the nearest that some do.
- #strong[Words in the same `<direction>`] as a dynamic, a hairpin, a pedal or the end of a
  line are its text: `c4-p"dolce"`, `#dynamic(before: "poco")[<]`, `#ped(after: "sempre")`.
  Words in a direction of their own are staff text, since the file doesn't say
  what they belong to.
- #strong[Everything in the table below] is read as well as written: a score exported and
  imported again is the same music.

The command says what the file has that the source does not, with the first bar
and part where it happens:

```text
$ rastrum import quartet.mxl
wrote quartet.ras
not in the source as in quartet.mxl:
  - 3 tremolos (first in bar 12 of Viola)
```

#strong[Not imported]:

- the #strong[layout]: page and system breaks, spacing, fonts, and the side and
  shape of slurs and stems. Rastrum engraves the music afresh, on the paper size of the file;
- cue-sized and hidden notes, tremolos, quarter tones, and pictures;
- meters that differ between the parts: the first part's is used;
- syllables under a second voice, or on a note inside a slur.

= Export
<musicxml-export>
```sh
rastrum compile score.ras -o score.musicxml
rastrum compile score.ras -o score.mxl                 # compressed
rastrum compile score.ras -f musicxml --part horn1     # one part score
rastrum build score.ras -f musicxml                    # the full score and every part
rastrum compile score.ras -f musicxml --transpose concert
```

`.musicxml` (or `.xml`, its older name) is plain text; `.mxl` is the same file
zipped, with everything a program needs to open it. All the options that choose
what is engraved apply: `--part`, `--only`, `--movement`, `--template`,
`--transpose`, `--set`.

A MusicXML file holds one movement. A work with
#cross-link("/guide/movements.typ")[movements] gives a file for each, named after
the movement's label or title: `score-1-allegro.musicxml`,
`score-2-adagio.musicxml`. With `--movement adagio` it is one file, named as
you say.

= What is written
<what-is-written>
The file has what the score shows, as it shows it: transposing instruments
in their written pitch with their transposition, or at concert pitch if the
score is; cues as cue notes; stems and beams as Rastrum engraves them.
Positions, spacing and system breaks are left to the program that reads the
file, except the breaks you write.

#table(
  columns: 2,
  table.header([In the score], [In MusicXML]),
  [parts, staves and voices],
  [a part for each player, with its name, abbreviation and bracket; its staves and voices. The players of a #cross-link("/layout/condensing.typ")[condensed] score each have a part],
  [instruments and doublings],
  [an instrument sound, a MIDI program, and the change of instrument where it is taken up],
  [notes and rests],
  [pitch, value, tuplets, ties, accidentals (cautionary ones in parentheses too), noteheads and shape notes, colours, grace notes],
  [articulations, ornaments, bowings, fingerings],
  [their own elements; signs that MusicXML has no element for by their SMuFL name],
  [slurs, slides, glissandos, vibrato, lines],
  [the same, with dashed, dotted and wavy styles],
  [dynamics and hairpins],
  [`<dynamics>` and `<wedge>`; _cresc._ and _dim._ as words with dashes; texts in front of them, behind and along them as words, in the same `<direction>` as the mark where they touch it],
  [keys, meters, free meter],
  [with modes, additive meters, common and cut time, `senza misura`],
  [barlines, repeats, endings, segno, coda, _D.C._ and _D.S._],
  [with the jumps that playback follows],
  [bar repeats],
  [written-out music with the repeat sign over it],
  [#cross-link("/layout/parts.typ", reference: <multi-bar-rests>)[multi-bar rests], in part scores],
  [`<multiple-rest>`, with `use-symbols` where they are #cross-link("/layout/parts.typ", reference: <old-style-rests>)[old-style]],
  [tempo, rehearsal marks, texts],
  [with tempo for playback; words that are bold or italic stay so],
  [lyrics],
  [verses, syllables, extenders and elisions],
  [chord symbols],
  [root, quality, bass and every alteration, in each part's transposition],
  [#cross-link("/guide/roman-numerals.typ")[Roman numerals]],
  [`<numeral>` in `<harmony>`, with quality, inversion, alterations, applied chords and the key named before them; the two readings of a pivot chord as two],
  [#cross-link("/guide/figured-bass.typ")[figured bass]],
  [`<figured-bass>` before its note, with the time of each column under a held note, accidentals, strokes, brackets and hold lines],
  [tablature],
  [strings, frets, tuning, capo, bends, hammer-ons, pull-offs],
  [#cross-link("/guide/articulations.typ", reference: <harmonics>)[harmonics]],
  [natural or artificial, with each notehead marked as the stopped note, the touched place or the pitch that sounds],
  [#cross-link("/guide/scordatura.typ")[string tunings]],
  [`<scordatura>` with every string of a bowed instrument, and `<transpose>` where the strings are retuned as a whole. Notes written as fingered on strings that are retuned one by one are given as they sound, since programs play what is written],
  [percussion],
  [unpitched notes, each kit piece an instrument with its MIDI key],
  [divisi and ossias],
  [staves of the part that are shown only for their passages],
  [headers],
  [title, composer, lyricist, arranger, copyright and the others, and as credits on the first page if the page has a size],
)

= Harp and organ
<harp-and-organ-export>
#cross-link("/guide/harp-and-organ.typ", reference: <harp-pedals>)[`#pedals`] is written as
`<harp-pedals>`, the seven pedals in their order on the harp: D C B E F G A.
MusicXML always gives the whole setting, so a change of one pedal is written
with the six that stay as they are, and programs show it as a new diagram. A
change with `show: none` is not written, but counts for the next one.

```xml
<direction placement="below">
  <direction-type>
    <harp-pedals>
      <pedal-tuning><pedal-step>D</pedal-step><pedal-alter>0</pedal-alter></pedal-tuning>
      <pedal-tuning><pedal-step>C</pedal-step><pedal-alter>1</pedal-alter></pedal-tuning>
      …
```

An #cross-link("/guide/harp-and-organ.typ", reference: <organ-staves>)[organ's] brace
(`<part-symbol>`) covers its manual staves only. That also tells programs to give
the pedal staff barlines of its own.

MusicXML has nothing for the levers of a lever harp, for a double bass's extension, for organ registration,
for drawbars or for a whole woodwind diagram. They are written as text at the same place:

- `#levers` as note names;
- `#extension` as it is printed, with its circle;
- `#registration` as one block, a line for each division, with its frame if it
  has one. `placement: system` puts it above the whole system there too;
- `#manual` and `#stops` as they are printed;
- `#stop-jamb` as a list of its knobs, with a `+` before those that are drawn, as
  in the source;
- `#fingering-diagram` as a fingering in words, on its note (`T 123 G♯|12- E♭`);
- `#drawbars` as its digits (`Lower: 00 8080 000`).

= Roman numerals and figured bass
<analysis-export>
A numeral keeps the text it is printed with, beside what it means. `V6/5/V` is
a dominant seventh on the fifth degree in first inversion, applied to a major
chord on the fifth:

```xml
<harmony placement="below" arrangement="horizontal">
  <numeral><numeral-root text="V">5</numeral-root></numeral>
  <kind text="6/5">dominant</kind>
  <inversion>1</inversion>
  <numeral><numeral-root text="V">5</numeral-root></numeral>
  <kind text="">major</kind>
</harmony>
```

A key named in the line (`G: V`) goes with every numeral after it, hidden where
it is not printed. Without one, numerals are in the key of the key signature.
`vi` and `vii` in a minor key are on the raised degrees. A numeral with a plain
`7` is a dominant seventh if it is upper case, except where the key makes it a
major seventh (`I7` and `IV7` in major, `III7` and `VI7` in minor). `It`, `Fr`
and `Ger` stand on the raised fourth degree, and `Cad` on the first.

Quoted words in either line, such as `"T"` or `"tasto solo"`, are written as
text, and so is a key with no numeral after it.

= What is lost
<what-is-lost>
Some of a score has no counterpart in MusicXML, or none that programs read:

- #strong[Set and show rules.] Fonts, sizes and the exact spacing are not written;
  nor are changes that a #cross-link("/layout/rules.typ")[show rule] makes to a text.
  The staff size, page size and main fonts are.
- #strong[The line under a finger] on an accordion's counter-bass row (`c4-c3`), and
  the ring round a harmonica's hole with the slide in. The number is written.
- #strong[The brackets of hand marks] (`#set hand(labels: bracket)`). They are written as r.h.
  and l.h., with the SMuFL name of the sign, on all of the chord.
- #strong[Shift lines] before fingers (`c4-/1`). MusicXML has no element for
  them, so the finger is written without its line.
- #strong[Typst markup] in texts becomes plain words, bold or italic. Pictures and
  computed content are left out.
- #strong[Parts in different meters] (#cross-link("/guide/keys-and-meters.typ")[polymeter]) have
  measures of the same length in every part, since programs need that: a
  measure lasts until the barlines of all parts meet, and the part's own
  barlines inside it are written there.
- #strong[Where a text is along a line] (`along:`). It is written as words at the nearest
  beat, and comes back from an import as a staff text there.
- #strong[Nudges and adjustments] (`dx`, `dy`, `scale`): only colours, hidden
  objects, and the side of the staff are kept.
- #strong[Slashes on a tab staff] under a notation staff are written on the notation
  staff only.

Programs also differ in how much of MusicXML they read. If something is
missing, look for it in the file first: it is text.
