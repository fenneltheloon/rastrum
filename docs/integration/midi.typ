#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "MIDI import and export")

A MIDI file says which keys are struck, when and how hard. Sequencers, samplers,
practice apps and notation programs all read and write them. Rastrum writes a
score as it sounds, and turns a MIDI file into source you can edit.

```sh
rastrum compile score.ras -o score.mid
rastrum compile score.ras -f mid --part horn1     # one part
rastrum build score.ras -f mid                    # everyone together, and every part
rastrum import recording.mid                      # writes recording.ras
```

The editors export too (#cross-link("/integration/editors.typ")[Other editors]), and so do the
Typst package (#cross-link("/integration/typst.typ", reference: <midi-function>)[`midi`])
and the Rust library (`rastrum_core::midi::export` and `rastrum_core::midi::import`).

To take a score to another notation program, use
#cross-link("/integration/musicxml.typ")[MusicXML] if it reads that: it holds the notation, and
MIDI holds only the sound.

= Export
<midi-export>
The file is a Standard MIDI File of type 1: a track for the tempos, meters, keys
and rehearsal marks, and one for each player, with 960 ticks to a quarter note.
All the options that choose what is engraved apply: `--part`, `--only`,
`--movement`, `--set`. A work with #cross-link("/guide/movements.typ")[movements] gives a file
for each, such as `score-1-allegro.mid`.

#table(
  columns: 2,
  table.header([In the score], [In the MIDI file]),
  [notes],
  [at the pitch they sound: transposing instruments, octave clefs, _ottava_ lines and harmonics are taken into account. Tied notes are one],
  [instruments and doublings],
  [General MIDI programs, on a channel for each player. #cross-link("/guide/percussion.typ")[Drums] are on channel 10 with their General MIDI keys],
  [repeats, endings, _D.C._, _D.S._, _Fine_, _Coda_, bar repeats],
  [played out in order; a repeat inside a _D.C._ or _D.S._ is not taken again],
  [tempo marks],
  [their number. Without one, a word such as _Allegro_ or _Andante_ gives a usual tempo, and a score that says nothing goes at 120],
  [fermatas],
  [a slower tempo while the note is held: half as fast, or more or less for long and short ones],
  [dynamics and hairpins],
  [velocities from 16 (_ppp_) over 80 (_mf_) to 120 (_fff_), and in between under a hairpin. On instruments that can swell, a held note grows and fades by the expression controller (CC 11)],
  [articulations],
  [staccato and staccatissimo shorten a note, marcato a little; accents are struck harder],
  [ornaments, grace notes, spread chords],
  [trills, turns and mordents are played out; grace notes are on the beat],
  [pedal lines],
  [the damper pedal (CC 64)],
  [_pizz._ and _arco_],
  [a change of program on string instruments],
  [lyrics],
  [syllables where they are sung, each verse in its time through the repeat],
)

More than fifteen pitched players are more than a MIDI file has channels for. Players of
the same instrument then share a channel, and any beyond that go to a second port.

#strong[Not played]: gradual changes of tempo (_rit._, _accel._), swing, slides,
glissandos and bends, chord symbols and slashes, cues, and ossias.

= Import
<midi-import>
`rastrum import` reads files of every type and writes a score with a part for
each player. What the file does not say is worked out from the notes:

- #strong[Parts.] A track is a part, or each channel of a track that has several.
  Its instrument comes from the track's name (`Violin II`, `Clarinet in Bb`), or from
  its sound; an ensemble sound, such as Strings, becomes the instrument its range fits. The two
  tracks of a piano's hands become one part, and a keyboard part in a single track is divided between
  the hands.
- #strong[Rhythm.] Each beat is divided as its notes fit best, in halves,
  quarters, or as a triplet, quintuplet and so on. Notes that cross a beat
  that has to be seen are tied. Short gaps between notes, as sequencers leave
  them, are not written as rests, and notes that all sound for a part of their
  length are written with the whole of it.
- #strong[Voices.] Notes that overlap are written in up to four voices on a staff.
- #strong[Spelling.] Accidentals follow the key: raised notes in rising lines, lowered ones in
  falling lines, and the raised leading note of a minor key. If the file has no
  key signature, or only a C major that its notes do not fit, the key that fits
  them best is used.
- #strong[Dynamics] are written if the velocities are those a notation
  program gives them. Velocities as played by hand are left out.
- #strong[Also read]: meters, a pickup bar, tempos that last a bar or more, lyrics, markers (as rehearsal marks, unless there is one every bar or so), title and copyright.

The command says what it had to guess and what it left out.

For example, a file with these notes in one piano track, a quarter note long each but for the last,

```
C5 E5 G5 C6   over   C3 — — G3
```

becomes

```rastrum
#key(C)
#meter(4/4)

#part(piano)[
  #staff[ c4 e g c |. ]
  #staff[ c2. g'4 |. ]
]
```

== Recordings
<recordings>
A file played on a keyboard has no exact note values, so its rhythms are
rounded: to sixteenths and triplets as a rule, to shorter values only where the playing is
clear. This works if it was #strong[recorded to a click], since the beats
of the file are then the beats of the music. Rastrum does not look for the beat in
a free recording; set the tempo to the playing in a sequencer first. Expect to correct
voices, ornaments and the pedalling, which is not read.

== There and back
<there-and-back>
A score exported to MIDI and imported again sounds the same, but it is a new
score. Slurs, articulations, texts, layout and repeat signs are not in a MIDI file.
Keep the `.ras` file as the original.
