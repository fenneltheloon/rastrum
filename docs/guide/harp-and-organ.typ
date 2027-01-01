#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Harp and organ")

For harmonics, see #cross-link("/guide/articulations.typ", reference: <harp-harmonics>)[Harmonics].

= Harp pedals
<harp-pedals>
A concert harp has seven pedals, one for each note name. Each pedal has three
positions: up is flat, the middle is natural and down is sharp. The left foot
works D, C and B, and the right foot works E, F, G and A.

`#pedals("…")` sets the pedals from its point in the music on, like `#tuning`
and `#capo` for fretted parts. Write it in either of the harp's staves. Pedals
are spelled like notes: `d`, `cs` (or `c#`), `bf` (or `bb`, B♭), `en`. A pedal with no accidental
is natural, and the `|` between the feet is only for reading.

- #strong[All seven pedals] make a full setting, printed as a pedal diagram.
- #strong[Fewer than seven] make a change: only those pedals move, and the change
  is printed as note names, C♮ F♯.

```rastrum
#meter(4/4)
#part(harp)[
  #staff[ #pedals("d cs b | e f g a") cs4 d e f | cs2 d | r2 #pedals("cn fs") r2 | c2 fs ]
  #staff[ cs,1 | cs1 | R1 | c1 ]
]
```

The diagram follows the standard layout: D C B, a divider, then E F G A, each
pedal drawn above the line (flat), across it (natural) or below it (sharp).
Settings and changes are centred between the harp's two staves, whichever staff
you write them in (Gould, p. 356). Where the music leaves too little room there, a
setting moves off the centre to clear it, and the staves move apart if they must.
Marks that would run into each other, such as a change right after a diagram, or a
diagram under a `#dynamics` line, go one below the other. In a system that shows
only one of the staves, a setting goes beside that staff.

== The opening setting
<the-opening-setting>
A harp part needs its pedals set before the first note. If you don't write a
full setting there, Rastrum works one out and prints it: each pedal takes the
first note of its letter in the music, up to the next `#pedals`, and a pedal
whose letter is not played follows the key signature. Write `#pedals(auto)` to
ask for the same anywhere in the music, for a new section.

```rastrum
#key(ef, major)
#meter(3/4)
#part(harp)[
  #staff[ g4 an b | c d e ]
  #staff[ e,2. | c ]
]
```

After eight or more bars without notes, the whole setting is printed again as a
diagram at the next note, so the harpist can check every pedal.
`pedals.repeat-after-tacet` sets the number of bars, and `0` turns it off.

== Checking the music
<checking-the-music>
Each harp string is a note name, so every note is checked against its letter's
pedal: a written C♮ needs the C pedal natural, while B♯ is played on the B string
and needs the B pedal sharp. A note the pedals cannot play gets a warning that
names the pedal and the change to write, and suggests the enharmonic spelling
when a neighbouring string already plays it:

```text
warning[W0011]: C♮ needs the C pedal natural
 --> harp.ras:2:39
  |
2 |   #staff[ #pedals("d cs b | e f g a") c4 d e f ]
  |                                       ^^ the C pedal is C♯ here
  |
  = help: change it before this note: `#pedals("cn")`
```

A change that moves two pedals of the same foot at once gives a warning too
(W0012), since a harpist moves one pedal per foot at a time.

With `#set pedals(auto-changes: true)`, Rastrum adds the changes the music
needs instead of warning: each one goes as late as the player can make it, in
the last rest before the note that needs it.

```rastrum
#set pedals(auto-changes: true)
#meter(4/4)
#part(harp)[
  #staff[ #pedals("d c b | e f g a") c2 e | f r | fs2 e | cs1 ]
  #staff[ c,1 | f2 r | d1 | a1 ]
]
```

== Options and style
<options-and-style>
#table(
  columns: 3,
  table.header([Option], [Values], [Effect]),
  [`show`],
  [`diagram`, `names`, `none`],
  [how this setting is printed; `none` changes the pedals silently],
  [`enclosure`],
  [`none`, `box`, `circle`],
  [a frame round a change],
  [`placement`],
  [`between`, `above`, `below`],
  [centred between the staves (default), or above or below the staff it is written in],
)

Text in brackets is printed instead of the pedals, and the pedals still change:
`#pedals("bn")[_B♮ quickly_]`.

The `pedals` style group holds the defaults. `#set pedals(…)` changes them, and
`#show pedals: set text(…)` styles the note names:

```rastrum
#set pedals(stack: feet, enclosure: box)
#show pedals: set text(style: "italic")
#meter(4/4)
#part(harp)[
  #staff[ #pedals("d c b | e f g a") c2 e | r2 #pedals("cs fs") r | cs2 fs ]
  #staff[ c,1 | R1 | a1 ]
]
```

#table(
  columns: 3,
  table.header([Setting], [Default], [Choices]),
  [`pedals.opening`],
  [`diagram`],
  [`diagram`, `names`: how a full setting is printed],
  [`pedals.changes`],
  [`names`],
  [`names`, `diagram`: how a change is printed],
  [`pedals.placement`],
  [`between`],
  [`between`, `above`, `below`],
  [`pedals.stack`],
  [`line`],
  [`line` (one line in pedal order), `feet` (right foot above left foot)],
  [`pedals.enclosure`],
  [`none`],
  [`none`, `box`, `circle`],
  [`pedals.check`],
  [`warn`],
  [`warn`, `off`],
  [`pedals.auto-changes`],
  [`false`],
  [add the changes the music needs],
  [`pedals.repeat-after-tacet`],
  [8],
  [bars without notes before the diagram is printed again; `0` never],
  [`pedals.scale`],
  [1.0],
  [size of the diagram],
)

In a #cross-link("/integration/musicxml.typ", reference: <harp-and-organ-export>)[MusicXML export],
settings and changes are both written as pedal diagrams.

= Lever harps
<lever-harps>
A lever harp (`lever-harp`, also `celtic-harp`, `folk-harp` and `irish-harp`) has no
pedals. Each string has a lever at its top, which raises that one string by a
semitone and leaves the other octaves alone. With every lever down, the strings
sound the scale the harp is tuned to, usually E♭ major: an E string then plays
E♭ or E♮, and an F string F♮ or F♯. For a harp tuned another way, set
`levers.tuning`: `#set levers(tuning: "c")`.

`#levers("…")` sets the levers from its point in the music on. Strings are
spelled like notes, as in `#pedals`:

- #strong[with an octave], `fs4`, one string (C4 is middle C);
- #strong[without one], `fs`, every string of that letter.

```rastrum
#key(g, major)
#meter(4/4)
#part(lever-harp)[
  #staff[ g'4 a b d | r4 #levers("cs6") b cs d | #levers("cn6") c2 a | g1 ]
  #staff[ g,2 d' | g1 | r4 #levers("f3") fn2. | g1 ]
]
```

A change of one string is printed as a hollow diamond at the string's pitch,
with the accidental its lever gives it: the usual sign in lever harp music for a
lever to move, not a note to play. It goes just before the note or rest after
the command, so write it where a hand is free, often in a rest. A change to
every string of a letter is printed as a name, F♯, between the staves.

All seven letters make a full setting, printed as note names. Single strings can
differ from the rest: `#levers("c d ef fs g a bf f4")` raises every F but the one
above middle C. As for a pedal harp, a part without a full setting before its
first note gets one worked out from the music and the key signature, and
`#levers(auto)` asks for one at a new section.

Every note is checked against its own string's lever. The warning says which lever
to move:

```text
warning[W0026]: C♯6 needs its lever up
 --> harp.ras:3:43
  |
3 |   #staff[ g'4 a b d | r4 #levers("cs5") b cs d ]
  |                                           ^^ this string is C♮ here
  |
  = help: change it before this note: `#levers("cs6")`
```

A note that no lever gives, such as D♭ on a harp tuned to E♭ major, gets a
warning that suggests another tuning.

`show: names` prints a change as names with the octave, F♯4, and `show: none`
moves the levers silently. `placement` puts the names `between` the staves,
`above` or `below`. The `levers` style group holds the defaults, and `#show levers: set text(…)`
styles the names:

#table(
  columns: 3,
  table.header([Setting], [Default], [Choices]),
  [`levers.tuning`],
  [`ef`],
  [`c`, `f`, `bf`, `ef`, `af`, `df`, `gf`, `cf`: the major key with every lever down],
  [`levers.opening`],
  [`names`],
  [`names`, `none`: how a full setting is printed],
  [`levers.changes`],
  [`diamonds`],
  [`diamonds`, `names`, `none`: how a change of single strings is printed],
  [`levers.placement`],
  [`between`],
  [`between`, `above`, `below`],
  [`levers.check`],
  [`warn`],
  [`warn`, `off`],
  [`levers.scale`],
  [1.0],
  [size of the diamonds],
)

= Salzedo's harp signs
<salzedo-signs>
Carlos Salzedo's _Modern Study of the Harp_ gave the harp's special effects signs
of their own. `#salzedo(…)` puts one at the note, rest or spacer before it, on any
harp:

```rastrum
#meter(4/4)
#part(harp)[
  #staff[ c'2 #salzedo(whistling) e #salzedo(timpanic) | g2 #salzedo(tam-tam) r #salzedo(damp-both) | c,2 #salzedo(string-noise) e' #salzedo(aeolian-up) ]
  #staff[ c,1 #salzedo(thunder) | c2 r | c1 #salzedo(damp-low, placement: below) ]
]
```

Signs go above the staff. The two that stop the strings with both hands, `muffle`
and `damp-both`, go between the staves, and `string-noise` goes on the stem.
`placement: above`, `below` or `between` moves a sign. Written after a rest or a spacer,
a damping sign stands exactly where the strings are to be damped. Few players
know every sign, so explain each one in words where it first appears:
`c4^"whistling sounds" #salzedo(whistling)`.

#table(
  columns: 2,
  table.header([Write], [Meaning]),
  [`suppleness`], [slide with suppleness],
  [`oboic-flux`], [oboic flux],
  [`thunder`], [thunder effect],
  [`whistling`], [whistling sounds],
  [`metallic`, `metallic-one-string`], [metallic sounds; on one string],
  [`tam-tam`], [tam-tam sounds],
  [`upper-end`], [play at the upper end of the strings],
  [`timpanic`], [timpanic sounds],
  [`fluidic-left`, `fluidic-right`], [fluidic sounds, left or right hand],
  [`aeolian-up`, `aeolian-down`], [ascending or descending aeolian chords],
  [`isolated`], [isolated sounds],
  [`snare-drum`], [snare drum effect],
  [`muffle`], [muffle totally],
  [`damp-both`], [damp with both hands],
  [`damp-low`], [damp only the low strings],
  [`damp-below`, `damp-above`], [damp the strings below or above],
  [`metal-rod`], [play with a metal rod],
  [`tuning-key`, `tuning-key-handle`, `tuning-key-shank`], [play with the tuning key, its handle or its shank],
  [`tuning-key-gliss`], [glissando made by retuning with the key],
  [`string-noise`], [string noise, on the stem],
)

The signs are the glyphs of the music font from U+E684 on, and
`articulations.scale` sets their size. One sign, pedal change or lever change takes the
options of #cross-link("/guide/adjusting.typ")[every object]:
`#salzedo(thunder, scale: 1.3)`, `#levers("fs5", color: red)`.

= Organ staves
<organ-staves>
An organ part has three staves: the right hand, the left hand and the pedals,
in that order. A brace and the barlines join the two manual staves. The pedal
staff is outside the brace and has barlines of its own, so the player sees at
once which staff is for the feet (Gould, p. 342; Ross, p. 151). Only the line
at the start of the system joins all three. The name stands beside the manuals.

```rastrum
#meter(4/4)
#part(organ)[
  #staff[ c4 d e f | g1 |. ]
  #staff[ c1 | b,1 |. ]
  #staff[ c,1 | d1 |. ]
]
```

- With two staves, both are manuals, joined like a piano's.
- With more than three, the lowest is the pedal staff. Four manual staves are
  two manuals of two staves each, and each pair has its own brace and barlines.

`#set barlines(connect: all)` draws the barlines through the pedal staff too.

= Organ registration
<organ-registration>
Organ music marks which division (manual or pedal) each staff plays and which
stops are drawn. Rastrum writes the divisions with the usual abbreviations:
Gt. (Great), Sw. (Swell), Ch. (Choir), Pos. (Positive), Solo, Bomb.
(Bombarde), Echo and Ped. (Pedal). Footages are typeset for you: `8'` prints
8′, `2 2/3'` prints 2⅔′.

Organ marks belong to the note after them, so write them before it, in the
staff they are about.

== Registration
<registration>
`#registration(…)` takes one argument per division and a `couplers` list. It
prints one line per division, then the couplers, as one block.

```rastrum
#meter(4/4)
#part(organ)[
  #staff[
    #registration(sw: "Gedackt 8', Principal 4', Oboe 8'", gt: "Principal 8', Octave 4', Mixture IV", ped: "Subbass 16', Octave 8'", couplers: "Sw/Gt, Gt/Ped")
    #manual(sw) c4 d e f | #manual(gt) g1
  ]
  #staff[ c1 | b,1 ]
  #staff[ c,1 | d1 ]
]
```

The division keys are `gt`, `sw`, `ch`, `pos`, `solo`, `bomb`, `echo` and
`ped`. A value in quotes is printed as written; a value in brackets is Typst
markup, `sw: [_Voix céleste_ 8']`. Couplers are a string separated by commas,
or an array, `couplers: ("Sw/Gt", "Gt/Ped")`; division names in them get their
abbreviations (`Sw/Gt` prints Sw./Gt.).

The opening registration goes above the first system, at its left and over the
tempo, where organists look for it (Gould, p. 347). A later one goes above its
staff, at the note after it. So does the opening one when other players stand
above the organ in the score, since it is not theirs. `placement: staff` or
`placement: system` chooses for one registration, and `registration.placement`
for all.

`enclosure: box` puts a frame round the whole block, and
`#set registration(enclosure: box)` does so for every one:

```rastrum
#set registration(enclosure: box)
#tempo(4=66)[Andante]
#meter(4/4)
#part(organ)[
  #staff[
    #registration(sw: "Gedackt 8', Oboe 8'", gt: "Principal 8', Octave 4'", ped: "Subbass 16'", couplers: "Sw/Gt")
    #manual(sw) c4 d e f | #registration(gt: "Flute 8'", ped: "Bourdon 16'") #manual(gt) g1
  ]
  #staff[ c1 | b,1 ]
  #staff[ c,1 | d1 ]
]
```

#table(
  columns: 3,
  table.header([Setting], [Default], [Choices]),
  [`registration.enclosure`],
  [`none`],
  [`none`, `box`],
  [`registration.placement`],
  [`auto`],
  [`auto` (the opening one above the system, others above the staff), `staff`, `system`],
)

== Stop jambs
<stop-jambs>
`#stop-jamb(…)` draws the knobs of the console as the player sees them. List
every stop of each division, longest pipes first, with a `+` before those that
are drawn: their knobs are filled, the others are open. It takes the same
division keys and `couplers` as `#registration`, in strings or arrays.

```rastrum
#meter(4/4)
#part(organ)[
  #staff[
    #stop-jamb(
      sw: "+Gedackt 8', Salicional 8', +Principal 4', +Oboe 8'",
      gt: "+Principal 8', Rohrflöte 8', +Octave 4', Mixture IV",
      ped: "+Subbass 16', +Octave 8', Posaune 16'",
      couplers: "+Sw/Gt, Sw/Ped, +Gt/Ped",
    )
    c4 d e f | g1
  ]
  #staff[ c1 | b,1 ]
  #staff[ c,1 | d1 ]
]
```

The Pedal and Swell stand on the left jamb and the Great and Choir on the
right, the usual plan of a drawknob console, with the couplers between them.
For an organ laid out another way, name the divisions of each side in order:
`#set stop-jamb(left: "ped gt", right: "sw")`. The diagram shows only what you
write in it: `#stops` and `#registration` do not change its knobs.

#table(
  columns: 3,
  table.header([Setting], [Default], [Choices]),
  [`stop-jamb.left`],
  [`ped echo sw`],
  [the divisions on the left jamb, from the outside in],
  [`stop-jamb.right`],
  [`gt pos ch bomb solo`],
  [the divisions on the right jamb, from the inside out],
  [`stop-jamb.rows`],
  [8],
  [the most knobs in a column; a larger division takes more columns],
  [`stop-jamb.frame`],
  [`true`],
  [a frame round each jamb],
  [`stop-jamb.placement`],
  [`auto`],
  [`auto`, `staff`, `system`, as for `registration.placement`],
  [`stop-jamb.scale`],
  [1.0],
  [size of the diagram and its names],
)

`#show stop-jamb: set text(…)` styles the names.

== Manual and stop changes
<manual-and-stop-changes>
`#manual(gt)` prints the division at the next note, above its staff. Text in
brackets is printed instead: `#manual(gt)[Great]`.

`#stops(add: …, off: …)` prints stops added and taken off at the next note,
+ Trumpet 8′ − Mixture IV. Each takes a string or an array. `division: sw`
names the division first, and text in brackets is printed instead, for pistons
and anything else.

#table(
  columns: 2,
  table.header([Write], [Prints]),
  [`#stops(add: "Trumpet 8'")`],
  [+ Trumpet 8′],
  [`#stops(off: "Mixture IV")`],
  [− Mixture IV],
  [`#stops(add: "Tpt 8'", off: "Oboe", division: sw)`],
  [Sw.: + Tpt 8′ − Oboe],
  [`#stops[Gen. 4]`],
  [Gen. 4],
)

```rastrum
#meter(4/4)
#part(organ)[
  #staff[ #manual(sw) e2 d | #stops(add: "Trumpet 8'", off: "Mixture IV") c1 | #stops[Gen. 4] g1 ]
  #staff[ c1 | e1 | b,1 ]
  #staff[ c,1 | e1 | g1 ]
]
```

`#manual` and `#stops` take `placement: below` to go under the staff. The text
elements `registration`, `manual` and `stops` take show rules, so you can set
them in italics or spell the divisions out:

```rastrum
#show manual: set text(style: "italic")
#show "Gt.": "Great"
#part(organ)[ #staff[ #manual(gt) c1 ] #staff[ c1 ] #staff[ c,1 ] ]
```

= Drawbar organ
<drawbar-organ>
A drawbar organ (Hammond-style) is its own instrument, `drawbar-organ` (also
`hammond-organ`), with a treble and a bass staff. Each manual has nine
drawbars, pulled out from 0 to 8. `#drawbars("88 8000 000")` sets them from the
next note on: nine digits, with spaces anywhere. `manual: lower` labels the
setting of the lower manual, and `manual: pedal` takes the two pedal drawbars.

The setting prints as a drawbar diagram: nine bars hanging from a line, each as
long as its setting. As on the instrument, the brown sub-harmonic bars (16′ and
5⅓′) are hatched, the black upper harmonics filled and the white octaves
outlined.

```rastrum
#meter(4/4)
#part(drawbar-organ)[
  #staff[ #drawbars("88 8000 000") c2 e | #drawbars("00 8080 000", manual: lower, show: both) g1 | #drawbars("68 8600 004", show: numbers) c1 ]
  #staff[ c1 | e1 | g,1 ]
]
```

#table(
  columns: 3,
  table.header([Setting], [Default], [Choices]),
  [`drawbars.show`],
  [`diagram`],
  [`diagram`, `numbers` (88 8000 000), `both`],
  [`drawbars.shading`],
  [`true`],
  [shade the bars by group; `false` outlines every bar],
  [`drawbars.scale`],
  [1.0],
  [size of the diagram],
)

`show:` on one `#drawbars` overrides `drawbars.show`. The registration number is
the text element `drawbars`.
