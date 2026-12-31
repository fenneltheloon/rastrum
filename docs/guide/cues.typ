#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Cues")

A cue shows a player what another part plays while they rest, in small notes
over their own rests. In Rastrum a cue is not a copy: it names the part, and the
notes are read from that part each time the score is engraved. Change the oboe
part and every oboe cue changes with it.

#example(part: "horn", ```rastrum
#key(f, major)
#time(4/4)
#part(oboe)[ f4-p( g a b) | c2.-< b8 a | g1-f | R | f1 |. ]
#part(horn, name: "Horn in F")[ R | R | #cue(@oboe)[R] | R | c1 |. ]
```)

The brackets hold the horn's own music for the span the cue covers, usually
rests. Their length sets the cue's length. Over them, the notes the oboe plays
in the same bars are drawn at three-quarter size, labelled with the oboe's short
name, and the horn's rests move out of the way. The music above is the
horn's part score; in the full score the cue is left out.

- `part:` takes the cued part's #cross-link("/guide/parts.typ", reference: <labels>)[label]. A misspelt label is an
  error that suggests the right one, and a part cannot cue itself.
- Only notes that lie wholly inside the span are shown. Where the cued part
  rests, the cue shows nothing.
- `staff:` and `voice:` pick a staff and voice of the cued part, counted from 1:
  `#cue(@piano, staff: 2)`. The default is the first of each.
- A cue copies only the cued part's own music, never its cues.
- In a work with #cross-link("/guide/movements.typ")[movements], a cue reads the cued part in the
  same movement. Cueing a player who is tacet there is an error.
- Bars with a cue in them are never folded into a multi-bar rest.
- A file that holds a few players' parts, such as a #cross-link("/layout/parts.typ", reference: <parts-that-are-only-there-to-be-cued>)[shared
  stand], can include
  a part only to cue it: `#show @oboe: none` keeps the oboe's music and leaves
  out its staff.
  That only helps in a part score: a full score leaves cues out, so a part
  hidden from it shows nowhere, and Rastrum warns
  (#cross-link("/reference/diagnostics/warnings.typ", reference: <w0019>)[W0019]).

`#cue` takes the part first, as a reference with `@`, then named options in any
order: `#cue(@oboe, slurs: false, staff: 1)`.

= What a cue includes
<what-a-cue-includes>
What helps the player hear the cue is included by default: articulations,
ornaments, slurs, playing techniques and lyrics. What would read as an
instruction to the player is left out: dynamics, fermatas, text and lines.
Switch a kind on or off for the whole score in the `cues` style group, or for
one cue with a named argument of the same name:

#example(part: "flute", ```rastrum
#set cues(chord-symbols: off)
#time(4/4)
#part(clarinet)[ c4-mf( d e f) | g4*> g* a8( g f e) | c1 ]
#part(flute)[ #cue(@clarinet, dynamics: on)[R] | #cue(@clarinet, slurs: false, articulations: false, label: "Cl. solo")[R] | c1 ]
```)

#table(
  columns: 3,
  table.header([Setting], [Default], [Covers]),
  [`cues.articulations`],
  [on],
  [staccato, tenuto, accents, marcato, breath marks, caesuras],
  [`cues.ornaments`],
  [on],
  [trills, turns, mordents],
  [`cues.techniques`],
  [on],
  [harmonics, slides, bends, vibrato, palm muting, open and stopped, snap pizzicato, and technique words],
  [`cues.fermatas`],
  [off],
  [fermatas],
  [`cues.dynamics`],
  [off],
  [dynamics and hairpins],
  [`cues.slurs`],
  [on],
  [slurs and phrase marks (ties are always kept)],
  [`cues.beams`],
  [on],
  [the cued part's manual beams],
  [`cues.tuplets`],
  [on],
  [tuplet brackets and numbers],
  [`cues.grace-notes`],
  [on],
  [grace notes],
  [`cues.text`],
  [off],
  [text above and below notes, other than technique words],
  [`cues.lyrics`],
  [on],
  [lyrics of a sung part],
  [`cues.chord-symbols`],
  [off],
  [chord symbols, where the part showing the cue has none (see #link(<chord-symbols-in-a-cue>)[below])],
  [`cues.lines`],
  [off],
  [horizontal lines, such as pedal lines],
  [`cues.size`],
  [0.75],
  [size of cue notes],
  [`cues.in-score`],
  [off],
  [also draw cues in the full score],
)

Technique words are texts such as #emph[pizz.], #emph[arco], #emph[con sord.], #emph[sul pont.],
#emph[col legno] or #emph[flz.]: they follow `cues.techniques` even while `cues.text` is
off, because they change what the player hears. A cue's texts go on the side of
its stems, even if the cued part has them on the other side. Bowings (up-bow, down-bow) are
always left out, since they only matter to the cued player.

Key and time signatures, tempo and rehearsal marks never come from a cue: the
part showing it already has them.

= Chord symbols in a cue
<chord-symbols-in-a-cue>
With `chord-symbols: on`, a cue shows the chord symbols of the bars it covers at
the size of its notes. Each is at its own time, whether or not a cued note
starts there. They come from the cued part's `#chords[ … ]` lines, or from the
#cross-link("/guide/chord-symbols.typ", reference: <for-the-whole-score>)[system-wide line] when the part has none in those bars, and
are transposed as the cue is:

#example(part: "horn", ```rastrum
#set chords(system: (@guitar))
#set cues(chord-symbols: on)
#key(f, major)
#time(4/4)
#chords[ F7 s1 | Bb7 s2 Bdim7 s2 | F7/C s2. C7 s4 | F s1 ]
#part(horn)[ c4 d e f | #cue(@tenor)[ R*2 ] | f1 |. ]
#part(tenor, instrument: tenor-sax)[ c1 | d1 | f2 c | f1 |. ]
#part(guitar)[ #tab(show: notation) f1 | b | c | f |. ]
```)

A part that shows chord symbols of its own in those bars, in its `#chords[ … ]`
lines or because it shows the system-wide line, does not get them a second
time in the cue.

= Stems and the label
<stems-and-the-label>
A cue takes the side of the staff where its notes lie. When the part showing
it rests, a cue whose notes sit mostly at or above the middle line has its
stems up and pushes the rests down; a lower cue has its stems down and pushes
them up. When the part plays during the cue, the cue goes above it if its notes
are higher on average, and below if lower.

The label (the cued part's name) goes on the same side as the stems, so a low
cue is labelled below the staff. `#set cues(label-placement: above)` keeps every
label above the staff.

#table(
  columns: 3,
  table.header([Setting], [Default], [Meaning]),
  [`cues.label`],
  [`short`],
  [`short`, `full`, `none`, or any text],
  [`cues.label-placement`],
  [`stem`],
  [`stem` (the stems' side) or `above`],
  [`cues.label-pitch`],
  [off],
  [keep the instrument's pitch: `E♭ Cl.`, `Horn in F`, `F Hn.`],
  [`cues.label-octave`],
  [on],
  [add `8va` or `8vb` when the cue is drawn an octave from where it sounds],
  [`cues.label-staff-gap`],
  [1],
  [least distance from the label, the cue's texts and the end label to the outermost staff line, in spaces],
  [`cues.label-gap`],
  [0.5],
  [least distance from the label, the cue's texts and the end label to notes, stems and slurs],
  [`cues.end-label`],
  [empty],
  [text on the part's own next entry after the cue, such as `Play`, just clear of that note],
)

With `cues.label-pitch` off, the label names the instrument only: a cue of the
E♭ clarinet reads #emph[Cl.], of the horn #emph[Hn.] or, with `label: full`, #emph[Horn]. On,
the pitch is kept, or added in front of a short name that lacks it (#emph[F Hn.]).

`cues.label-octave` marks a cue that reads at a different octave from where it
sounds: a piccolo cue drawn as the piccolo writes it is labelled #emph[Picc. 8va], a
contrabassoon cue #emph[Cbsn. 8vb]. Moving a cue with `octave:` or into the host's
clef counts too, so `#cue(@contrabassoon, octave: 1)` reads #emph[Cbsn. 15mb].

#example(part: "violin", ```rastrum
#time(4/4)
#part(piccolo)[ R | g'4( a b c) | R*3 ]
#part(cello)[ R*2 | c,4^"pizz." e g c | e1 | R ]
#part(violin)[ c'1 | #cue(@piccolo)[R] | #cue(@cello, end-label: Play)[R*2] | c1 |. ]
```)

= Pitch and clef
<pitch-and-clef>
By default a cue is written in the transposition of the part that shows it, so
the player reads it in their own key, and in the cued instrument's clef:

+ If the cued instrument transposes by octaves only (piccolo, double bass,
  guitar, contrabassoon), the cue starts from the notes as its own part writes
  them; otherwise from concert pitch.
+ If the part showing the cue transposes by anything other than whole octaves
  (horn in F, clarinet in B♭, alto sax), the cue is transposed exactly as that
  part's own notes are, under its key signature.
+ A part that transposes by whole octaves, or not at all, adds no shift.
+ The cue uses the clef the cued part uses at that point, including its clef
  changes. A clef change is added before the cue and the part's own clef is
  restored after the cue's brackets, unless the music ends there. Close the
  brackets where the part comes back in: a note of its own inside them is
  drawn in the cue's clef, and Rastrum warns
  (#cross-link("/reference/diagnostics/warnings.typ", reference: <w0020>)[W0020]).

#table(
  columns: 5,
  table.header([Part showing the cue], [Cued part], [Sounding], [Cue shows], [Clef]),
  [Horn in F],
  [Oboe],
  [A4],
  [E5],
  [treble],
  [Clarinet in B♭],
  [Cello],
  [C3],
  [D3],
  [bass],
  [Double bass],
  [Cello],
  [C3],
  [C3],
  [bass],
  [Cello],
  [Double bass],
  [C2],
  [C3, as the bass part writes it],
  [bass],
  [Flute],
  [Piccolo],
  [C7],
  [C6, as the piccolo part writes it],
  [treble],
  [Clarinet in B♭],
  [Double bass],
  [C2],
  [D3: the bass's written C3, up a step],
  [bass],
)

#example(part: "clarinet", ```rastrum
#key(f, major)
#part(cello)[ f,1 | f4( g a b) | c1 ]
#part(clarinet, name: "Clarinet in B♭")[ c1 | #cue(@cello)[R] | f1 ]
```)

Change this with `cues.transpose`, for the score or per cue:

#table(
  columns: 2,
  table.header([`cues.transpose`], [The cue is written]),
  [`auto` (default)],
  [by the rules above],
  [`host`],
  [always in the showing part's transposition, octaves included],
  [`concert`],
  [at sounding pitch],
  [`written`],
  [as the cued part writes it],
  [an interval: `-P8`, `M2`, `+m3`],
  [at concert pitch moved by that interval],
)

`#set cues(clef: host)` writes the cue in the showing part's clef instead, moved by
octaves so it sits near the staff.

When a cue starts at a barline and needs a clef change, the clef goes before
the barline, as is usual. `#set cues(clef-position: after)` puts it after the
barline instead, so the player sees that the clef belongs to the cue and not to
their own music. `octave:` moves one cue by hand:
`#cue(@cello, clef: host, octave: 1)`.

= Cues on tablature
<cues-on-tablature>
A part that shows only #cross-link("/guide/tablature.typ")[tablature] has its cues in small
fret numbers: the sounding notes, on the strings where its own player finds
them. `cues.transpose` and `cues.clef` do not apply. A cue that is out of reach,
or goes above the twelfth fret, moves by whole octaves, and its label says so.

#example(part: "guitar", ```rastrum
#time(4/4)
#part(flute)[ c'4 e8( d) c4 g | a8 b c d e2 | R ]
#part(guitar)[ #tab(show: tab) #cue(@flute)[R*2] | <e,, b' e>1 |. ]
```)

A cue from another fretted instrument in the same tuning keeps that player's
strings and frets. Notes that have no place on the strings, such as a drum part,
are shown as small #cross-link("/guide/tablature.typ", reference: <rhythmic-slashes>)[rhythmic slashes].

A part with both notation and tab has the cue on its notation staff only.

= Accidentals after a cue
<accidentals-after-a-cue>
A cue's accidentals count like the part's own for the rest of the bar. When the
part's next note at that pitch comes after a cue that wrote the accidental, it
gets a reminder, shown by default. `cautionary.after-cue` (`show`,
`parentheses` or `none`) controls it; see
#cross-link("/layout/accidentals.typ", reference: <after-grace-notes-trills-and-cues>)[After grace notes, trills and cues].
