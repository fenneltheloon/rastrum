#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/diagram.typ": diagram

#show: book-page.with(title: "Architecture")

Rastrum is one engraving engine, `rastrum-core`, reached two ways. The `rastrum`
command calls it natively; Typst documents call the same code compiled to
WebAssembly. Both hand the engraving to the same Typst package, which sets the
text and places the music on pages.

#diagram(
  alt: "The rastrum command, for editors and .ras files, and the WebAssembly plugin, for Typst documents, both call rastrum-core. It parses, evaluates and lays out a score. The Typst package measures the texts of the evaluated score and sends their sizes back for the layout. The engraving goes to the package, and the Typst compiler writes the pages.",
  width: 540,
  height: 796,
  groups: (
    (0, 240, 540, 210, "rastrum-core: the engine"),
    (0, 600, 540, 90, "Syntax highlighting"),
    (0, 706, 540, 90, "Building and shipping"),
  ),
  boxes: (
    (12, 0, 116, 62, "plain", [*Editors*], [VS Code, Neovim, Zed, Helix, Emacs, JetBrains]),
    (146, 0, 116, 62, "plain", [*Score*], [`.ras` files, joined with `#include`]),
    (408, 0, 120, 62, "plain", [*Typst documents*], [yours, and this book]),
    (12, 112, 250, 78, "plain", [*`rastrum-cli`*], [the `rastrum` command, and the library in the desktop editor: compile, live preview, language server. Typst and the text fonts are built in]),
    (298, 112, 88, 78, "plain", [*`rastrum-ide`*], [completion, hovers, hints, outline]),
    (408, 112, 120, 78, "plain", [*`rastrum-plugin`*], [the engine as `rastrum.wasm`]),
    (12, 264, 128, 50, "plain", [*Shared tables*], [commands, style, instruments]),
    (206, 264, 128, 50, "note", [*Cached phases*], [an edit redoes only the work it affects]),
    (400, 264, 128, 50, "plain", [*Glyph outlines*], [Bravura, or another SMuFL font]),
    (12, 346, 128, 92, "engine", [*Parse*], [hand-written parser #linebreak() `parser.rs`]),
    (206, 346, 128, 92, "engine", [*Evaluate*], [pitches, bars, cues, divisi, ossias, accidentals, doublings, condensing #linebreak() `model.rs`]),
    (400, 346, 128, 92, "engine", [*Layout*], [spacing, system breaks, drawing #linebreak() `layout.rs`]),
    (400, 502, 128, 74, "plain", [*Engraving*], [one SVG per system, and positioned text]),
    (206, 502, 128, 74, "typst", [*Typst package*], [`lib.typ` measures and sets text, places systems]),
    (12, 502, 128, 74, "typst", [*Typst compiler*], [lays out pages, writes PDF, SVG or PNG]),
    (12, 624, 128, 54, "plain", [*Tree-sitter grammar*], [Neovim, Zed, Helix, Emacs]),
    (206, 624, 128, 54, "plain", [*TextMate grammar*], [VS Code, JetBrains]),
    (400, 624, 128, 54, "plain", [*Sublime syntax*], [code in Typst and this book]),
    (12, 730, 250, 54, "plain", [*`rastrum-install`*], [installs the command, the Typst package and editors]),
    (278, 730, 250, 54, "plain", [*GitHub Actions*], [checks pull requests one at a time; a tag ships the binaries, package and crates]),
  ),
  arrows: (
    ((70, 62), (70, 112), "LSP"),
    ((204, 62), (204, 112), "reads"),
    ((468, 62), (468, 112), "via the package"),
    ((262, 151), (298, 151), "uses"),
    ((137, 190), (137, 240), "calls natively"),
    ((342, 190), (342, 240), "reads tables"),
    ((468, 190), (468, 240), "wraps"),
    ((76, 314), (76, 346), none),
    ((464, 314), (464, 346), none),
    ((140, 392), (206, 392), "syntax tree"),
    ((334, 392), (400, 392), "score"),
    ((464, 438), (464, 502), none),
    ((270, 502), (270, 450), "measured text sizes"),
    ((400, 539), (334, 539), "as JSON"),
    ((206, 539), (140, 539), "content"),
    ((334, 651), (400, 651), "generates"),
  ),
)

= The engine
<the-engine>
`rastrum-core` compiles a score in phases:

+ #strong[Parse] (`parser.rs`): the main file and what it `#include`s become a
  syntax tree (`ast.rs`).
+ #strong[Evaluate] (`model.rs`): the tree, the options and the style become a
  score of parts, staves, voices and events. Pitches, bars and ties are
  resolved here, and doublings (`doubling.rs`), clefs and octave lines (`clefs.rs`),
  cues, divisi, ossias, accidentals and condensing applied.
+ #strong[Layout] (`layout.rs`): the score is spaced, broken into systems and
  drawn.

The result is one SVG per system, holding only the music, and a list of
positioned texts, which Typst sets in the document's fonts. The host then puts
the systems on pages: the package decides which systems go on each and how far
apart they are (`_page-plan` in `lib.typ`), from their heights and the white
inside their edges (`air`), which the engine measures.

A page is only filled once the systems on it are known, after they are drawn. So
the engine draws a system with several staves again with the staves farther
apart, and once more to see how they close up, and records which numbers of the SVG differ and how fast they grow
(`Spread` in `render.rs`). The package can then draw the system at any height
without engraving it again, and the preview's map from the page to the source
follows.

The engine has no text fonts, so it estimates how large each text is. Where the
estimate may be wrong (markup, another font, a show rule), Typst measures the
text between the second phase and the third. The engine lists the texts of the
evaluated score (`layout/texts.rs`), the Typst package measures them
(`measure-texts`), and the score is then laid out with those widths and heights.
Each phase runs once (`draft.rs`). A text whose size the layout uses has to be in
that list: debug builds, and so the tests, stop at one that is not. See
#cross-link("/layout/text.typ", reference: <how-text-is-set>)[How text is set].

#cross-link("/guide/typst-blocks.typ")[Blocks of Typst] in a score pass through the engine as code (`embed.rs`). It
reads their syntax with Typst's own parser to tell what each defines, whether
it shows anything and whether it breaks pages, and gives it a place among the
movements. The package evaluates them, in `measure-texts` for the names that
markup uses and in `render-systems` for the blocks themselves, which take part
in the page plan like systems. Typst finds the files that evaluated code names from the
file that calls `eval`, so the command line writes a small file into each folder
that has a block (`evaluators` in `rastrum-cli`), and a document passes `evaluate:`.

The #cross-link("/integration/musicxml.typ")[MusicXML export] (`musicxml.rs`) starts from
the evaluated score instead. It asks the layout for stems, beams, noteheads and
the rests it leaves out, so the file says what the page shows.
Import (`musicxml/import.rs`) reads a file's parts bar by bar (`import/read.rs`), finds their
instruments, voices and marks, and hands them to the source writer that importers share
(`write.rs`). It then exports what it wrote and compares that with the file (`import/compare.rs`):
accidentals, beams, clefs and octave lines that differ are written in a second pass.

The #cross-link("/integration/midi.typ")[MIDI export] (`midi.rs`) starts there too. It puts the
measures in the order they are played (`midi/order.rs`), works out how the notes
sound (`midi/performance.rs`), and writes that as a file (`midi/file.rs`). Import
(`midi/import.rs`) divides the notes into parts, voices, rhythms and spellings, and hands
them to the source writer that importers share (`write.rs`).

Each phase is cached (`incremental.rs`), so an edit redoes only the work it
affects. In a work with several movements, changing one lays out only that one,
and within it only the systems whose music or spacing changed are drawn again
(`layout/slice.rs`).

Evaluation is cached part by part (`model/build.rs`). Each part goes through
three steps, and what all parts share is settled between them:

+ #strong[Read]: the part's music becomes voices of events.
+ #strong[Settle]: once every part is read, the end of the music is known, and
  the part gets its bars, instruments and staves.
+ #strong[Finish]: once the score's measures are known, the part gets its clefs,
  cues, written pitches, divisi, ossias and accidentals.

The score model records where everything is written, for error messages and
click-to-source. So that an edit in one part leaves the cached model of the
others valid, positions are not plain offsets into the project: `source.rs`
divides each file into segments, one per part, movement or command at the
margin, and numbers the positions in each from a base with room to spare. Only
`Sources` turns a position back into a file, line and column.

The parser, the editors and this book's reference pages all read the same
tables of commands, style settings and instruments, so they agree on what
exists.

= The two routes
<the-two-routes>
- #strong[`rastrum score.ras`]: the command engraves natively, then has Typst
  typeset a small document that passes the engraving to the package. The Typst
  compiler, the package and the text fonts are built into the binary; a build
  without the `embed-typst` feature runs the installed `typst` instead. See
  #cross-link("/integration/cli.typ")[Command line].
- #strong[A Typst document]: importing the package loads `rastrum.wasm`, which
  engraves while Typst compiles. See
  #cross-link("/integration/typst.typ")[Typst package].

The #cross-link("/integration/playground.typ")[web playground] takes the first route in the browser: engine, Typst compiler,
package and fonts are one WebAssembly file.

= Where things live
<where-things-live>
#table(
  columns: 2,
  table.header([Folder], [What it holds]),
  [`crates/rastrum-core`], [The engine. Its build script extracts Bravura's glyph outlines from `assets/bravura`.],
  [`crates/rastrum-cli`], [The `rastrum` command: compiling, watching, the live preview and the language server. For a project pinned to another version, `versions.rs` fetches that release and runs it in the place of this one, `lsp_versions.rs` passes it the editor's messages, and `engine.rs` has it work for the desktop editor (as `rastrum session`). `migrate.rs` moves a project to this version.],
  [`crates/rastrum-ide`], [Completion, hovers, hints and navigation, independent of any editor.],
  [`crates/rastrum-plugin`], [The WebAssembly plugin. It also checks a score's Typst code with Typst's own parser, since a package cannot catch the errors of `eval`. `scripts/build-plugin.sh` builds it into the package.],
  [`crates/rastrum-editor`], [The desktop editor, built with #link("https://iced.rs")[iced]. It uses `rastrum-cli` as a library (its `session` module) to compile and to draw the pages (from their SVG, as PNG files are), and `rastrum-ide` for completion and the rest, in the same process. It keeps its own panics (`report.rs`) for the bug reports it helps to write; `.github/ISSUE_TEMPLATE/bug_report.md` labels them.],
  [`crates/rastrum-web`], [The engine of the #cross-link("/integration/playground.typ")[web playground]: the same libraries as the desktop editor's, as WebAssembly for the browser. `scripts/build-sketch.sh` builds it with the page.],
  [`website/sketch`], [The page of the web playground.],
  [`crates/rastrum-install`], [The installer: downloads or builds the command and the desktop editor, downloads fonts, and sets up the Typst package and editors. What it takes from a release is in `release.rs`. Its font catalogue is `fonts.rs`.],
  [`typst/rastrum`], [The Typst package: `lib.typ`, `rastrum.wasm` and the syntax for highlighting.],
  [`services/bug-reports`], [#cross-link("/design/bug-reports.typ")[The service] that files the desktop editor's bug reports on GitHub.],
  [`editors`], [Editor extensions, the tree-sitter grammar and the TextMate grammar. The package's Sublime syntax is generated from the TextMate one.],
  [`docs`], [This book.],
  [`website`], [#cross-link("/design/website.typ")[The website]: the main page, the playground, and the web server's configuration.],
  [`assets/logo`], [#cross-link("/design/logo.typ")[The logo], as SVG.],
)

#cross-link("/design/editor-toolkit.typ")[The editor toolkit] describes the
language server and the live preview in more detail.
