#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Language server")

`rastrum lsp` speaks the #link("https://microsoft.github.io/language-server-protocol/")[Language Server
Protocol] over
standard input and output. It is part of the `rastrum` command, so there is
nothing else to install; #cross-link("/integration/editors.typ")[Other editors] shows how each one starts
it.

= What it does
<what-it-does>
#strong[Diagnostics.] Every error, warning and piece of information of `rastrum check`, as you type
(or #link(<when-it-updates>)[only when you save]), in every file of the project (a file the main file includes gets its own).
Mistakes in Typst markup in the score's text are among them, found by Typst
(#cross-link("/reference/diagnostics.typ", reference: <typst-markup-in-text>)[Typst markup in text]).
So are those in #cross-link("/guide/typst-blocks.typ")[blocks of Typst].
Each has its code (`E0006`; `rastrum explain E0006` explains it), its notes
and help, and the places it relates to. Where the compiler suggests a fix
(`#stacato` → `#staccato`), the editor offers it as a quick fix.

#strong[Completion.] What scores use most is offered first: `#part`, `#key` and
`#meter` before `#transpose`, `piano` and `violin` before `piccolo`. After `#`, the commands that fit where you are (top-level
commands at the top level, music commands in music), each as a snippet with
its required arguments and its brackets: `#tuplet` inserts
`#tuplet(ratio)[ … ]`. In a command's parentheses, its named arguments and
their values (`#mark(enclosure: ` offers `box`, `circle`, `none`), then the
#cross-link("/guide/adjusting.typ", reference: <common-options>)[options every object takes]; in
`#part(`, the instruments; in `#set beams(`, the group's style settings, with
their type and default; in `#set page(`, Typst's page arguments and the
`page` settings (`binding`, `first-side`, `gutter`, …), with every paper
and tablet size after `paper: `; after `#set` and `#show`, the elements; after
`#show names:`, `none` (for an element or part that can be hidden) and
`set text(…)`; after `@`,
the project's part labels; after a note's `-`, dynamics and hairpins; after
`#`, the variables of the file, before the commands. At the top level, typing `template` offers
whole #link(<templates>)[score templates], and `typst` a
#cross-link("/guide/typst-blocks.typ")[block of Typst]. Inside such a block, the server offers
nothing, as the code is Typst.

#strong[Hovers.] On a command, its signature, documentation, arguments and an
example; on a style setting, its type, default and meaning; on an element or
style group, what it styles; on the start of a block of Typst, what such blocks are for; on an instrument, its name, clefs and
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

#strong[Navigation.] The outline lists parts, staves, movements, variables and blocks of Typst;
brackets and blocks fold; #emph[go to definition] goes from `#motif` to its `#let` and from
`@oboe` to its `#part`, across the project's files; #emph[find references] lists
their uses; `#include "path"` is a link to the file.

#strong[The preview], below.

= The project
<the-main-file>
A file that another includes is checked as part of the whole project: the
main file named by `rastrum.toml`, or else a `.ras` file in the same folder
or up to two above that includes it. Its diagnostics, hints and hovers then
know the key, meter, variables and parts the main file sets.

Everything in `rastrum.toml` applies as on the command line, to the
diagnostics, the preview and the exports:

#table(
  columns: 2,
  table.header([Setting], [In the editor]),
  [`[project] main`],
  [the file that is compiled, whichever of the project's files you are in. The
    preview of an included file shows its movement, or its part of the movement],
  [`[project] output`],
  [where #emph[Export Full Score and Parts] (`rastrum.exportParts`) writes, as
    `rastrum build` does],
  [`[project] rastrum`],
  [the #cross-link("/guide/multi-file.typ", reference: <pinning-the-version>)[version] that serves its files, see below],
  [`[layouts.…]`],
  [the #cross-link("/layout/parts.typ", reference: <layouts>)[layouts] that the preview and the exports can show, and that
    #emph[Export Full Score and Parts] writes],
  [`[fonts]`],
  [the text and music fonts],
)

Two projects open in one editor each use their own. A change to `rastrum.toml`
applies when the file is saved, and so does a change made outside the editor to
a file the project includes, if the editor can watch files for the server
(otherwise at the next check). A mistake in `rastrum.toml`, such as an unknown
setting, a main file that does not exist or a layout with a part that no file has, is shown as an error in it. After
adding a font to a folder that is already in `[fonts] paths`, restart the server.

= Projects for another version
<projects-for-another-version>
A project that is #cross-link("/guide/multi-file.typ", reference: <pinning-the-version>)[pinned] to
another version of Rastrum is served by that version's own language server, which this one
fetches and runs. The editor still sees one server. Diagnostics, completion, hovers, hints, the
preview and the exports of the project's files are all the pinned version's, while files of other
projects get their own. The first time, a message says that the version is being fetched, and the
answers wait for it.

Changing the pin moves the open files to the other version once `rastrum.toml` is saved. If a version
cannot be fetched, this server goes on with its own and shows why as an error in `rastrum.toml`;
saving that file tries again. `--any-version` in the setting `compileArgs` has every project served by the
version that runs.

= When it updates
<when-it-updates>
The setting `updateOn` says when the diagnostics, the inlay hints and the preview
update:

- `type`, the default: at each pause in typing (`debounce`), from the unsaved
  text.
- `save`: only when you save. Saves the editor makes by itself, after a delay or
  when it loses the focus, do not count, in editors that say why they save (the
  reason in `textDocument/willSave`; VS Code does). In an editor that does not
  say, every save counts.

Between saves the hints and the preview show the score as it was last checked,
but still find their place in the text you have edited since: a click in the
preview selects the right note, and the preview follows the cursor. Opening a
file, and the preview and export commands, always use the text as it is.

= The preview
<the-preview>
The command `rastrum.preview` starts the #cross-link("/integration/live-preview.typ")[live preview]
inside the language server and returns its address; the editor shows it (VS
Code beside the editor, others in the browser). The preview compiles from the
editor's unsaved text, so it follows typing, not saving (unless
#link(<when-it-updates>)[`updateOn`] is `save`).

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
  "updateOn": "type",
  "debounce": 200
}
```

`preview.openBrowser` opens the preview in the browser when it starts, for
editors without a web view. `preview.port` fixes its port (0: any free one).
`compileArgs` are command-line options for every compilation. `updateOn` is
`type` or `save` (#link(<when-it-updates>)[When it updates]). `debounce` is
how long to wait after a keystroke before checking, in milliseconds.

= Commands
<commands>
Run with `workspace/executeCommand`. The first argument is the document's
URI.

#table(
  columns: 3,
  table.header([Command], [Arguments], [Result]),
  [`rastrum.preview`],
  [uri, layout (optional)],
  [`{ "url", "port" }`: starts the preview, or points it at this file's project, or at
    that layout of it],
  [`rastrum.stopPreview`],
  [],
  [],
  [`rastrum.reveal`],
  [uri, position],
  [`true` if the note there is drawn; highlights it in the preview],
  [`rastrum.export`],
  [uri, `"pdf"` | `"svg"` | `"png"` | `"musicxml"` | `"mxl"` | `"mid"`, layout (optional)],
  [`{ "path" }`, next to the main file. For MusicXML and MIDI also `"paths"`, a file for
    each movement],
  [`rastrum.import`],
  [uri of a #cross-link("/integration/musicxml.typ", reference: <musicxml-import>)[MusicXML] or
    #cross-link("/integration/midi.typ", reference: <midi-import>)[MIDI] file],
  [`{ "path", "notes" }`: the new score beside it, and what of the file it does not have],
  [`rastrum.layouts`],
  [uri],
  [the project's #cross-link("/layout/parts.typ", reference: <layouts>)[layouts]: `[{ "id", "name", "template", "parts" }]`, `parts` being
    `null` for every part. Those with a part score for each player are left out],
  [`rastrum.exportParts`],
  [uri],
  [`{ "path" }`, the folder of part scores: what `rastrum build` writes, by default the whole project's full score and
    every part score in `<score>.parts/`, in the project's `output` folder if it
    names one],
  [`rastrum.profile`],
  [uri],
  [`{ "markdown" }`: the #cross-link("/integration/cli.typ", reference: <rastrum-profile>)[profile] table],
  [`rastrum.templates`],
  [],
  [the score templates: `[{ "id", "title", "doc", "snippet" }]`],
  [`rastrum.ensemble`],
  [the players, in #cross-link("/guide/ensembles.typ")[shorthand]],
  [`{ "source", "notes" }`: a new score for them, and what of the shorthand was assumed],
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
  [`voice-piano`],
  [a voice with lyrics, over a piano],
  [`rock-band`],
  [vocals with lyrics and chord symbols, guitar, bass and drums],
  [`jazz-combo`],
  [trumpet and saxophone over piano, bass and drums, with chord symbols],
  [`concert-band`],
  [woodwinds, saxophones, brass and percussion],
  [`orchestra`],
  [woodwinds, brass, timpani and strings],
)

= Protocol notes
<protocol-notes>
Positions are UTF-16, the protocol's default. Documents are synchronized
whole on every change. The server registers for changes to `**/rastrum.toml` and
`**/*.ras` (`workspace/didChangeWatchedFiles`) with clients that allow it. Diagnostics are published for every file of a
project, with the document's version.
