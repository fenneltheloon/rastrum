#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Starting a score for an ensemble")

Orchestras, publishers and librarians say who plays in a piece with a line of
numbers: `2.2.2.2 - 4.2.3.1 - timp - strings`. Rastrum reads that line and
writes the score that goes with it, with every staff, name, clef and
transposition in place. You can write one

- in the #cross-link("/integration/desktop-editor.typ", reference: <new-scores>)[new score wizard] of the desktop
  editor, which shows the players as you write and also builds the line from
  instruments you click;
- on the command line: `rastrum new score.ras --ensemble "2.2.2.2 - 2.2.0.0 - timp - str"`;
- in VS Code, with #strong[Rastrum: New Score…], then #emph[For an Ensemble…];
- in Neovim, with `:RastrumNew 2.2.2.2 - 2.2.0.0 - timp - str`.

It is only a way to start. What it writes is a score like any other, to change
as you like, with the line in a comment at its top.

= Orchestras
<orchestras>
The first four numbers are flutes, oboes, clarinets and bassoons, the next
four horns, trumpets, trombones and tubas. Then come timpani, percussion, harps
and keyboards by name, and the strings.

#table(
  columns: 2,
  table.header([Written], [Players]),
  [`2.2.2.2 - 4.2.3.1 - timp.perc(2) - hp - strings`], [pairs of woodwinds; four horns, two trumpets, three trombones, tuba; timpani, two percussionists, harp, strings],
  [`2.0.2.0 - 2.0.0.0 - str`], [`0` leaves an instrument out],
  [`2222 - 4231 - str`, `2222 4231 str`, `2/2/2/2 - 4/2/3/1 - str`], [the same without dots, without dashes, or with slashes],
  [`3(III=picc).2.2(II=bcl).2`], [the third flute also plays piccolo, and the second clarinet bass clarinet],
  [`3(picc).2.2(bcl).2`, `3[1.2.3/pic]`], [the same as others write it. Without a number, the last player doubles, and a second instrument goes to the player before],
  [`3[1.2.pic]`], [the third player plays only the piccolo],
  [`strings(8.6.4.3.2)`], [first violins, second violins, violas, cellos and basses. How many sit at each stand is not kept, but `0` leaves a section out],
  [`solo vn - 2.2.2.2 - 2.2.0.0 - timp - str`], [a violin concerto: the soloist has a staff above the strings],
  [`2222 - 2200 - timp - str - SATB`], [with a choir],
)

A double is a player who changes instrument. The score names the instruments in
a comment in that player's part, with the
#cross-link("/guide/doublings.typ")[`#instrument-change`] that each takes.

= Choirs
<choirs>
Letters are voices from high to low: `S`, `Mez` (or `M`), `A`, `Ct`
(countertenor), `T`, `Bar` and `B`.

#table(
  columns: 2,
  table.header([Written], [Players]),
  [`SATB`, `SSA`, `TTBB`], [one staff for each voice],
  [`SSAATTBB`, `SSATBarB`], [divided voices],
  [`SATB.SATB`], [two choirs],
  [`SATB.pf`], [a choir and piano],
)

= Chamber music, bands and theatre
<other-ensembles>
Everything else is written by name, with a number before it if there are
several.

#table(
  columns: 2,
  table.header([Written], [Players]),
  [`2vn.va.vc`], [a string quartet],
  [`fl(picc).cl(bcl).vn(va).vc.pf`], [five players, three of whom change instrument],
  [`voice.2gtr.kbd.bass.drums`], [a rock band: the bass is a bass guitar here, and a double bass among winds and strings],
  [`5.4.4.4`, `8&5`], [a big band: saxophones, trumpets, trombones and rhythm section; or, as swing bands said it, eight brass and five saxophones],
  [`2+1, 2d1, 131111, 2+1, 211 - 5, 4, 3, 1, 1 - T+2, hp, pf, db`], [a concert band, as American publishers write it: `+` is another player and `d` one who doubles, the clarinets run from E♭ to contrabass, and saxophones, euphonium and tuba have numbers of their own],
  [`Reed 1 (fl, picc, cl, asax).Reed 2 (ob, corA) - tpt.tbn - gtr.bass.drums`], [a theatre pit: a reed book is one player with the instruments in it],
)

Instruments go by their names, by their labels in the
#cross-link("/reference/instruments.typ")[list of instruments], or by the usual short forms, in English and in
German, French or Italian: `vn` or `vln`, `corA` or `eh`, `tba`, `Vc`. A
name that is not known is reported with the nearest one that is.

= What is written
<what-is-written>
The players are put in the order of a score: woodwinds, brass, percussion, harp
and keyboards, soloists and voices, strings, with the exceptions that small
ensembles and bands have. Players of one instrument are numbered (#emph[Flute 1],
#emph[Flute 2]), and violins in Roman numerals.

= Where the shorthand comes from
<sources>
There is no standard for it. The forms above are the common ground of those that
Wikipedia compares in
#link("https://en.wikipedia.org/wiki/Shorthand_for_orchestra_instrumentation")[Shorthand for orchestra instrumentation]:
Boosey & Hawkes, Chester Novello and David Daniels' #emph[Orchestral Music]. The code for bands is that of the
#link("https://www.thompsonedition.com/instrumentation.php")[Thompson Edition]. The
choirs follow the
#link("https://www.cpdl.org/wiki/index.php/Help:Voicing")[voicings of the Choral Public Domain Library].

Neither Gould nor Ross describes the numbers. Gould (#emph[Behind Bars],
p. 503) does show how the list of instruments at the front of a score says who
doubles, with the player in Roman numerals: #emph[3 flutes (II = alto flute, III
= piccolo)]. The line that Rastrum writes itself does the same. The rule that the last
player doubles first (p. 530) and the order of the staves (pp. 509–515, and
539–547 for bands) are hers too.
