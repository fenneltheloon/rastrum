#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "String tunings and scordatura")

Violin, viola, cello and double bass know their strings, as
#cross-link("/guide/tablature.typ", reference: <tunings>)[fretted instruments] do. `#tuning` changes them,
at the start of a part or anywhere later in it:

- `#tuning(preset: solo)` picks a named tuning of the instrument (see
  #link(<presets>)[the list]).
- `#tuning(strings: "C2 G2 D3 G3")` gives every string from the lowest up, in
  scientific pitch (C4 is middle C), as it sounds. There can be more or fewer
  strings than usual.

You always write the notes as they sound. Rastrum works out what the player
reads, and uses the strings for everything else that depends on them: the
#cross-link("/guide/articulations.typ", reference: <harmonics>)[harmonics], the lowest note that is in
range, the string of an open-string fingering and the numbers of
#cross-link("/guide/fingering.typ", reference: <bowed-strings>)[`#sul` lines].

```rastrum
#meter(4/4)
#key(c, minor)
#part(cello)[ #tuning(preset: bach-suite-5) c,4 g' d' g | a,2 b | #tuning(preset: standard) c1 |. ]
```

The open strings are printed on a small staff before the music starts, as Gould
recommends (#emph[Behind Bars], pp. 424–425). A change later in the music names the
strings that change. Strings that are only added to the usual ones, and an
extension, are not announced at the start.

= Instruments that transpose
<transposing>
Where every string is moved by the same interval, the player fingers as usual
and everything sounds higher or lower. That makes a transposing instrument, and
it follows the rules of every other one: its part is written at the fingered
pitch with a key signature to match, in a part score and in a full score at
written pitch. A #cross-link("/guide/instruments.typ", reference: <concert-pitch-scores>)[concert-pitch
score] shows the sounding pitch, with a double bass still an octave up. Chord
symbols and cues are transposed in the same way.

A double bass in solo tuning sounds a tone higher than it is fingered, so D major
is read in C. The viola of Mozart's #emph[Sinfonia concertante] is tuned a semitone
up, and reads D major where the orchestra plays in E♭.

```rastrum
#meter(4/4)
#key(ef, major)
#part(violin)[ e'4 d e b | g1 |. ]
#part(viola)[ #tuning(preset: half-step-up) e4 d e b | g1 |. ]
```

```rastrum
#meter(4/4)
#key(d, major)
#transpose(concert)
#part(double-bass)[ #tuning(preset: solo) d4 f a d | d,1 |. ]
```

`#set scordatura(notation: sounding)` keeps such a part at sounding pitch
everywhere.

= Single strings retuned
<single-strings>
Where only some strings are moved, the music stays at sounding pitch, which
shows the player what is meant (Gould, p. 425).
`#set scordatura(notation: fingered)` writes it as fingered instead, as if the
strings had their usual tuning. A note is then written higher or lower only if it is played on a
retuned string. The key signature does not change, and a concert-pitch score
still shows the sounding pitch.

```rastrum
#meter(4/4)
#key(c, minor)
#set scordatura(notation: fingered)
#part(cello)[ #tuning(preset: bach-suite-5) c,4 g' d' g | a b c2 | b2v2 g |. ]
```

Rastrum chooses the string of each note, staying in one position where it can.
Write `c4v2`, or `#sul(d)[ … ]` round a passage, to choose one yourself. The
player takes a note to be on the highest string that has it as written. Where
that is wrong the string is marked with its number, and so is the return to the
usual one. `#set scordatura(strings: always)` marks every change of string, and
`never` marks only what you write.

= Double bass
<double-bass>
Basses differ more than other strings do, so their presets cover the instrument
as well as its tuning:

- `solo`, `solo-c-extension` and `solo-five-string` sound a tone above orchestral
  tuning, and are #link(<transposing>)[written as fingered].
- `c-extension` and `b-extension` have the usual strings, with an extension below
  the lowest. In a tuning of your own, write it after the string: `E1+C1` is an E
  string with an extension down to C. The marks for setting it are
  #cross-link("/guide/fingering.typ", reference: <double-bass-extension>)[`#extension`].
- `five-string` has a low B, `five-string-low-c` a low C, `five-string-high-c` a C
  above the G, and `six-string` both B and C.
- `high-c` has four strings without the low E.
- `three-string`, `three-string-fifths`, `viennese` and `viennese-four-string` are
  historical, and `fifths` and `fifths-five-string` are tuned like a cello. They
  have fingerings of their own, so they are written at sounding pitch.

```rastrum
#meter(4/4)
#part(double-bass)[ #tuning(preset: viennese) d4 fs a d | a,1 |. ]
```

A note below the lowest string, or below the end of the extension, gives a
warning.

= Presets
<presets>
#tunings-reference(bowed: true)

= Settings
<settings>
The `scordatura` group (`#set scordatura(…)`):

#table(
  columns: 2,
  table.header([Setting], [What it does]),
  [`notation`], [`auto` (as fingered where all the strings are moved alike), `fingered` or `sounding`],
  [`label`], [the tuning at the start: `staff` (open strings on a small staff), `text` (`IV = E♭`) or `none`, which also leaves out the changes],
  [`text`], [the words before the open strings: `auto` (Scordatura, Solo tuning or Viennese tuning), or your own, such as `"Skordatur"`],
  [`strings`], [the strings marked in fingered notation: `auto`, `always` or `never`],
  [`staff-size`], [the size of the small staff],
)

The words are the `tuning` element, so `#show tuning: set text(style: "italic")`
changes how they look.

```rastrum
#meter(4/4)
#set scordatura(label: text)
#show tuning: set text(style: "italic")
#part(violin)[ #tuning(preset: danse-macabre) <a' ef'>2 <a, ef'> | <a, ef'>1 |. ]
```
