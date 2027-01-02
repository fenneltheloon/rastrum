#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Players and doublings")

Rastrum keeps two ideas apart:

- A #strong[player] is a person: the second flautist, the first percussionist, a
  reed player in a pit band. A player has a label, names, a place in score
  order and a part score.
- An #strong[instrument] is what the player is holding: it sets the transposition,
  clef, key signature, range and default names.

Most players hold one instrument for a whole work, and their label can simply
be the instrument (`#part(oboe)`). A player who #emph[doubles], such as a flautist
who also plays piccolo, a clarinettist with clarinets in B♭ and A, or a reed
player with clarinet, saxophone and flute, starts on one instrument and changes
to others. Their music stays in one part and in one part score, on a staff that
changes with the instrument or on a staff for each (see
#link(<another-kind-of-staff>)[Another kind of staff]).

= The starting instrument
<the-starting-instrument>
`instrument:` on the part names the instrument the player starts on:

#example(render: false, ```rastrum
#part(flute2, name: "Flute 2", short: "Fl. 2", instrument: flute)[ … ]
#part(reed1, name: "Reed 1", instrument: clarinet)[ … ]
```)

Without it, the instrument comes from the label, so `#part(horn3)` is a horn.
With it, the label is free to name the player: `reed1`, `doubler`, `perc2`.

= Changing instrument
<changing-instrument>
`#instrument-change(…)` in the music changes the instrument from that point to
the end of the part, or to the next change. Set and show rules
change how things look; this is a command, because it changes what is played:

```rastrum
#meter(4/4)
#key(d, major)
#part(flute2, name: "Flute 2", short: "Fl. 2", instrument: flute)[
  d'4 e f g | a1 | R*2 |
  #instrument-change(piccolo)
  a4 b c d | e1 | r1 |
  #instrument-change(flute)
  d,2 a | d1 |.
]
#part(reed1, name: "Reed 1", instrument: clarinet)[
  d4 e f g | a1 | r2
  #instrument-change(clarinet-a)
  r2 | a4 b c d | e1 | d1 | r1 | d1 | a1 |.
]
```

From the change on, the part uses the new instrument's:

- #strong[transposition], so notes are still entered at concert pitch. Above, the
  clarinet in A part is written in F major, a minor third above concert D.
- #strong[key signature]: when the written key changes, the new key signature is
  printed at the next bar line. Horns and other instruments without key
  signatures drop it.
- #strong[clef]: a violinist who picks up the viola changes to alto clef.
- #strong[range], for range warnings.
- #strong[names]: later systems show the new instrument's short name (#emph[Picc.]). A
  change back to the starting instrument brings back the part's own names
  (#emph[Fl. 2]). Give other names with `name:` and `short:`:
  `#instrument-change(clarinet-a, short: "Cl. in A")`.

Write `#instrument-change(…)` where the new instrument starts playing. If only
rests come before it in its bar, the change takes effect at the bar line, so
the new key signature and clef go there. If notes come before it in its bar, the
notes after it use the new transposition at once, and the key signature follows
at the next bar line.

== Warnings in the part
<warnings-in-the-part>
The part shows the usual signposts for the player:

- #strong["To Piccolo"] in the rests between the last note on the old
  instrument and the change: over the first whole-bar rest if there is one,
  else over the first rest. Its bar widens so the text fits inside it, clear
  of the next bar's texts.
- #strong["Piccolo"] above the first note on the new instrument.

Both are text elements, styled with #cross-link("/layout/rules.typ")[set and show rules]
as in Typst:

#table(
  columns: 2,
  table.header([Rule], []),
  [`#set instrument-change(supplement: [Muta in])`],
  [the words before the name (default `[To]`; Typst markup, or a quoted string shown as it is)],
  [`#set instrument-change(short: true)`],
  [the new instrument's short name in the warning (#emph[To Picc.])],
  [`#show instrument-change: set text(style: "italic")`],
  [style the warning],
  [`#show instrument-change: none`],
  [no warning (and no room made for it)],
  [`#show instrument-label: none`],
  [no name at the first note],
)

```rastrum
#set instrument-change(supplement: [Take])
#show instrument-change: set text(style: "italic")
#part(clarinet1, name: "Clarinet 1")[
  c2 d | e1 | r1 |
  #instrument-change(clarinet-a, short: "Cl. 1 (A)")
  c2 d | e1 |.
]
```

Write these rules at the top of the file, or in `#set score(…)` or
`#set part(…)` for one kind of output: `#show score: it => { show instrument-change: none; it }`
leaves the warnings out of the full score.

= Another kind of staff
<another-kind-of-staff>
Flute and piccolo are read from the same staff. A triangle and a glockenspiel
are not, nor are a flute and a piano, or a guitar and a mandolin in tablature.
There are two ways to write such a change:

- #strong[The staff changes] (`staff: change`). From the change on, it has the new
  instrument's lines, clef, key signature, tablature and number of staves. This
  suits a player who puts one instrument down to play another. Gould (_Behind
  Bars_, "Stave layout for a doubling part") asks for it: more staves suggest more
  players.
- #strong[Each instrument has a staff of its own] (`staff: new`). This suits a player
  who attends to several instruments at once, even if only one sounds at a time.

By default (`staff: auto`) Rastrum chooses: a percussionist's instruments get a
staff for each kind they need, and for everyone else the staff changes.

== Percussionists
<percussionists>
```rastrum
#set layout(bars-per-system: 3)
#meter(4/4)
#key(d, major)
#part(perc1, name: "Percussion 1", short: "Perc. 1", instrument: triangle)[
  x4 x x x | x2 r |
  #instrument-change(glockenspiel) d4 e f a |
  #instrument-change(triangle) x4 x #instrument-change(glockenspiel) f8 e d4 |
  R | #instrument-change(snare-drum) x8 x x x x4 x |.
]
```

- Instruments that need the same kind of staff share it: above, the snare drum
  is on the triangle's line. Xylophone and vibraphone share one staff too.
- A thin bracket joins the player's staves, and each is named, in the player's
  part score as well.
- A system shows only the staves that play in it.
  `#set instrument-change(hide-unused: false)` shows them all in every system.
- The warnings and names in the music are printed when an instrument first
  appears on a staff. Going back to a staff that already shows the instrument
  prints neither.

For the same music on one staff, choose `change`:

```rastrum
#set layout(bars-per-system: 3)
#set instrument-change(staff: change)
#meter(4/4)
#key(d, major)
#part(perc1, name: "Percussion 1", short: "Perc. 1", instrument: triangle)[
  x4 x x x | x2 r |
  #instrument-change(glockenspiel) d4 e f a |
  #instrument-change(triangle) x4 x #instrument-change(glockenspiel) f8 e d4 |.
]
```

== Changing the number of staves
<changing-the-number-of-staves>
A flautist who goes to the piano needs a second staff. Write the part with as
many `#staff[ … ]` blocks as its largest instrument has, and spacers (`S*3` is
three bars) in the staves that the instrument in hand does not have. Write the
change in the first staff:

```rastrum
#meter(4/4)
#key(d, major)
#part(reed1, name: "Reed 1", short: "Rd. 1", instrument: flute)[
  #staff[
    d4 e f g | a2 r | #instrument-change(piano) <d,, f a>2 <e g a> | <d f a>2 r |
    #instrument-change(flute) a'4 g f e | d1 |.
  ]
  #staff[ S*2 | d2 a | d2 r | S*2 ]
]
#part(cello)[ d1 | a | d | d | a | d |. ]
```

The second staff starts and stops at the change, and the brace is drawn on
systems that start with both staves. Music on a staff the instrument does not have is
an error. If a part has only one staff of music, its piano or marimba stays on
one staff.

== Fretted instruments
<fretted-instruments>
A change to a fretted instrument brings its tablature, with as many lines as it
has strings. Each instrument keeps its own tuning and capo: a guitar put
down in drop D with a capo is still tuned so when it is picked up again, and the
label says so.

```rastrum
#set layout(bars-per-system: 2)
#meter(4/4)
#key(g, major)
#part(guitar1, name: "Guitar 1", instrument: guitar)[
  #tuning(preset: drop-d) d,,4 a' d f | r1 |
  #instrument-change(mandolin) g'8 a b c d4 g, | r1 |
  #instrument-change(guitar) d,,4 a' d f |.
]
```

== Reading the notes after a change
<reading-the-notes-after-a-change>
After a change between drums and pitches, or to an instrument with another
number of staves, the first note is read as at the start of a part: near the
middle line of the new instrument's clef, or of a `#clef` written with the change. Drum names are those of the new
instrument's staff.

#cross-link("/guide/clefs.typ")[Clefs and octave lines] are chosen for the instrument in
hand, and a `#clef` written for one instrument does not carry over to one that needs
another kind of staff.

Write such a change in the first voice of the part's first staff; the other
voices and staves follow it. In a further voice that itself goes from drums to
pitches, repeat the `#instrument-change(…)`.

== Choosing
<choosing>
#table(
  columns: 2,
  table.header([Write], [For]),
  [`#instrument-change(glockenspiel, staff: new)`],
  [one change: `change`, `new` or `auto`],
  [`#set instrument-change(staff: new)`],
  [the whole score],
  [`#set score(instrument-change: (staff: change))`],
  [the full score only: a compact score, with a staff for each instrument in the parts],
)

= In works with movements
<in-works-with-movements>
A player keeps their label across #cross-link("/guide/movements.typ")[movements], and their
starting instrument comes from the first movement that names one. A movement
can start the player on another instrument by naming it again: a clarinettist
on the A clarinet in the slow movement writes
`#part(clarinet1, instrument: clarinet-a)[ … ]` there. Nothing carries from one
movement to the next: each movement starts on its own starting instrument,
whatever the player changed to at the end of the movement before.

#example(render: false, ```rastrum
#movement(title: "Allegro")[
  #part(clarinet1, name: "Clarinet 1")[ … ]           // B♭ clarinet, from the label
]
#movement(title: "Adagio")[
  #part(clarinet1, instrument: clarinet-a)[ … ]       // in A for this movement
]
#movement(title: "Rondo")[
  #part(clarinet1)[ … ]                               // back in B♭
]
```)

= Cues and condensing
<cues-and-condensing>
A #cross-link("/guide/cues.typ")[cue] is written in the transposition of the instrument the host
plays at the cue, and labelled with the cued player's instrument at that time.
#cross-link("/layout/condensing.typ")[Condensing] puts players on one staff in the
systems where they are on the same instrument, and on staves of their own where they
are not: see #cross-link("/layout/condensing.typ", reference: <players-who-change-instrument>)[Players who change instrument].

= Part scores
<part-scores>
Part scores are per player, not per instrument: a doubling player's part score
holds all their instruments, with the warnings above. For a part score that
several players share, such as a shared stand or a book of reed parts, see
#cross-link("/layout/parts.typ", reference: <part-scores-of-several-players>)[Part scores of several players].
