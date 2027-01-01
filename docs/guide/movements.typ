#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Movements")

A work in several movements, such as a sonata, a symphony, a song cycle or a
suite, is one project with one title. Each movement goes in a
`#movement[ … ]` block. `rastrum build` still writes one full score and one part
score per player, and each part score runs through every movement.

#example(page: true, ```rastrum
#set info(title: [String Quartet No. 1], composer: [A. Composer])

#movement(allegro, title: "Allegro con brio")[
  #key(c, minor)
  #meter(4/4)
  #part(violin1, name: "Violin I", short: "Vln. I")[ g'4 g g e | f2 d | c1 |. ]
  #part(violin2, name: "Violin II", short: "Vln. II")[ c1 | bn,2 bn | c1 |. ]
  #part(viola)[ g1 | g2 f | e1 |. ]
  #part(cello, name: "Violoncello", short: "Vc.")[ c,1 | en2 g | c1 |. attacca ]
]

#movement(adagio, title: "Adagio")[
  #key(af, major)
  #meter(3/4)
  #part(violin1)[ c'2. | b4( a g) | a2. |. ]
  #part(cello)[ a2. | c2. | a2. |. ]
]
```)

The full score prints the title block once, then a heading for each movement:
#strong[I. Allegro con brio], #strong[II. Adagio]. The second violin and the viola do not
play in the Adagio, so the full score leaves out their staves there, and
their part scores print #emph[II. Adagio – tacet] in its place.

= The movement block
<the-movement-block>
```text
#movement(handle, title: "Full name")[ … ]
```

- `title:` is the movement's full name, printed in its heading. It is
  optional: `#movement[ … ]` gives a heading with just the number.
- The handle, a bare name as the first argument, is how the rest of the project names the
  movement, and is never printed. It is a lowercase name, different for each
  movement and from every part label. It is optional too.
- Movements are numbered from 1 in the order they appear. Wherever a movement
  is named, its handle or its number works: `--movement adagio` or
  `--movement 2`, `movements: ("adagio", 3)` in Typst. Handles keep references
  right when movements are reordered or one is added.

A movement holds what the top level of a file holds, for that movement only:

- #strong[Parts], with their music.
- #strong[Header fields] belong to the movement's heading, not the title block:
  `#set info(…)` with `title` (the same as the movement's `title:`),
  `subtitle`, `composer`, `poet`, `lyricist`, `arranger` or `dedication`. A song cycle can give each song its
  poet, and a collection each piece its composer.
- #strong[Commands] such as `#key`, `#meter`, `#tempo` and `#transpose`, and
  `#global[ … ]`, apply to every part in that movement.
- #strong[Variables] (`#let`) are visible in that movement only. Giving one the name
  of a variable of the whole work is an error.
- #strong[Set and show rules] apply to that movement. `page.*` settings there give a
  warning and are ignored, since a movement does not get its own paper.
- #strong[`#set score(…)` and `#set part(…)`] apply to that movement's share of those
  outputs, on top of the work's own blocks.
- #strong[`#include`] works as usual. A movement can live in its own file, and a file
  can hold a whole `#movement[ … ]` block. See
  #cross-link("/guide/multi-file.typ")[Multi-file projects].

Movements do not nest.

= What carries over
<what-carries-over>
Everything written at the top level of the work applies to every movement, as
a starting point that each movement can change: `#key`, `#meter`, `#tempo`,
`#transpose`, set and show rules, and `#let`. Nothing carries from one movement to the next.
A key change at the end of the first movement does not reach the second, and
each movement starts with full key and time signatures and full instrument
names.

```rastrum
#meter(3/4)
#set names(show: full)
#movement(title: "Menuetto")[ #part(flute)[ c'2 d4 | e2. |. ] ]
#movement(title: "Trio")[ #key(f, major) #part(flute)[ a'2 b4 | c2. |. ] ]
#movement(title: "Menuetto da capo")[ #part(flute)[ c'2 d4 | e2. |. ] ]
```

In each movement these start again:

#table(
  columns: 3,
  table.header([What], [Default], [Setting]),
  [bar numbers (pickup bar 0, then 1)],
  [each movement from 1],
  [`bar-numbers.restart`: `movement` or `never`],
  [automatic rehearsal marks],
  [each movement from A],
  [`marks.rehearsal-restart`: `movement` or `never`],
  [multi-bar rests],
  [never folded across movements],
  [(none)],
)

Each movement ends with a final barline unless you write another.

= Players across movements
<players-across-movements>
A part label names a player for the whole work. `#part(violin1)[ … ]` in two
movements is the same player, so they get one part score, and
#cross-link("/guide/cues.typ")[cues], `#set part(@violin1, …)`, `--part violin1` and Typst's
`part: "violin1"` all work as for a single movement.

== Which players play, and in what order
<which-players-play-and-in-what-order>
There is no player list: each movement's `#part`s say who plays in it, and
the first system of a movement names exactly those players.

```rastrum
#set info(title: [Divertimento])
#movement(title: "Allegro")[
  #part(flute, name: "Flute", short: "Fl.")[ e'2 d | c1 |. ]
  #part(horn1, name: "Horn in F", short: "Hn.")[ c'2 g | c1 |. ]
]
#movement(title: "Romanze")[
  #part(flute)[ c'1 | c |. ]
  #part(oboe, name: "Oboe", short: "Ob.")[ a'2 b | c1 |. ]
]
```

- A player's names come from the first movement that gives them, so they need
  to be written only once. A movement can change them for itself by giving them
  again: `#part(clarinet1, name: "Clarinet 1 in A")[ … ]`.
- A player's starting instrument also comes from the first movement that names
  one with `instrument:`, and a movement can start the player on another:
  `#part(clarinet1, instrument: clarinet-a)[ … ]`. See
  #cross-link("/guide/doublings.typ", reference: <in-works-with-movements>)[Players and doublings].
- Score order is the order of first appearance. A player who first appears in
  a later movement goes after the part written before it in that movement, so a
  piccolo that joins in the finale lands next to the flute rather than at the
  bottom. Above, the oboe goes between the flute and the horn.
- A label that appears in only one movement and is close to another label gets
  a warning, which catches `#part(vilin1)` in the third movement.

== Tacet
<tacet>
A player with no part in a movement is #emph[tacet] in it.

- In the full score, that movement has no staff for them (see below for other
  conventions).
- In their part score, the movement prints its heading and the word #emph[tacet]
  instead of music. `#set movements(tacet: omit)` leaves the line out, and
  `movements.tacet-text` changes the word.
- A part that is present but only rests (`#part(viola)[ R*48 ]`) is not tacet:
  it is engraved as written, as a multi-bar rest.

#example(part: "viola", page: true, ```rastrum
#movement(title: "Allegro")[
  #part(violin1, name: "Violin I")[ c'1 | d1 |. ]
  #part(viola, name: "Viola")[ c1 | b,1 |. ]
]
#movement(title: "Adagio")[ #part(violin1)[ e'1 |. ] ]
#movement(title: "Presto")[ #part(violin1)[ c'1 |. ] #part(viola)[ c1 |. ] ]
```)

= Cues
<cues>
A #cross-link("/guide/cues.typ")[cue] reads the cued part in the same movement:
`#cue(@oboe)[R*2]` in the second movement shows what the oboe plays in the
second movement, in those bars. Cueing a player who is tacet in that movement
is an error, and a cue cannot reach into another movement.

#example(fail: true, ```rastrum
#movement[ #part(flute)[ c'1 ] #part(oboe)[ c'1 ] ]
#movement(title: "Adagio")[ #part(oboe)[ #cue(@flute)[R] ] ]
```)

= Staves on a movement's first system
<staves-on-a-movements-first-system>
By default, the first system of a movement shows a staff for every player who
plays in that movement, with full names, even players who rest for the whole of
that system. Tacet players get no staff. Later systems follow
`staves.hide-empty` as usual. `movements.first-system` chooses another
convention:

#table(
  columns: 3,
  table.header([`movements.first-system`], [The first system shows], [Typical use]),
  [`playing` (default)],
  [every player with music in the movement],
  [most full scores: the movement's forces at a glance],
  [`all`],
  [every player in the work, with #emph[tacet] on the staves of those who sit it out],
  [scores that show the whole roster on each movement's first page],
  [`sounding`],
  [only the staves with notes on that system],
  [large scores that save space from the first bar],
)

`#set movements(tacet-list: on)` adds a line above a movement's first system naming
the tacet players, such as #emph[Trombones 1–3, Tuba tacet]. It goes well with
`playing` and `sounding`, where those players have no staff.

```rastrum
#set movements(first-system: all)
#movement(title: "Allegro")[ #part(flute, name: "Flute")[ c'1 |. ] #part(oboe, name: "Oboe")[ a'1 |. ] ]
#movement(title: "Air")[ #part(flute)[ e'1 | d1 |. ] ]
```

The first system of each movement is also indented, by its full names or, in
part scores and solos on paper, by 6 staff spaces.
`#set layout(first-indent: …)` changes that: see
#cross-link("/layout/templates.typ", reference: <first-system-indent>)[Indent of the first system].

= Headings and page layout
<headings-and-page-layout>
The title block prints once, on the first page, from the work's header fields.
Each movement then starts with a heading built from its number, its name and
its own header fields.

#table(
  columns: 3,
  table.header([Setting], [Default], [Values]),
  [`movements.numbers`],
  [`roman`],
  [`roman` (I. Allegro), `arabic` (1. Allegro), `none` (Allegro)],
  [`movements.start`],
  [`auto`],
  [`auto` (a new page in the full score, a new system under the heading in part scores and on a page of `auto` height), `system`, `page`, `odd-page`],
  [`movements.heading-align`],
  [`center`],
  [`center`, `left`],
  [`movements.heading-size`],
  [13],
  [points],
  [`movements.gap`],
  [4],
  [space above a heading that starts mid-page, in staff spaces],
  [`movements.first-system`],
  [`playing`],
  [see above],
  [`movements.tacet-list`],
  [off],
  [on, off],
  [`movements.tacet`],
  [`line`],
  [`line`, `omit`],
  [`movements.tacet-text`],
  [`tacet`],
  [any text],
  [`movements.attacca-text`],
  [`attacca`],
  [any text],
)

These are style settings, so the full score and the parts can differ in the
usual way: `#set part(movements: (start: page))`. The whole work uses one
staff size, chosen from its largest movement unless `page.staff-space` sets it.

Headings are centered on the page, under the title:

#example(page: true, ```rastrum
#set page(width: 120mm, height: auto, margin: 8mm)
#set info(title: [Sonatina])
#set movements(start: system)
#movement(title: "Allegro")[ #part(flute)[ c'4 d e f | g1 |. ] ]
#movement(title: "Adagio")[ #set info(composer: [after Clementi]) #part(flute)[ e'2 d | c1 |. ] ]
```)

A movement's subtitle and its line of tacet players are centered with the
heading. Its poet stays at the left and its composer at the right. On a page
#cross-link("/layout/pages.typ", reference: <auto-size>)[sized to fit the music], the headings are centered over
the music, or under the title where that is wider.

To start headings at the left margin instead, write
`#set movements(heading-align: left)`.

== Attacca
<attacca>
`#attacca`, written anywhere in a movement's music, prints #emph[attacca] after the
movement's last bar, or your own text: `#attacca[attacca subito]`. It also
keeps the next movement on the same page in every output, whatever
`movements.start` says, since a player who must go straight on cannot turn a
page. Write it in one part; it applies to the whole movement.

= Choosing movements
<choosing-movements>
`rastrum build` writes every movement. To engrave only some:

```sh
rastrum compile score.ras --movement 2              # the full score of movement II
rastrum compile score.ras --movement adagio         # the same, by handle
rastrum compile score.ras --part horn1 --movement 2
rastrum build score.ras --movement 1 --movement 3
```

In Typst, `movements:` picks them, and `movement-titles` lists them. A single
movement embedded in a document leaves out its heading unless you pass
`header: true`:

```typst
#score(read("quartet.ras"), loader: p => read(p), movements: ("adagio",))
#movement-titles(read("quartet.ras"), loader: p => read(p))   // ("Allegro con brio", "Adagio")
```

= Mistakes
<mistakes>
A work with movements keeps its music inside them. A part with music at the
top level of such a work is an error, and so is a work-level `#global[ … ]`,
whose spacers would count bars that belong to movements:

#example(fail: true, ```rastrum
#part(flute)[ c'1 ]
#movement(title: "Allegro")[ #part(flute)[ d'1 ] ]
```)

A part with no body in a work without movements is an error that says what
the form is for.
