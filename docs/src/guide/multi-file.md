# Multi-file projects

Large works are easier to manage when each part, set of lyrics or house style
has its own file. `#include "path"` inserts a file's contents where it appears,
as in Typst. Paths are relative to the file that contains the `#include`, and
files may include other files.

`#include` works anywhere:

| Where | Example | The file contains |
|---|---|---|
| top level | `#include "parts/flute.ras"` | parts, header fields, variables |
| part body | `#part(<horn>)[ #include "horn.ras" ]` | music, staves, lyrics |
| music | `c4 d #include "motif.ras" e f` | music |
| lyrics | `#lyrics[#include "verse1.txt"]` | syllables |
| style block | `#style[ #include "house.style" ]` | style settings |

A typical project:

```text
evening-song/
├── score.ras
├── house.style
├── parts/
│   ├── soprano.ras
│   └── piano.ras
└── lyrics/
    └── verse1.txt
```

```rastrum,file=house.style
bar-numbers.show: all
slurs.max-height: 2.4
```

```rastrum,file=parts/soprano.ras
#part(<soprano>)[
  d4 #mp g a | b2 a4 | g4( a) b | a2. |
  #lyrics[#include "../lyrics/verse1.txt"]
]
```

```rastrum,file=lyrics/verse1.txt
Now the day is | o- ver, | night is draw- | ing
```

```rastrum
#title[Evening Song]
#key(g, major)
#time(3/4)
#style[ #include "house.style" ]
#include "parts/soprano.ras"
```

Errors in an included file are reported with that file's name and its own line
numbers. Including a file from itself, directly or indirectly, is an error.

## Works with movements

A work in several [movements](movements.md) is usually split in one of two
ways. Both need one line per movement in the main file.

### One file per movement

Each movement is a file that holds the whole `#movement[ … ]` block, with every
part. This suits writing a movement at a time.

```text
quartet/
├── rastrum.toml
├── score.ras          title, player list, house style
├── 1-allegro.ras      #movement(<allegro>, title: "Allegro")[ … every part … ]
└── 2-adagio.ras
```

```rastrum,file=1-allegro.ras
#movement(<allegro>, title: "Allegro")[
  #time(4/4)
  #part(<violin>)[ c''2 g | c1 |. ]
  #part(<cello>)[ c,1 | c |. ]
]
```

```rastrum,file=2-adagio.ras
#movement(<adagio>, title: "Adagio")[
  #time(3/4)
  #part(<violin>)[ e''2. | d |. ]
  #part(<cello>)[ c2. | e |. ]
]
```

```rastrum
#title[Duo]
#part(<violin>, name: "Violin")
#part(<cello>, name: "Violoncello")
#include "1-allegro.ras"
#include "2-adagio.ras"
```

### One file per player

Each player has a folder with one file per movement. This suits copying a work
in one player at a time, and keeps each file short.

```text
quartet/
├── rastrum.toml
├── score.ras
└── parts/
    ├── violin1/   1.ras  2.ras  3.ras
    ├── violin2/   1.ras  3.ras
    ├── viola/     1.ras  3.ras
    └── cello/     1.ras  2.ras  3.ras
```

An `#include` whose path contains `<label>`, inside a movement, reads one file per player of the
[player list](movements.md#the-player-list-optional):

```rastrum,file=parts/violin/2.ras
e''2. | d |.
```

```rastrum,file=parts/cello/2.ras
c2. | e |.
```

```rastrum
#part(<violin>, name: "Violin")
#part(<cello>, name: "Violoncello")
#part(<viola>, name: "Viola")
#movement(<adagio>, title: "Adagio")[
  #time(3/4)
  #tacet(<viola>)
  #include "parts/<label>/2.ras"
]
```

- For each player on the list, Rastrum puts the label in place of `<label>`,
  reads that file and treats its contents as `#part(<label>)[ … ]`. The file
  holds only that player's music, staves and lyrics.
- It needs a player list, since the labels come from it.
- Players named in `#tacet(<…>)` for that movement are skipped. Any other missing
  file is an error that names the path and suggests `#tacet(<viola>)`. A missing
  file never silently means tacet: that would hide a misnamed file, and Typst
  cannot test whether a file exists.
- A player can also be written out in full in the movement, instead of from the
  pattern.
- The pattern works in folder names, file names or both:
  `"2-adagio/<label>.ras"` reads files laid out by movement.

## The project file

An optional `rastrum.toml` marks the project's folder. It holds configuration;
notation stays in `.ras` files.

```toml
[project]
main = "score.ras"            # the main file
output = "build/"             # where build and parts write (optional)
require-player-list = true    # works with movements must list their players (optional)
```

With it:

- `rastrum build`, `rastrum parts`, `rastrum check` and `rastrum compile` need
  no file. They look for `rastrum.toml` in the current folder and its parents,
  as `cargo` and `typst` do, so they work from any subfolder.
- Compiling a file that the main file includes engraves it in context.
  `rastrum compile 2-adagio.ras` engraves movement II with the work's player
  list and style, and `rastrum compile parts/viola/3.ras` engraves the viola
  part of movement III. Errors are reported as for the whole project. Without
  a project file, compiling an included file on its own works as before.
- `build` writes to `output`: `build/score.pdf` and `build/score.parts/`.

`rastrum build --watch` (on `compile` and `parts` too) rebuilds whenever any
file of the project changes, until you stop it with Ctrl-C.

## Starting a project

`rastrum new` with `--movements` creates the folder, `rastrum.toml`, a main
file with the player list, and the movement or part files:

```sh
rastrum new quartet --instruments violin,violin,viola,cello \
  --movements "Allegro con brio,Adagio,Presto" --layout by-player
```

Repeated instruments get numbered labels (`violin1`, `violin2`), and each
movement a handle from its name (`allegro-con-brio`). `--layout by-movement`,
one file per movement, is the default.

## In Typst

Typst plugins cannot read files themselves. Pass a loader, defined in *your*
document so paths resolve next to it. An `#include` with `<label>` goes through the
loader like any other include, since the player list and `#tacet` lines make every path
known in advance:

```typst
#score(read("score.ras"), loader: path => read(path))
```

`load-includes` collects every file the score needs, so you can also pass the
files yourself: `files: ("parts/flute.ras": read("parts/flute.ras"))`.

## On the command line

`rastrum compile score.ras` reads included files from disk relative to
`score.ras`. `rastrum check` reports problems across all of them. Typst
documents name the main file themselves, so `rastrum.toml` only affects the
command line and editors.

## Full score and part scores

A project written this way gives the full score and a part score for every
player: `rastrum build score.ras`. `#score[ … ]` and `#parts[ … ]` blocks set the
page size, header and style for each, and parts can [cue](cues.md) each other
across files, since cues refer to parts by label rather than by file. See
[Full score and part scores](../layout/parts.md).
