#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Fretted instruments and tablature")

Guitars, bass guitar, ukulele, mandolin, banjo, bouzouki and lute are fretted
instruments. Each one knows its strings, so Rastrum can write any of them as
notation, as tablature, or as both, and you can enter the music either way.

= Staves
<staves>
By default a fretted part shows notation with a tab staff linked below it. The
two staves share one set of notes, so you only enter the music once:

```rastrum
#meter(4/4)
#part(guitar)[ e4 g b e | <e,,, b' e gs b e>1 |. ]
```

`#tab(show: …)` chooses the staves for one part: `both`, `notation` or `tab`.
The style setting `tab.show` sets the default for every fretted part, and like
any setting it can be different in the #cross-link("/layout/parts.typ")[full score and the part
scores].

```rastrum
#meter(4/4)
#part(electric-guitar)[
  #tab(show: tab)
  e,8 g a b d4 e | <e, b' e>1 |.
]
```

A tab staff shown on its own has rhythms: stems, beams, flags, rhythm dots and
rests. Under notation it has none, because the notation shows the rhythm. Set
`tab.rhythms` to `on` or `off` (or `#tab(rhythms: on)` for one part) to change
that.

= Entering notes
<entering-notes>
#strong[As notation.] Write pitches as usual. Rastrum picks a string and fret for
every note: chords are kept playable, open strings are preferred, and the hand
moves as little as possible from note to note.

#strong[As tablature.] Write the fret, `v` and the string: `2v4` is the second fret
on the fourth string. Strings are numbered from the highest, so on a guitar
string 1 is the high E. The duration is the next word, a number standing on its
own, and it carries on to the next notes like any duration: `2v4 8 0v3 2v3` is
three eighths. A chord of
tab notes takes its duration after the `>`, as usual. `x` instead of a fret is a
dead note.

```rastrum
#meter(4/4)
#part(guitar)[
  3v5 8 2v4 0v3 1v2 0v1 1v2 0v3 2v4 | <3v5 2v4 0v3 1v2 0v1>2 xv5 4 xv5 |.
]
```

Tab notes take their pitch from the tuning and the capo, so they are drawn in
the notation too. Whitespace matters: `2v4` is a tab note, while `2 s4` is a
half note followed by a quarter spacer.

#strong[Both at once.] Tab notes can go anywhere a fretted part has notes, so you can
enter most of the music as notation and fix only a few places. To keep a
written pitch but choose its string, add `v` and the string right after the
note: `c4v3` is a quarter-note C on string 3, and `cv3` keeps the current
duration. An accidental comes first (`fsv3`), and each note of a chord can have
its own string: `<cv3 ev2>4`.

```rastrum
#meter(4/4)
#part(guitar)[ e4 g b4v3 e | e4v2 b g e |. ]
```

You can also group tab notes with `#tab[ 3v5 8 2v4 ]`, if that reads better.

== Hand position
<hand-position>
`#position(fret: 5)` steers the automatic choice toward the 5th position from
there on, and `#position(fret: auto)` lets it choose freely again.
`#position(5)` steers the same way and also prints V over the music, and
`#barre(5)[ … ]` prints a barré. Left- and right-hand fingerings, string numbers
and how they work with the fret choice are in #cross-link("/guide/fingering.typ", reference: <fretted-instruments>)[Fingering]. A note with
a string given (`c4v3`, or a tab note) always keeps it.

```rastrum
#meter(4/4)
#part(guitar)[ #tab(show: tab) a4 b c d | #position(fret: 7) a4 b c d |. ]
```

If no string can play a note (out of range, or because the other notes struck
with it already use every string that could), the tab shows `?` and Rastrum gives
a warning.

= Tunings
<tunings>
Every fretted instrument starts in its standard tuning. (Violins, violas, cellos
and basses have tunings too: see #cross-link("/guide/scordatura.typ")[String tunings and
scordatura].) `#tuning` changes it, the start or anywhere later in the piece:

- `#tuning(preset: drop-d)` picks a named tuning (see the list below).
- `#tuning(strings: "D2 A2 D3 G3 B3 E4")` gives every string from the lowest
  up, in scientific pitch (C4 is middle C). The number of strings can differ from
  the instrument's usual number: a 7-string guitar or a 5-string bass is a
  tuning. A string written `G4/5` starts at fret 5, like a banjo's fifth string.

A non-standard tuning is printed above the first system, with only the strings
that differ from standard (`6 = D`). A change later in the piece prints the new
tuning where it happens. `tab.tuning-label` switches these labels off. A player
who #cross-link("/guide/doublings.typ", reference: <fretted-instruments>)[changes instrument]
finds each one tuned as they left it.

```rastrum
#meter(4/4)
#part(guitar)[ #tuning(preset: drop-d) d,4 a' d f | <d, a' d f a d>1 |. ]
```

#tunings-reference(bowed: false)

= Capos
<capos>
`#capo(fret: 2)` puts a capo on the second fret, and `#capo(fret: 0)` takes it
off. Both can go anywhere in the music, also
#link(<capo-changes-in-the-middle-of-a-bar>)[in the middle of a bar]. The capo
is printed above the staff (`Capo II`), where it goes on, moves or comes off.

Tab frets always count from the capo: with a capo on 2, the open strings are
written `0`. The notation follows the setting `capo.notation`:

- `transposed` (the default) writes the notation as if the capo were the nut,
  as guitarists expect. The shapes read as usual: with a capo on 2, a sounding D
  major chord is written as C major, and the key signature moves with it.
- `sounding` keeps the notation at sounding pitch.

Pitches are always entered at sounding pitch, like every other part.

```rastrum
#meter(4/4)
#key(d, major)
#part(guitar)[ #capo(fret: 2) d4 f a d | <d,, a' d f>1 |. ]
```

`capo.label` switches the label off, and `capo.roman` chooses between
`Capo II` and `Capo 2`.

== Capo changes in the middle of a bar
<capo-changes-in-the-middle-of-a-bar>
A capo change applies from the note it is written before. The label is printed
above that note, and with `capo.notation: transposed` the notation is transposed
from there on. The new key signature is drawn just before the note, after a
double barline, like
#cross-link("/guide/keys-and-meters.typ", reference: <key-changes-in-the-middle-of-a-bar>)[any key change inside a bar].
Here every bar sounds in D major:

```rastrum
#meter(4/4)
#key(d, major)
#part(guitar)[
  #tab(show: both) #capo(fret: 2) d4 f #capo(fret: 0) a f |
  d4 f #capo(fret: 5) a8 f d a | <d a' d f>1 |.
]
```

`#set barlines(double-before-mid-bar-key-change: false)` leaves the double
barline out. In a part without key signatures, or with `capo.notation: sounding`,
the label alone marks the change.

= Playing techniques
<playing-techniques>
Slurs, slides, bends and the other techniques are entered once, like the notes,
and drawn on both staves. A slur on a tab staff is a hammer-on or a pull-off:

```rastrum
#meter(4/4)
#part(guitar)[
  (5v3 8 7v3) (7v3 5v3) 5v3 4 #slide 9v3 |
  8v2 4 #bend 10v2 #bend 8v2 #vibrato r |
  #palm-mute[ 0v6 8 0v6 0v6 0v6 ] #let-ring[ 3v5 2v4 0v3 1v2 ] |.
]
```

#table(
  columns: 3,
  table.header([Command], [Notation], [Tab]),
  [`( … )`],
  [slur],
  [slur over the fret numbers; with `tab.slur-letters`, H and P over it],
  [`#slide`],
  [line between the noteheads],
  [line between the fret numbers],
  [`#slide(in: below)` `#slide(out: down)`],
  [short line into or out of the note],
  [the same],
  [`#bend`],
  [angled line between the noteheads],
  [arrow with the amount bent],
  [`#bend(1/2)` `#prebend(1)`],
  [curve with the amount; small note in parentheses],
  [arrow with the amount],
  [`#harmonic[ … ]`],
  [diamond where the string is touched, and the pitch that sounds],
  [fret in angle brackets, `<12>`],
  [`#harmonic(artificial)[ … ]`],
  [open diamond where the string is touched],
  [stopped fret, then the touched one: `5(17)`],
  [`#harmonic(touch)[ … ]` `#harmonic(harp)[ … ]`],
  [the same],
  [the same, with T.H. or H.H.],
  [`#harmonic(pinch)[ … ]`],
  [],
  [P.H.],
  [`#vibrato` `#vibrato(wide)[ … ]`],
  [],
  [wavy line],
  [`#palm-mute[ … ]`],
  [],
  [P.M. and a dashed line],
  [`#let-ring` `#let-ring[ … ]`],
  [open ties],
  [open ties; #emph[let ring] and a dashed line],
)

The words and wavy lines go over the tab staff only when a part shows both
staves. `techniques.staves` puts them over the `notation`, or over `both`. When
only one of the staves is shown, it has all of them.

A tab staff shown on its own has articulations, ornaments, fermatas and tuplet
numbers too, because there is no notation to carry them. `tab.articulations`
can be `on` or `off` to change that.

```rastrum
#meter(4/4)
#part(guitar)[ #tab(show: tab)
  #tuplet(3)[ 5v3 8 7v3 5v3 ] 7v3 4 #slide(out: down) 12v2 harmonic 5v3 fermata #vibrato |.
]
```

== Bends
<bends>
Write every note at the pitch it sounds. `#bend` between two notes bends the
string from the first to the second, or lets it back down, so the second note
stays on the same string and fret. The tab shows the fret the finger holds, an
arrow up with the interval, and an arrow down to the fret in parentheses when
the string is released. A tie holds the bend.

`#bend(1/4)` bends the note itself, for blues curls and other bends whose goal
is not written out. The amount is in whole tones: `1/2` is a semitone, `1` or
`full` a whole tone. Add `release: true` to let the string back down.

`#prebend(1)` bends the string before it is plucked. The written note is again
the sounding one; the tab shows the fret held, with an upright arrow.

```rastrum
#meter(4/4)
#part(guitar)[
  8v2 4 #bend 10v2 ~ 10v2 #bend 8v2 |
  10v2 4 #prebend(1) #bend 8v2 5v3 #bend(1/4) 7v3 #bend(1/2, release: true) |.
]
```

A string bends only upward. `#bend` to a lower note is a warning unless the
string is bent already.

== Harmonics
<harmonics>
A fret inside `#harmonic[ … ]` is the place where the open string is touched. A
pitch is the note that sounds, and Rastrum finds the string and the fret.

```rastrum
#meter(4/4)
#part(guitar)[ #harmonic[12v2 4 7v3 5v1 4v4] | #harmonic[e'4 b' g a] |. ]
```

For the other kinds write the stopped note. `touch:` says how many frets higher
the string is touched, 12 unless you say otherwise.

- `artificial`: the string is touched while it is plucked.
- `touch` (T.H.): the note is plucked, then touched.
- `harp` (H.H.): one hand touches and plucks the string.
- `pinch` (P.H.): the thumb touches the string as the plectrum leaves it. Give the
  `partial:` to print the pitch that sounds.

```rastrum
#meter(4/4)
#part(guitar)[ #harmonic(artificial)[5v3 4] #harmonic(artificial, touch: 7)[5v3] #harmonic(touch)[5v3 7v3] | #harmonic(harp)[5v2 4 7v2] #harmonic(pinch, partial: 4)[5v3 2] |. ]
```

`tab.natural-harmonics` and `tab.artificial-harmonics` choose how the touched
fret is written, and `techniques.touch-text`, `harp-text` and `pinch-text` the
labels. A fret with no node, such as 11, gets a warning. For how the fingering is
worked out, two nodes at once and the pitches in parentheses, see
#cross-link("/guide/articulations.typ", reference: <harmonics>)[Harmonics]. Slides,
vibrato and open ties work for every instrument, see
#cross-link("/guide/articulations.typ", reference: <slides-and-vibrato>)[Slides and vibrato].

= Two voices
<two-voices>
Voices on one staff (see #cross-link("/guide/notes.typ")[Notes and rests]) share the
strings of one instrument, so their frets are chosen together. Notes that sound
at the same time never share a string, whether they start together or one is
still held, unless both voices have the same note. In tab with rhythms, the
upper voice's stems go up and the lower one's down:

```rastrum
#meter(4/4)
#part(guitar)[
  #tab(show: tab)
  #voices[ e4 g c b | a2 g8 e d4 ][ c,2 e | f4 c b2 ] |.
]
```

When a note can only be played on the string another voice is holding, it takes
the string and Rastrum warns that the held note is cut off
(#cross-link("/reference/diagnostics/warnings.typ", reference: <w0008>)[W0008]).

= Rhythmic slashes
<rhythmic-slashes>
To give a strumming rhythm and leave the fingering to the player, write the
notes with slash noteheads: `#notehead(slash)[ … ]` for a passage, or
`#set noteheads(shape: slash)` from there on (see
#cross-link("/guide/noteheads.typ", reference: <notehead-shapes>)[Notehead shapes]). The tab
staff then draws slashes on its middle line in place of fret numbers, with
stems, beams, dots and ties when it shows rhythms:

```rastrum
#meter(4/4)
#part(electric-guitar)[
  #tab(show: tab)
  <e,, b' e>4 #notehead(slash)[ b'4 b8 b b4 | b4. b8~ b2 ] |.
]
```

The pitch only places the slash on the notation staff, so any pitch will do,
and it does not affect the frets chosen for the notes around it. A tab staff
without rhythms draws the slashes without stems, and leaves out those tied to
the one before.

The stem joins the corner of the slash: the upper right corner when it points
up, the lower left when it points down. `tab.slash-stem-gap` opens a gap between
the two. With `tab.slash-stem-align` set to `centered`, stems stand over the
middle of the slash instead:

```rastrum
#meter(4/4)
#set tab(slash-stem-align: centered)
#part(electric-guitar)[
  #tab(show: tab) #notehead(slash)[ b4 b8 b b4 b8 b | b2. b4 ] |.
]
```

For slashes with no stems, one a beat, write `/` or `#slashes` (see
#cross-link("/guide/repeats.typ", reference: <rhythm-slashes>)[Rhythm slashes]).

= How tablature looks
<how-tablature-looks>
Every choice is a setting in the `tab` style group. The defaults follow common
engraving practice:

#table(
  columns: 3,
  table.header([Setting], [Default], [Choices]),
  [`tab.stem-direction`],
  [`up`],
  [`up`, `down`; with #link(<two-voices>)[two voices], each goes its own way],
  [`tab.stem-end`],
  [`outside-staff`],
  [`outside-staff`, `outermost-note`, `innermost-note`],
  [`tab.stem-length`],
  [3],
  [the minimum distance from the outermost string to the stem's outer end],
  [`tab.stem-staff-gap`],
  [0.5],
  [gap between the outermost string and the stem, for `outside-staff`],
  [`tab.stem-fret-gap`],
  [0.125],
  [gap between a fret number and the stem, for the other two],
  [`tab.stem-enclosure-align`],
  [`edge`],
  [`edge` (of the fret number: right for a stem up, left for a stem down), `centered`],
  [`tab.slash-stem-align`],
  [`edge`],
  [`edge`, `centered`, for #link(<rhythmic-slashes>)[rhythmic slashes]],
  [`tab.slash-stem-gap`],
  [0],
  [gap between a rhythmic slash and its stem; 0 joins them],
  [`tab.grace-stems`],
  [`true`],
  [stems on grace notes when the tab has rhythms],
  [`tab.grace-scale`],
  [0.8],
  [size of grace-note fret numbers],
  [`tab.dots`],
  [`outside-staff`],
  [`outside-staff`, `next-to-notes`; always next to rhythmic slashes],
  [`tab.enclosures`],
  [`none`],
  [`none`, `ellipse`, `rounded-rectangle`, for notes longer than a quarter],
  [`tab.single-enclosure`],
  [`ellipse`],
  [`circle`, `ellipse`],
  [`tab.erase-background`],
  [`true`],
  [hide the staff lines behind fret numbers],
  [`tab.ties`],
  [`hide-except-bar-start`],
  [`show`, `parentheses-with-ties`, `parentheses`, `hide-except-bar-start`, `hide`, `brackets`, `brackets-grouped`; see #link(<tied-notes>)[Tied notes]],
  [`tab.chord-ties`],
  [`each`],
  [`each`, `single`],
  [`tab.tie-style`],
  [`solid`],
  [`solid`, `dashed`],
  [`tab.bracket-thickness`],
  [0.1667],
  [thickness of the square brackets of `tab.ties`],
  [`tab.bracket-hook`],
  [0.5],
  [length of their hooks],
  [`tab.articulations`],
  [`auto`],
  [`auto` (only without notation), `on`, `off`],
  [`tab.natural-harmonics`],
  [`angle-brackets`],
  [`angle-brackets`, `parentheses`, `plain`],
  [`tab.artificial-harmonics`],
  [`parentheses`],
  [`parentheses`, `angle-brackets`, `hide`],
  [`tab.slur-letters`],
  [`false`],
  [H and P over slurs],
)

Lengths are in staff spaces. The thickness and padding of enclosures,
the space between strings (`tab.line-spacing`) and the size of fret
numbers are settings too, and slides, bends, vibrato, P.M. and #emph[let ring] have
the #cross-link("/reference/playing/techniques.typ", reference: <settings-techniques>)[`techniques` group]; the #cross-link("/reference/playing/tablature.typ", reference: <settings-tab>)[reference]
lists them all. Fret numbers use `text.tab-font` (Noto Sans by default; in a Typst document, the document's font).

```rastrum
#meter(3/4)
#set tab(enclosures: ellipse, ties: parentheses-with-ties, dots: next-to-notes)
#part(guitar)[ #tab(show: tab) <g, d' g b>2.~ | <g d' g b>4 a8 b c4 | d2. |. ]
```

== Tied notes
<tied-notes>
A tied note is not plucked again, so its fret number can be left out.
`tab.ties` sets how much of it shows:

#table(
  columns: 2,
  table.header([Value], [A note tied to the one before]),
  [`show`],
  [its fret number, with a tie],
  [`parentheses-with-ties`],
  [its number in parentheses, with a tie],
  [`parentheses`],
  [its number in parentheses, no tie],
  [`hide-except-bar-start`],
  [hidden, but in parentheses at the start of a bar],
  [`hide`],
  [hidden],
  [`brackets`],
  [hidden; a number that has to show is in square brackets],
  [`brackets-grouped`],
  [the same, with one pair of brackets round numbers on neighbouring strings],
)

A hidden number still shows when something starts from it that would make no
sense without it: a slide, a bend, an open tie or a slur. It is in parentheses
with `hide` and `hide-except-bar-start`, and in square brackets with the last
two.

```rastrum
#set tab(ties: brackets)
#part(guitar)[ #tab(show: tab) <9v4 5v3>1~ | <9v4 5v3>2 #slide(out: up) r |. ]
```

```rastrum
#set tab(ties: brackets-grouped)
#part(guitar)[ #tab(show: tab) <9v4 5v3>1~ | <9v4 5v3>2 #slide(out: up) r |. ]
```

The hooks of a bracket end where the number begins, so a longer
`tab.bracket-hook` makes the brackets wider.

= Cues and condensed scores
<cues-and-condensed-scores>
A tab staff shown on its own has #cross-link("/guide/cues.typ", reference: <cues-on-tablature>)[cues] in
small fret numbers. With notation, the cue is on the notation staff and the tab
stays empty. In a condensed score, two guitars can share a notation staff but not
a tab staff; see #cross-link("/layout/condensing.typ", reference: <fretted-instruments>)[Condensed scores].
