#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/diagram.typ": diagram

#show: book-page.with(title: "Architecture")

Rastrum is one engraving engine, `rastrum-core`, reached two ways. The `rastrum`
command calls it natively; Typst documents call the same code compiled to
WebAssembly. Both hand the engraving to the same Typst package, which sets the
text and places the music on pages.

#diagram(
  alt: "The rastrum command, for editors and .ras files, and the WebAssembly plugin, for Typst documents, both call rastrum-core. It parses, evaluates and lays out a score. The engraving goes to the Typst package, which can send measured text widths back for a second layout, and the Typst compiler writes the pages.",
  width: 540,
  height: 484,
  groups: ((0, 212, 540, 158, "rastrum-core: the engine"),),
  boxes: (
    (12, 0, 116, 48, "plain", [*Editors*], [VS Code, Neovim, …]),
    (146, 0, 116, 48, "plain", [*Score*], [`.ras` files]),
    (408, 0, 120, 48, "plain", [*Typst documents*], [yours, and this book]),
    (12, 100, 250, 60, "plain", [*`rastrum-cli`*], [compile, watch, preview, language server]),
    (298, 100, 88, 60, "plain", [*`rastrum-ide`*], [completion, hovers]),
    (408, 100, 120, 60, "plain", [*`rastrum-plugin`*], [built as `rastrum.wasm`]),
    (12, 236, 144, 42, "plain", [*Shared tables*], [commands, style, instruments]),
    (384, 236, 144, 42, "plain", [*Glyph outlines*], [Bravura or a SMuFL font]),
    (12, 308, 144, 50, "engine", [*Parse*], [files to a syntax tree]),
    (198, 308, 144, 50, "engine", [*Evaluate*], [syntax tree to a score]),
    (384, 308, 144, 50, "engine", [*Layout*], [spacing, systems, drawing]),
    (384, 422, 144, 60, "plain", [*Engraving*], [SVG systems, text items]),
    (198, 422, 144, 60, "typst", [*Typst package*], [`lib.typ` sets the text]),
    (12, 422, 144, 60, "typst", [*Typst compiler*], [pages, as PDF, SVG or PNG]),
  ),
  arrows: (
    ((70, 48), (70, 100), "LSP"),
    ((204, 48), (204, 100), none),
    ((468, 48), (468, 100), "via the package"),
    ((262, 130), (298, 130), none),
    ((137, 160), (137, 212), "calls natively"),
    ((342, 160), (342, 212), "reads tables"),
    ((468, 160), (468, 212), "wraps"),
    ((84, 278), (84, 308), none),
    ((456, 278), (456, 308), none),
    ((156, 333), (198, 333), none),
    ((342, 333), (384, 333), none),
    ((456, 358), (456, 422), none),
    ((270, 422), (270, 370), "text widths"),
    ((384, 452), (342, 452), none),
    ((198, 452), (156, 452), none),
  ),
)

= The engine
<the-engine>
`rastrum-core` compiles a score in phases:

+ #strong[Parse] (`parser.rs`): the main file and what it `#include`s become a
  syntax tree (`ast.rs`).
+ #strong[Evaluate] (`model.rs`): the tree, the options and the style become a
  score of parts, staves, voices and events. Pitches, bars and ties are
  resolved here, and cues, divisi, ossias, accidentals and condensing applied.
+ #strong[Layout] (`layout.rs`): the score is spaced, broken into systems and
  drawn.

The result is one SVG per system, holding only the music, and a list of
positioned texts, which Typst sets in the document's fonts. The host then puts
the systems on pages.

The engine has no text fonts, so it estimates how wide each text is. Where the
estimate may be wrong (markup, another font, a show rule), the Typst package
measures the text (`measure-texts`), and the engine lays the score out again
with those widths. See
#cross-link("/layout/text.typ", reference: <how-text-is-set>)[How text is set].

Each phase is cached (`incremental.rs`), so an edit redoes only the work it
affects. In a work with several movements, changing one lays out only that one.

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

= Where things live
<where-things-live>
#table(
  columns: 2,
  table.header([Folder], [What it holds]),
  [`crates/rastrum-core`], [The engine. Its build script extracts Bravura's glyph outlines from `assets/bravura`.],
  [`crates/rastrum-cli`], [The `rastrum` command: compiling, watching, the live preview and the language server.],
  [`crates/rastrum-ide`], [Completion, hovers, hints and navigation, independent of any editor.],
  [`crates/rastrum-plugin`], [The WebAssembly plugin. `scripts/build-plugin.sh` builds it into the package.],
  [`crates/rastrum-install`], [The installer: builds the command, and sets up the Typst package and editors.],
  [`typst/rastrum`], [The Typst package: `lib.typ`, `rastrum.wasm` and the syntax for highlighting.],
  [`editors`], [Editor extensions, the tree-sitter grammar and the TextMate grammar. The package's Sublime syntax is generated from the TextMate one.],
  [`docs`], [This book.],
)

#cross-link("/design/editor-toolkit.typ")[The editor toolkit] describes the
language server and the live preview in more detail.
