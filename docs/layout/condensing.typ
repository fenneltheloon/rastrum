#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Condensed scores")

In a condensed score, players of the same instrument share a staff (#emph[Flute 1.2],
#emph[Horn 1.3]), and staves with nothing to play in a system are left out. This is
the standard format for large ensemble scores and conductor's scores. Turn it on
with `#set condense(enabled: true)`, or `--condensed` on the command line.

#example(width: 170mm, ```rastrum
#set condense(enabled: true)
#key(f, major)
#meter(4/4)
#part(flute1, name: "Flute 1")[ c'4-mf d e f | g2 g | a4 g f e | f1 | c4 d e f | g1 ]
#part(flute2, name: "Flute 2")[ a4-mf b c d | e2 e | f4 e d c | c1 | R*2 ]
#part(clarinet1, name: "Clarinet 1")[ f2-p g | a1 | b2 a | g1 | c,4 d e f | g1 ]
#part(clarinet2, name: "Clarinet 2")[ f2-p g | a1 | b2 a | g1 | a4 b c bn | c1 ]
#part(violin)[ f4 g a b | c1 | c4 b a g | a1 | R*2 ]
```)

= How lines are combined
<how-lines-are-combined>
For each bar, Rastrum compares the players' music and chooses the notation that
conventional practice uses:

#table(
  columns: 2,
  table.header([Situation], [Result]),
  [identical music],
  [one line],
  [only one player has notes],
  [that player's line, marked #strong[1.] or #strong[2.]],
  [same rhythm, different notes],
  [chords on one stem (when `condense.chords` is on)],
  [different rhythms],
  [two voices: player 1 stems up, player 2 stems down],
  [nobody plays],
  [a rest],
)

Dynamics, articulations, slurs and hairpins are kept.

== Labels
<condensing-labels>
A staff named #emph[Flute 1.2] is read as both flutes playing, apart or in unison, so
only passages where some of the players rest are labelled: #strong[1.], #strong[2.], or
#strong[1.3.] when two of three play. When all of them come back on a single line
straight after such a passage, it is marked #strong[a2] (or #strong[a3]), since it would
otherwise read as the solo going on.

#emph[Behind Bars] (p. 527) asks for more: a label at every change between unison and
separate lines. `condense.unison-labels: always` prints those, #strong[a2] and
#strong[1.2.], and `never` leaves out the #strong[a2] after a solo too.
`condense.unison-label` is the text of the label.

#example(width: 170mm, ```rastrum
#set condense(enabled: true, unison-labels: always)
#meter(4/4)
#part(flute1, name: "Flute 1")[ c'4 d e f | g2 g | c,1 |. ]
#part(flute2, name: "Flute 2")[ c'4 d e f | e2 e | c1 |. ]
```)

Lines of spacers, `#dynamics[ … ]`, `#chords[ … ]`, `#numerals[ … ]` and `#figured-bass[ … ]`, do not count as voices:
players who have them share a staff like any others. A mark that both players
have at the same place is printed once, and a mark that only one of them has
holds for both. In a solo bar, only the marks of the player who plays are shown.

Players whose dynamics or hairpins disagree in a bar are written as two voices
there, even if they play the same notes. The first player's dynamics go above
the staff and the second's below, each at the stem end of its voice
(#emph[Behind Bars], p. 323):

#example(width: 170mm, ```rastrum
#set condense(enabled: true)
#meter(4/4)
#part(flute1, name: "Flute 1")[ #dynamics[ 2-p 2-< | 1-f | 2-< 2-f | 1-p ] c'1 | d | e | c |. ]
#part(flute2, name: "Flute 2")[ #dynamics[ 2-p 2-< | 1-f | 2-> 2-p | 1 ] c'1 | d | c | c |. ]
```)

Groups of three or more players whose dynamics disagree keep their own staves.

= Which parts are combined
<which-parts-are-combined>
By default, consecutive parts that start on the same instrument are paired: two flutes,
two oboes, four horns (as 1.2 and 3.4), and so on, up to
`condense.max-players` per staff. Families in `condense.exclude-families`,
by default strings, voices, keyboards and percussion, are never condensed
automatically. Divisi strings and choirs are usually notated differently:
see #cross-link("/guide/divisi.typ")[Divisi].

```text
#set condense(
  enabled: true,
  horn-pairing: "1.3,2.4",                           // high and low horns
  groups: [["Trumpet 1", "Trumpet 2", "Trumpet 3"]], // explicit groups
  max-players: 3,
)
```

Explicit `groups` name parts by instrument id, name or index. Parts in a group
must be next to each other in the score.

== Players who change instrument
<players-who-change-instrument>
Players share a staff only while they are on the same instrument. When one of them
#cross-link("/guide/doublings.typ", reference: <changing-instrument>)[changes instrument],
as when Flute 2 takes the piccolo, each player is on their own staff in every system
where the instruments differ, and the shared staff comes back afterwards:

#example(width: 170mm, ```rastrum
#set condense(enabled: true)
#meter(4/4)
#part(flute1, name: "Flute 1", short: "Fl. 1")[
  g'4 a b c | d1 | #break
  c4 b a g | a2 b | #break
  a4 g f e | d1 |.
]
#part(flute2, name: "Flute 2", short: "Fl. 2")[
  e4 f g a | r1 |
  #instrument-change(piccolo)
  e'4 d c b | c1 |
  #instrument-change(flute)
  r1 | b,1 |.
]
#part(oboe)[ g1 | g | g | f | f | g |. ]
```)

This follows #emph[Behind Bars] (pp. 531–532): instruments with different
transpositions, octaves included, do not share a staff, even in a concert-pitch
score, and a player preferably changes staff between systems. In detail:

- The staves change only at a system break. Write `#break` to choose where.
- A player on a higher instrument goes above the rest of the section, and back
  afterwards: the piccolo above the flutes, a bass clarinet below the clarinets.
  This includes a third flute who is not on the shared staff. To keep the staves
  in player order, which #emph[Behind Bars] describes as usual, write
  `#set condense(order: players)`.
- A player who rests between two instruments can still be on the shared staff,
  until the system where they play the new one.
- Players who start on different instruments are paired too, if they are next to
  each other and both play some instrument: clarinets in A and B♭ share a staff
  in the systems where both are in A.
- If two of three players stay on the same instrument, they go on sharing.
- A player who also plays an instrument that needs #cross-link("/guide/doublings.typ", reference: <another-kind-of-staff>)[another kind of staff],
  such as a flautist with a triangle, is on staves of their own throughout.
- On a shared staff, #emph[To Piccolo] and the new instrument's name have the
  player's number (#strong[2. To Piccolo]), unless all the players change together.
- In the first system back on the shared staff, #strong[1.] or #strong[2.] is
  printed again if only that player plays.

An explicit group of different instruments, such as tuba and bass trombone, shares a
staff if their starting instruments are written with the same transposition. A
clarinet in A and one in B♭ stay on two staves.

== Fretted instruments
<fretted-instruments>
A tab staff shows one player's hands, so two players never share one: their fret
numbers would fall on the same strings.

- Parts that show only notation (`#tab(show: notation)`) are combined like any
  others, if they have the same tuning and capo.
- Parts that show notation and tab stay separate. Name them in `groups` to put
  them on one notation staff, without the tab.
- Parts that show only tab always stay separate.

#example(width: 170mm, ```rastrum
#set condense(enabled: true, groups: [["Guitar 1", "Guitar 2"]])
#meter(4/4)
#part(guitar1, name: "Guitar 1")[ e4 g b g | c8 b a g e2 |. ]
#part(guitar2, name: "Guitar 2")[ c4 e g e | c2 b |. ]
```)

= Hiding empty staves
<hiding-empty-staves>
With condensing on, a staff whose instruments rest for a whole system is hidden
(`condense.hide-empty-staves`). The first system always shows every staff
unless `staves.hide-empty-first-system` is on. Hiding can also be used without
condensing: `#set staves(hide-empty: true)`.

= All settings
<all-settings>
#settings-links("condense")
