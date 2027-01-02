#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Multi-file projects")

Large works are easier to manage when each part, set of lyrics or house style
has its own file. `#include "path"` inserts a file's contents where it appears,
as in Typst. Paths are relative to the file that contains the `#include`, and
files may include other files.

`#include` works anywhere:

#table(
  columns: 3,
  table.header([Where], [Example], [The file contains]),
  [top level],
  [`#include "parts/flute.ras"`],
  [parts, header fields, variables],
  [part body],
  [`#part(horn)[ #include "horn.ras" ]`],
  [music, staves, lyrics],
  [music],
  [`c4 d #include "motif.ras" e f`],
  [music],
  [lyrics],
  [`#lyrics[#include "verse1.txt"]`],
  [syllables],
  [style block],
  [`#include "house.ras"`],
  [style settings],
)

A typical project:

```text
evening-song/
├── score.ras
├── house.ras
├── parts/
│   ├── soprano.ras
│   └── piano.ras
└── lyrics/
    └── verse1.txt
```

#example(file: "house.ras", ```rastrum
#set bar-numbers(show: all)
#set slurs(max-height: 2.4)
```)

#example(file: "parts/soprano.ras", ```rastrum
#part(soprano)[
  d4-mp g a | b2 a4 | g4( a) b | a2. |
  #lyrics[#include "../lyrics/verse1.txt"]
]
```)

#example(file: "lyrics/verse1.txt", ```rastrum
Now the day | is o- | ver, night | falls
```)

```rastrum
#set info(title: [Evening Song])
#key(g, major)
#meter(3/4)
#include "house.ras"
#include "parts/soprano.ras"
```

Errors in an included file are reported with that file's name and its own line
numbers. Including a file from itself, directly or indirectly, is an error.

= Works with movements
<works-with-movements>
A work in several #cross-link("/guide/movements.typ")[movements] is usually split in one of two
ways. Both need one line per movement in the main file.

== One file per movement
<one-file-per-movement>
Each movement is a file that holds the whole `#movement[ … ]` block, with every
part. This suits writing a movement at a time.

```text
quartet/
├── rastrum.toml
├── score.ras          title, house style, the movements
├── 1-allegro.ras      #movement(allegro, title: "Allegro")[ … every part … ]
└── 2-adagio.ras
```

#example(file: "1-allegro.ras", ```rastrum
#movement(allegro, title: "Allegro")[
  #meter(4/4)
  #part(violin, name: "Violin")[ c''2 g | c1 |. ]
  #part(cello, name: "Violoncello")[ c,1 | c |. ]
]
```)

#example(file: "2-adagio.ras", ```rastrum
#movement(adagio, title: "Adagio")[
  #meter(3/4)
  #part(violin)[ e''2. | d |. ]
  #part(cello)[ c2. | e |. ]
]
```)

```rastrum
#set info(title: [Duo])
#include "1-allegro.ras"
#include "2-adagio.ras"
```

== One file per player
<one-file-per-player>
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

Each movement includes every player's file in that player's part, so the
movement knows who plays; a player with no part in it is tacet:

#example(file: "parts/violin/2.ras", ```rastrum
e''2. | d |.
```)

#example(file: "parts/cello/2.ras", ```rastrum
c2. | e |.
```)

```rastrum
#movement(adagio, title: "Adagio")[
  #meter(3/4)
  #part(violin, name: "Violin")[ #include "parts/violin/2.ras" ]
  #part(cello, name: "Violoncello")[ #include "parts/cello/2.ras" ]
]
```

- The file holds only that player's music, staves and lyrics.
- A missing file is an error that names the path, so a misnamed file never
  silently makes a player tacet.
- A player can also be written out in full in the movement, instead of from a
  file.
- Any layout works: `#include "2-adagio/viola.ras"` reads files laid out by
  movement.

= The project file
<the-project-file>
An optional `rastrum.toml` marks the project's folder. It says what goes in, what
comes out and which Rastrum makes it; the `.ras` files say what the music is and how
it looks.

```toml
[project]
main = "score.ras"            # the main file
output = "build/"             # where build and parts write (optional)
rastrum = "0.2.0"             # the version of Rastrum it is for (optional)

[layouts.score]               # what build writes: the full score,

[layouts.flutes]              # a part score that two players share,
template = "parts"
parts = ["flute1", "flute2"]

[layouts.parts]               # and one for each of the others
template = "parts"
per-player = true
```

#table(
  columns: 2,
  table.header([In `rastrum.toml`], [In the `.ras` files]),
  [the main file],
  [the files it includes],
  [which scores and part scores there are, and who is in each],
  [the players, their music and their cues],
  [settings of one layout],
  [the house style; settings of all full scores or all part scores],
  [where the files go],
  [the title, composer and other header fields],
  [the version of Rastrum],
  [],
)

With it:

- `rastrum build`, `rastrum parts`, `rastrum check` and `rastrum compile` need
  no file. They look for `rastrum.toml` in the current folder and its parents,
  as `cargo` and `typst` do, so they work from any subfolder.
- Compiling a file that the main file includes engraves it in context.
  `rastrum compile 2-adagio.ras` engraves movement II with the work's players
  and style, and `rastrum compile parts/viola/3.ras` engraves the viola
  part of movement III. Errors are reported as for the whole project. Without
  a project file, compiling an included file on its own works as before.
- `build` writes to `output`: `build/score.pdf` and `build/score.parts/`.
- `build` writes exactly the `[layouts.…]` that are listed: the full score, part scores, a vocal
  score, a part score for players who share a stand. `rastrum layouts` shows them with their
  files, and `--layout flutes` picks one. With none listed, there are the full score and a part
  score for each player. See #cross-link("/layout/parts.typ", reference: <layouts>)[Layouts].
- Editors use it too: the errors, the preview and the exports of any file of the
  project are the ones the command line gives. See
  #cross-link("/integration/language-server.typ", reference: <the-main-file>)[Language server].

`rastrum build --watch` (on `compile` and `parts` too) rebuilds whenever any
file of the project changes, until you stop it with Ctrl-C, and `rastrum preview` shows the score in the browser as you edit any of its files. An edit
to one movement's file lays out only that movement again; see
#cross-link("/integration/live-preview.typ")[Live preview].

For a full-size example, see
#cross-link("/guide/large-project.typ")[A large project].

= Pinning the version
<pinning-the-version>
A later Rastrum may space or place something differently, or read a file in another way.
`rastrum = "0.2.0"` under `[project]` pins the project to the version it was made with, so
that a score never changes unnoticed. Whichever Rastrum you run, the project is engraved by
the version it is pinned to:

```text
$ rastrum build
fetching Rastrum 0.2.0, which /music/quartet/rastrum.toml asks for
wrote /music/quartet/build/score.pdf
```

The first time, that release is downloaded from GitHub, checked and kept. After that it is run
from where it is, beside any others, and needs no network. The
#cross-link("/integration/language-server.typ")[language server] and the
#cross-link("/integration/desktop-editor.typ")[desktop editor] do the same, so the errors, the
preview and the exports are those of the pinned version too.

A pin promises:

#table(
  columns: 2,
  table.header([Pinned], [How]),
  [the engraving], [it is the pinned version's own],
  [the fonts that come with Rastrum], [those built into the pinned version: Bravura, Noto Serif, Noto Sans and Noto Music],
  [Typst], [the one built into the pinned version, even if the `rastrum` you run #cross-link("/getting-started/installation.typ", reference: <using-the-typst-you-already-have>)[uses an installed one]],
  [Typst packages], [each import names its version, such as `@preview/cetz:0.4.0`],
)

It does not cover other fonts, which come from your system or the project's `[fonts] paths`:
keep those in the project to have the same everywhere.

- `"0.2"` takes any version that starts with 0.2: one that is already there, else the newest
  release.
- `--any-version` engraves the project with the `rastrum` you run instead. So does
  `--typst`, if that is the pinned version, with the Typst it names.
- `rastrum versions` #cross-link("/integration/cli.typ", reference: <rastrum-versions>)[lists, fetches and removes versions].
- `rastrum new --movements` pins the project to the version that creates it. A project without
  a pin is engraved by the version you run.
- A Typst document pins its version by itself, in
  `#import "@preview/rastrum:0.2.0"`. It does not read the pin in `rastrum.toml`.
- Rastrum 0.1.0 came out before pins and cannot read a `rastrum.toml` with one, so a project
  cannot be pinned to it. The versions after it can be fetched.

If the version cannot be fetched, the command line stops. Editors go on with their own version
and say so in `rastrum.toml`.

== Moving to a newer version
<moving-to-a-newer-version>
Rastrum does not read old files with their old meaning: a project stays with its version until you
move it. `rastrum migrate`, run by the newer version, does that:

```text
$ rastrum migrate
notes.typ:
  @preview/rastrum:0.2.0 → 0.3.0
parts/flute.ras:
  line 12: `stacato` → `staccato` (a command with a similar name exists)
rastrum.toml:
  rastrum 0.2.0 → 0.3.0
score.ras:
  @preview/cetz:0.2.2 → 0.5.3
  line 3: `time` → `meter` (the command was renamed)
the project is for Rastrum 0.3.0: compare the pages with the old ones
```

- The pin becomes this version, as exact as it was (`"0.2"` becomes `"0.3"`).
- Errors that the new version finds and has one fix for are fixed: a command that was renamed,
  such as `#time`, which is `#meter` since 0.3, gets its new name. Others are listed for you to
  correct. This includes the scores that the project's Typst documents hold and read.
- The first note of a staff that starts with a `#clef` is read from that clef since 0.3, and not from
  the instrument's own. It gets the octave marks with which it stays the same note. A note in a
  variable that starts several staves may need different marks in each: those are listed for you.
  (For a score with no pin, add `rastrum = "0.2"` to a `rastrum.toml` first.)
- Imports of the Rastrum package in the project's `.typ` and `.ras` files get the version that
  comes with this Rastrum.
- If the full score fails in another Typst package, that package gets its newest version for the
  new Typst, provided the score then works. Packages that still work keep their version. Typst
  documents are not compiled: check those yourself.

To move one Typst document that is in no project, name it: `rastrum migrate notes.typ`. See
#cross-link("/integration/typst.typ", reference: <moving-a-document>)[Moving a document to a newer version].

`--dry-run` shows all this without writing anything. Commit the project first, and keep a PDF
of the old version to compare with.

= Starting a project
<starting-a-project>
The #cross-link("/integration/desktop-editor.typ", reference: <new-scores>)[new score wizard] of the desktop
editor creates a project from the players and movements you choose. On the
command line, `rastrum new` with `--movements` creates the folder, a `rastrum.toml` that lists the outputs and pins the version, a main
file, and the movement or part files. The first movement gives every player's
names:

```sh
rastrum new quartet --instruments violin,violin,viola,cello \
  --movements "Allegro con brio,Adagio,Presto" --layout by-player
```

Repeated instruments get numbered labels (`violin1`, `violin2`), and each
movement a handle from its name (`allegro-con-brio`). `--layout by-movement`,
one file per movement, is the default.

Without movements, `--layout by-player` makes a file for every player, and
`global.ras` for the key, meter and marks they share. `--ensemble` takes the
players in the #cross-link("/guide/ensembles.typ")[shorthand of orchestras]:

```sh
rastrum new symphony --layout by-player \
  --ensemble "3(III=picc).2.2.2 - 4.2.3.1 - timp.perc(2) - hp - strings"
```

= In Typst
<in-typst>
Typst plugins cannot read files themselves. Pass a loader, defined in #emph[your]
document so paths resolve next to it. Every `#include` goes through the loader:

```typst
#score(read("score.ras"), loader: path => read(path))
```

`load-includes` collects every file the score needs, so you can also pass the
files yourself: `files: ("parts/flute.ras": read("parts/flute.ras"))`.

= On the command line
<on-the-command-line>
`rastrum compile score.ras` reads included files from disk relative to
`score.ras`. `rastrum check` reports problems across all of them. Typst
documents name the main file themselves, so `rastrum.toml` only affects the
command line and editors. A document can read a layout from it:
`layout: toml("rastrum.toml").layouts.flutes`.

= Full score and part scores
<full-score-and-part-scores>
A project written this way gives the full score and a part score for every
player: `rastrum build score.ras`. `#set score(…)` and `#set part(…)` set the
page size, header and style for each, and parts can #cross-link("/guide/cues.typ")[cue] each other
across files, since cues refer to parts by label rather than by file. Vocal scores, shared part
scores and other selections of the players are
#cross-link("/layout/parts.typ", reference: <layouts>)[layouts] in `rastrum.toml`.
See #cross-link("/layout/parts.typ")[Full score and part scores].
