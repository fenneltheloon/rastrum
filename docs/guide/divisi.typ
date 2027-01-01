#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Divisi")

A section of players, such as the first violins or the sopranos of a choir,
can split into two or more lines for a passage and then play together
again. This is #emph[divisi]. Write the lines in `#divisi[ … ][ … ]`, one bracketed
block per division, the blocks touching as in #cross-link("/guide/parts.typ", reference: <voices>)[`#voices`]:

#example(width: 170mm, ```rastrum
#meter(4/4)
#key(d, major)
#part(violin1, name: "Violin I", short: "Vln. I")[
  d4-mf e f g | a2 a | #divisi[ f4 g a b | a1 ][ d,4 e f g | f1 ] |
  e4 f g a | #divisi[ b4 c d e | f2 e ][ g,2 b4 a | d2 c ] | d1 |.
]
#part(cello)[ d1 | a | d | d | a | b | a | d |. ]
```)

The divisi starts where it is written. The first division carries on the
music around it, so the music after the divisi follows its first division, as
after `#voices`. Every division should last as long as the first; a shorter
one is filled with rests, and music past the end of the first is left out
(both with a warning, #cross-link("/reference/diagnostics/warnings.typ", reference: <w0021>)[W0021]).

= How a divisi is notated
<how-a-divisi-is-notated>
Following Gould (#emph[Behind Bars], "Divisi") and Dorico, a divisi is notated in
one of three ways:

#table(
  columns: 3,
  table.header([Mode], [Notation], [When `auto` chooses it]),
  [`chords`],
  [the divisions share stems, as chords on the section's staff, marked #strong[div.] (#strong[div. a 3] for three)],
  [every division has the same rhythm, one note at a time, the lines do not cross, there is no solo division, and there are at most `divisi.max-chord-notes` (3) divisions],
  [`voices`],
  [one voice per division on the section's staff: the first stems up, the last stems down],
  [two divisions that do not cross],
  [`staves`],
  [one staff per division],
  [anything else: more lines, lines that cross],
)

`auto` is the default (`divisi.mode`). Choose another for one divisi with
`mode:`, or for the whole score with `#set divisi(mode: staves)`:

#example(width: 170mm, ```rastrum
#set layout(bars-per-system: 2)
#meter(4/4)
#part(viola)[
  c4 d e f |
  #divisi(mode: voices)[ g4 a b c ][ e,4 f g a ] |
  #divisi(mode: staves)[ b2 a ][ e,2 f ] |
  g1 |.
]
```)

The first system holds no divisi on staves, so it keeps the viola's own
staff; the second is divided from its start.

A divisi asked for as chords that cannot be chords (different rhythms,
crossing lines or a solo) is drawn as voices or staves, with a warning.

Where the section plays together again, the first note is marked #strong[unis.]
(`divisi.unison-label`). Going back to two lines straight after a greater
division is marked #strong[div. a 2], as Gould does.

= Divided staves
<divided-staves>
A divisi on staves gives the section one staff per division. The number of
staves changes only at a system break: a system that holds any of a divisi on
staves shows the divided staves from its start to its end, and the music
before and after the divisi in that system is written on every staff. Each
staff is named after the part and its division (#emph[Vln. I 1], #emph[Vln. I 2]), and a
thin sub-bracket joins them. Systems without a divisi on staves show the
section's own staff.

#example(width: 170mm, ```rastrum
#set layout(bars-per-system: 4)
#meter(4/4)
#key(d, major)
#part(violin1, name: "Violin I", short: "Vln. I")[
  d4 e f g | a2 a | b1 | a |
  a4 b c d | #divisi[ e2 f4 g | a1 ][ a,1 | c2 b ][ f1 | e ] | f1 |.
]
#part(cello)[ d1 | a | g | a | d | c | a | d |. ]
```)

Here the second system holds the three-way divisi, so all of it is on three
staves: the first bar of the system, before the divisi, and its last bar,
after it, are written on each. This is what Gould calls the traditional
layout, and her labelling goes with it: #strong[div.] at the start of the first
divided system (or where the number of staves changes), and #strong[unis.] at the
start of the first system back on one staff, wherever in those systems the
music actually divides and joins. A system with a divisi on staves shows as
many divided staves as its largest divisi on staves needs. In such a system, a
divisi with fewer divisions puts its last division on the remaining staves,
and a divisi in chords or voices is written out one division per staff, as
on staves.

= Solo and section
<solo-and-section>
A division can be played by a single player, the leader of the section, while
the others play the rest: give its number with `solo:`, counting the blocks
from 1. The solo division is marked #strong[solo] (`divisi.solo-label`) and the
others #strong[gli altri] (`divisi.others-label`, "the others"). A solo line
cannot share a chord with the section, so `auto` chooses voices or staves.
Following Gould, the return to one line is marked:

- #strong[unis.] after solo and gli altri, when everyone was playing;
- #strong[tutti] (`divisi.tutti-label`) when some players were silent: a
  division of the section that holds only rests;
- #strong[tutti, unis.] when some were silent and the rest were divided.

#example(width: 170mm, ```rastrum
#meter(3/4)
#part(cello1, name: "Cello")[
  c2. | #divisi(solo: 1)[ e4( f g) | c2. ][ c,2. | g' ] | c2. |.
]
```)

`solo: (1, 2)` makes two solo divisions. On divided staves the solo staves
come first, at the top of the section, whichever blocks they are, and the
staves are named after them: #emph[Vc. solo], #emph[Vc. gli altri].

= Labels
<labels>
`label:` replaces the text at the split for one divisi
(`#divisi(label: "div. a 2")[ … ][ … ]`). The texts of every divisi, and
whether divided staves are named and bracketed, are the `divisi` style
settings:

#settings-links("divisi")

= What divisi splits
<what-divisi-splits>
Divisi splits a part with one staff. In a part with several staves, such as a
piano, its divisions are drawn as voices. A divisi inside another, or inside a
further voice of `#voices`, is drawn as voices too. Words written under a
divided choir part are sung by every division: a division without words of its
own takes the first division's where its notes start together.

For players of the same instrument written as separate parts, such as Flute 1
and Flute 2, use #cross-link("/layout/condensing.typ")[condensing] instead: it puts the
players on one staff in a condensed score, while each keeps a part of their
own.
