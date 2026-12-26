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
to others. Their music stays in one part, on one staff, and in one part score.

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
`#set instrument(…)` in the music changes the instrument from that point to
the end of the part, or to the next change. As in Typst, a set rule applies to
everything after it, here the rest of the part:

```rastrum
#time(4/4)
#key(d, major)
#part(flute2, name: "Flute 2", short: "Fl. 2", instrument: flute)[
  d'4 e f g | a1 | R*2 |
  #set instrument(piccolo)
  a4 b c d | e1 | r1 |
  #set instrument(flute)
  d,2 a | d1 |.
]
#part(reed1, name: "Reed 1", instrument: clarinet)[
  d4 e f g | a1 | r2
  #set instrument(clarinet-a)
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
  `#set instrument(clarinet-a, short: "Cl. in A")`.

Write `#set instrument(…)` where the new instrument starts playing. If only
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
  #set instrument(clarinet-a, short: "Cl. 1 (A)")
  c2 d | e1 |.
]
```

Write these rules at the top of the file, or in `#score[ … ]` or
`#parts[ … ]` for one kind of output: `#score[ #show instrument-change: none ]`
leaves the warnings out of the full score.

== What can change
<what-can-change>
An instrument change keeps the staff the player reads, so the new instrument
needs:

- the same number of staves (no flute to piano),
- the same kind of staff: pitched or percussion, with the same number of
  lines,
- no tablature: changes to and from fretted instruments are not supported yet.

Anything else is an error. For now, write that music as a part of its own.

#example(fail: true, ```rastrum
#part(perc1, instrument: triangle)[ x4 x x x | #set instrument(glockenspiel) c1 ]
```)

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
