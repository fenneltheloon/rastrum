# Movements

A work in several movements, such as a sonata, a symphony, a song cycle or a
suite, is one project with one title. Each movement goes in a
`#movement[ … ]` block. `rastrum build` still writes one full score and one part
score per player, and each part score runs through every movement.

```rastrum,page
#title[String Quartet No. 1]
#composer[A. Composer]

#movement(<allegro>, title: "Allegro con brio")[
  #key(c, minor)
  #time(4/4)
  #part(<violin1>, name: "Violin I", short: "Vln. I")[ g'4 g g eb | f2 d | c1 |. ]
  #part(<violin2>, name: "Violin II", short: "Vln. II")[ c1 | b,2 b | c1 |. ]
  #part(<viola>)[ g1 | g2 f | eb1 |. ]
  #part(<cello>, name: "Violoncello", short: "Vc.")[ c,1 | e2 g | c1 |. #attacca ]
]

#movement(<adagio>, title: "Adagio")[
  #key(ab, major)
  #time(3/4)
  #part(<violin1>)[ c'2. | bb4( ab g) | ab2. |. ]
  #part(<cello>)[ ab2. | c2. | ab2. |. ]
]
```

The full score prints the title block once, then a heading for each movement:
**I. Allegro con brio**, **II. Adagio**. The second violin and the viola do not
play in the Adagio, so the full score leaves out their staves there, and
their part scores print *II. Adagio – tacet* in its place.

## The movement block

```text
#movement(<handle>, title: "Full name")[ … ]
```

- `title:` is the movement's full name, printed in its heading. It is
  optional: `#movement[ … ]` gives a heading with just the number.
- The handle in angle brackets, the first argument, is how the rest of the project names the
  movement, and is never printed. It is a lowercase name, different for each
  movement and from every part label. It is optional too.
- Movements are numbered from 1 in the order they appear. Wherever a movement
  is named, its handle or its number works: `--movement adagio` or
  `--movement 2`, `movements: ("adagio", 3)` in Typst. Handles keep references
  right when movements are reordered or one is added.

A movement holds what the top level of a file holds, for that movement only:

- **Parts**, with their music.
- **Header fields** belong to the movement's heading, not the title block:
  `#title[…]` (the same as `title:`), `#subtitle`, `#composer`, `#poet` or
  `#lyricist`, `#arranger` and `#dedication`. A song cycle can give each song its
  poet, and a collection each piece its composer.
- **Commands** such as `#key`, `#time`, `#tempo` and `#transpose`, and
  `#global[ … ]`, apply to every part in that movement.
- **Variables** (`#let`) are visible in that movement only. Giving one the name
  of a variable of the whole work is an error.
- **`#style[ … ]`** applies to that movement. `page.*` settings there give a
  warning and are ignored, since a movement does not get its own paper.
- **`#score[ … ]` and `#parts[ … ]`** apply to that movement's share of those
  outputs, on top of the work's own blocks.
- **`#include`** works as usual. A movement can live in its own file, and a file
  can hold a whole `#movement[ … ]` block. See
  [Multi-file projects](multi-file.md).

Movements do not nest.

## What carries over

Everything written at the top level of the work applies to every movement, as
a starting point that each movement can change: `#key`, `#time`, `#tempo`,
`#transpose`, `#style` and `#let`. Nothing carries from one movement to the next.
A key change at the end of the first movement does not reach the second, and
each movement starts with full key and time signatures and full instrument
names.

```rastrum
#time(3/4)
#style[ names.show: full ]
#movement(title: "Menuetto")[ #part(<flute>)[ c'2 d4 | e2. |. ] ]
#movement(title: "Trio")[ #key(f, major) #part(<flute>)[ a'2 bb4 | c2. |. ] ]
#movement(title: "Menuetto da capo")[ #part(<flute>)[ c'2 d4 | e2. |. ] ]
```

In each movement these start again:

| What | Default | Setting |
|---|---|---|
| bar numbers (pickup bar 0, then 1) | each movement from 1 | `bar-numbers.restart`: `movement` or `never` |
| automatic rehearsal marks | each movement from A | `marks.rehearsal-restart`: `movement` or `never` |
| multi-bar rests | never folded across movements | (none) |

Each movement ends with a final barline unless you write another.

## Players across movements

A part label names a player for the whole work. `#part(<violin1>)[ … ]` in two
movements is the same player, so they get one part score, and
[cues](cues.md), `#parts(part: violin1)`, `--part violin1` and Typst's
`part: "violin1"` all work as for a single movement.

### The player list (optional)

A `#part` without a body, at the top level of the work, lists a player: their
label, names, and place in score order.

```rastrum
#title[Divertimento]
#part(<flute>, name: "Flute", short: "Fl.")
#part(<oboe>, name: "Oboe", short: "Ob.")
#part(<horn1>, name: "Horn in F", short: "Hn.")

#movement(title: "Allegro")[
  #part(<horn1>)[ c'2 g | c1 |. ]
  #part(<flute>)[ e'2 d | c1 |. ]
]
#movement(title: "Romanze")[
  #part(<oboe>)[ a'2 b | c1 |. ]
  #part(<flute>)[ c'1 | c |. ]
]
```

With a player list:

- Score order follows the list in every movement, whatever order the parts are
  written in inside a movement.
- A part in a movement that is not on the list is an error that suggests the
  closest label, which catches `#part(<vilin1>)` in the third movement.
- Names come from the list. A movement can change a player's names for itself
  by giving them again: `#part(<clarinet1>, name: "Clarinet in A")[ … ]`.

Without a list, everything is inferred from the part labels as written. A
player's names come from where they first appear, and score order is the order
of first appearance. A player who first appears in a later movement goes after
the part written before it in that movement, so a piccolo that joins in the
finale lands next to the flute rather than at the bottom.

A project that wants every label checked can require the list in its
[project file](multi-file.md#the-project-file): `require-player-list = true`.

### Tacet

A player with no part in a movement is *tacet* in it.

- In the full score, that movement has no staff for them (see below for other
  conventions).
- In their part score, the movement prints its heading and the word *tacet*
  instead of music. `movements.tacet: omit` leaves the line out, and
  `movements.tacet-text` changes the word.
- A part that is present but only rests (`#part(<viola>)[ R*48 ]`) is not tacet:
  it is engraved as written, as a multi-bar rest.

`#tacet(<violin2>, <viola>)` inside a movement says so outright. It is needed
with [one file per player](multi-file.md#one-file-per-player), and is an error for a
player who has music in that movement.

```rastrum,part=viola,page
#part(<violin1>, name: "Violin I")
#part(<viola>, name: "Viola")
#movement(title: "Allegro")[ #part(<violin1>)[ c'1 | d1 |. ] #part(<viola>)[ c1 | b,1 |. ] ]
#movement(title: "Adagio")[ #tacet(<viola>) #part(<violin1>)[ e'1 |. ] ]
#movement(title: "Presto")[ #part(<violin1>)[ c'1 |. ] #part(<viola>)[ c1 |. ] ]
```

## Cues

A [cue](cues.md) reads the cued part in the same movement:
`#cue(part: oboe)[R*2]` in the second movement shows what the oboe plays in the
second movement, in those bars. Cueing a player who is tacet in that movement
is an error, and a cue cannot reach into another movement.

```rastrum,fail
#part(<flute>)
#part(<oboe>)
#movement[ #part(<flute>)[ c'1 ] #part(<oboe>)[ c'1 ] ]
#movement(title: "Adagio")[ #part(<oboe>)[ #cue(part: flute)[R] ] ]
```

## Staves on a movement's first system

By default, the first system of a movement shows a staff for every player who
plays in that movement, with full names, even players who rest for the whole of
that system. Tacet players get no staff. Later systems follow
`staves.hide-empty` as usual. `movements.first-system` chooses another
convention:

| `movements.first-system` | The first system shows | Typical use |
|---|---|---|
| `playing` (default) | every player with music in the movement | most full scores: the movement's forces at a glance |
| `all` | every player in the work, with *tacet* on the staves of those who sit it out | scores that show the whole roster on each movement's first page |
| `sounding` | only the staves with notes on that system | large scores that save space from the first bar |

`movements.tacet-list: on` adds a line above a movement's first system naming
the tacet players, such as *Trombones 1–3, Tuba tacet*. It goes well with
`playing` and `sounding`, where those players have no staff.

```rastrum
#style[ movements.first-system: all ]
#part(<flute>, name: "Flute")
#part(<oboe>, name: "Oboe")
#movement(title: "Allegro")[ #part(<flute>)[ c'1 |. ] #part(<oboe>)[ a'1 |. ] ]
#movement(title: "Air")[ #part(<flute>)[ e'1 | d1 |. ] ]
```

## Headings and page layout

The title block prints once, on the first page, from the work's header fields.
Each movement then starts with a heading built from its number, its name and
its own header fields.

| Setting | Default | Values |
|---|---|---|
| `movements.numbers` | `roman` | `roman` (I. Allegro), `arabic` (1. Allegro), `none` (Allegro) |
| `movements.start` | `auto` | `auto` (a new page in the full score, a new system under the heading in part scores), `system`, `page`, `odd-page` |
| `movements.heading-align` | `left` | `left`, `center` |
| `movements.heading-size` | 13 | points |
| `movements.gap` | 4 | space above a heading that starts mid-page, in staff spaces |
| `movements.first-system` | `playing` | see above |
| `movements.tacet-list` | off | on, off |
| `movements.tacet` | `line` | `line`, `omit` |
| `movements.tacet-text` | `tacet` | any text |
| `movements.attacca-text` | `attacca` | any text |

These are style settings, so the full score and the parts can differ in the
usual way: `#parts[ #style[ movements.start: page ] ]`. The whole work uses one
staff size, chosen from its largest movement unless `page.staff-space` sets it.

### Attacca

`#attacca`, written anywhere in a movement's music, prints *attacca* after the
movement's last bar, or your own text: `#attacca[attacca subito]`. It also
keeps the next movement on the same page in every output, whatever
`movements.start` says, since a player who must go straight on cannot turn a
page. Write it in one part; it applies to the whole movement.

## Choosing movements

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

## Mistakes

A work with movements keeps its music inside them. A part with music at the
top level of such a work is an error, and so is a work-level `#global[ … ]`,
whose spacers would count bars that belong to movements:

```rastrum,fail
#part(<flute>)[ c'1 ]
#movement(title: "Allegro")[ #part(<flute>)[ d'1 ] ]
```

A part with no body in a work without movements is an error that says what
the form is for.
