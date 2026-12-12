# Multi-file projects

Large works are easier to manage when each part, set of lyrics or house style
has its own file. `include "path"` inserts a file's contents where it appears.
Paths are relative to the file that contains the `include`, and files may
include other files.

`include` works anywhere:

| Where | Example | The file contains |
|---|---|---|
| top level | `include "parts/flute.ras"` | parts, header fields, variables |
| part body | `part <horn> { include "horn.ras" }` | music, staves, lyrics |
| music | `c4 d include "motif.ras" e f` | music |
| lyrics | `lyrics include "verse1.txt"` | syllables |
| style block | `style { include "house.style" }` | style settings |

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
part <soprano> {
  d4 #mp g a | b2 a4 | g4( a) b | a2. |
  lyrics include "../lyrics/verse1.txt"
}
```

```rastrum,file=lyrics/verse1.txt
Now the day is | o- ver, | night is draw- | ing
```

```rastrum
title "Evening Song"
#key(g, major)
#time(3/4)
style { include "house.style" }
include "parts/soprano.ras"
```

Errors in an included file are reported with that file's name and its own line
numbers. Including a file from itself, directly or indirectly, is an error.

## In Typst

Typst plugins cannot read files themselves. Pass a loader, defined in *your*
document so paths resolve next to it:

```typst
#score(read("score.ras"), loader: path => read(path))
```

`load-includes` collects every file the score needs, so you can also pass the
files yourself: `files: ("parts/flute.ras": read("parts/flute.ras"))`.

## On the command line

`rastrum compile score.ras` reads included files from disk relative to
`score.ras`. `rastrum check` reports problems across all of them.

## Full score and part scores

A project written this way gives the full score and a part score for every
player: `rastrum build score.ras`. `score { … }` and `parts { … }` blocks set the
page size, header and style for each, and parts can [cue](cues.md) each other
across files, since cues refer to parts by label rather than by file. See
[Full score and part scores](../layout/parts.md).
