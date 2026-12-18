#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Language server")

`rastrum lsp` speaks the #link("https://microsoft.github.io/language-server-protocol/")[Language Server
Protocol] over
standard input and output. It is part of the `rastrum` command, so there is
nothing else to install; #cross-link("/integration/editors.typ")[Editors] shows how each editor starts
it.

= What it does
<what-it-does>
#strong[Diagnostics.] Every error and warning of `rastrum check`, as you type,
in every file of the project (a file the main file includes gets its own).
Each has its code (`E0006`; `rastrum explain E0006` explains it), its notes
and help, and the places it relates to. Where the compiler suggests a fix
(`#stacato` → `#staccato`), the editor offers it as a quick fix.

#strong[Completion.] After `#`, the commands that fit where you are (top-level
commands at the top level, music commands in music), each as a snippet with
its required arguments and its brackets: `#tuplet` inserts
`#tuplet(ratio)[ … ]`. In a command's parentheses, its named arguments and
their values (`#mark(enclosure: ` offers `box`, `circle`, `none`); in
`#part(`, the instruments; in `#set beams(`, the group's style settings, with
their type and default; in `#set page(`, Typst's page arguments and the
`page` settings (`binding`, `first-side`, `gutter`, …), with every paper
and tablet size after `paper: `; after `#set` and `#show`, the elements; after
`#show names:`, `none` (for an element or part that can be hidden) and
`set text(…)`; after `@`,
the project's part labels; after a note's `-`, dynamics and hairpins; after
`#`, the variables of the file. At the top level, typing `template` offers
whole #link(<templates>)[score templates].

#strong[Hovers.] On a command, its signature, documentation, arguments and an
example; on a style setting, its type, default and meaning; on an element or
style group, what it styles; on an instrument, its name, clefs and
transposition; on a note, its pitch (with the key's accidental and the octave
relative entry chose), duration, bar and beat:

```text
F♯5 · quarter
bar 3, beat 2 · @flute
```

#strong[Inlay hints], all configurable:

#table(
  columns: 3,
  table.header([Hint], [Shown], [Setting]),
  [Bar numbers],
  [`m.5` before the first note of each bar],
  [`inlayHints.barNumbers`: `every`, `line` (the first bar on each line) or `off`; `inlayHints.barPrefix`],
  [Pitches],
  [`F♯4` after each note],
  [`inlayHints.pitches`],
  [Durations],
  [`8` after a note written without a duration],
  [`inlayHints.durations`],
)

#strong[Navigation.] The outline lists parts, staves, movements and variables;
brackets fold; #emph[go to definition] goes from `#motif` to its `#let` and from
`@oboe` to its `#part`, across the project's files; #emph[find references] lists
their uses; `#include "path"` is a link to the file.

#strong[The preview], below.

= The main file
<the-main-file>
A file that another includes is checked as part of the whole project: the
main file named by `rastrum.toml`, or else a `.ras` file in the same folder
or up to two above that includes it. Its diagnostics, hints and hovers then
know the key, meter, variables and parts the main file sets.

= The preview
<the-preview>
The command `rastrum.preview` starts the #cross-link("/integration/live-preview.typ")[live preview]
inside the language server and returns its address; the editor shows it (VS
Code beside the editor, others in the browser). The preview compiles from the
editor's unsaved text, so it follows typing, not saving.

- #strong[Click-to-source.] A click on a note, rest or chord, or on a dynamic,
  hairpin, slur, tie, text, mark, lyric, chord symbol, line, clef, key
  signature, meter, barline or bar number, sends `window/showDocument` to the
  editor, which opens the file and selects what wrote it (see
  #cross-link("/integration/live-preview.typ")[Live preview]).
- #strong[The preview follows the cursor.] `rastrum.reveal` with a position
  highlights the note there and scrolls to it. VS Code, Neovim and Emacs send
  it as the cursor moves (`preview.followCursor`).
- #strong[The editor follows the preview] (`preview.syncScroll`). As the preview
  is scrolled, the editor shows the start of the system in view, without
  taking the focus.

How it works: the engraver records where it drew each note and where the note
is written, and the preview finds each system on the typeset pages. See
#cross-link("/design/editor-toolkit.typ")[The editor toolkit].

= Settings
<settings>
Clients send settings as `initializationOptions` and again, under `rastrum`,
with `workspace/didChangeConfiguration`:

```json
{
  "inlayHints": { "barNumbers": "every", "barPrefix": "m.", "pitches": false, "durations": false },
  "preview": { "followCursor": true, "syncScroll": false, "openBrowser": false, "port": 0 },
  "compileArgs": ["--paper", "a5"],
  "debounce": 200
}
```

`preview.openBrowser` opens the preview in the browser when it starts, for
editors without a web view. `preview.port` fixes its port (0: any free one).
`compileArgs` are command-line options for every compilation. `debounce` is
how long to wait after a keystroke before checking, in milliseconds.

= Commands
<commands>
Run with `workspace/executeCommand`. The first argument is the document's
URI.

#table(
  columns: 3,
  table.header([Command], [Arguments], [Result]),
  [`rastrum.preview`],
  [uri],
  [`{ "url", "port" }`: starts the preview, or points it at this file's project],
  [`rastrum.stopPreview`],
  [],
  [],
  [`rastrum.reveal`],
  [uri, position],
  [`true` if the note there is drawn; highlights it in the preview],
  [`rastrum.export`],
  [uri, `"pdf"` | `"svg"` | `"png"`],
  [`{ "path" }`, next to the main file],
  [`rastrum.exportParts`],
  [uri],
  [`{ "path" }`: the full score, and every part score in `<score>.parts/`],
  [`rastrum.profile`],
  [uri],
  [`{ "markdown" }`: the #cross-link("/integration/cli.typ", reference: <rastrum-profile>)[profile] table],
  [`rastrum.templates`],
  [],
  [the score templates: `[{ "id", "title", "doc", "snippet" }]`],
)

= Templates
<templates>
#table(
  columns: 2,
  table.header([Id], []),
  [`melody`],
  [one instrument on one staff],
  [`piano`],
  [a piano score, two staves],
  [`satb`],
  [soprano, alto, tenor and bass with lyrics],
  [`string-quartet`],
  [two violins, viola and cello],
  [`lead-sheet`],
  [a melody with chord symbols],
  [`work`],
  [a work in movements],
)

= Protocol notes
<protocol-notes>
Positions are UTF-16, the protocol's default. Documents are synchronized
whole on every change. Diagnostics are published for every file of a
project, with the document's version.
