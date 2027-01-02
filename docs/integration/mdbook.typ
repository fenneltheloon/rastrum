#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Documentation preprocessor")

`rastrum mdbook` is a preprocessor for books written with
#link("https://rust-lang.github.io/mdBook/")[mdbook]: course material, theory
texts, project documentation. It engraves the book's examples and fills in
reference tables from the engraver. This book does the same its own way (see
#cross-link("/integration/mdbook.typ", reference: <this-book>)[This book] below).

```toml
# book.toml
[preprocessor.rastrum]
command = "rastrum mdbook"
renderers = ["html"]
before = ["links"]   # run before mdbook's own {{#include}} handling

[output.html]
additional-css = ["theme/rastrum.css"]
additional-js = ["theme/rastrum.js"]   # optional: click a page to enlarge it
```

Copy `theme/rastrum.css` and `theme/rastrum.js` from `assets/mdbook/` in the
repository.

= Engraved examples
<engraved-examples>
Every #raw("```rastrum") code block is shown as source, with the engraved
music below it as inline SVG. The music goes through the same Typst
typesetting as `rastrum compile`, so what you see is the real output: the
score's fonts (drawn as outlines, so the reader needs none of them installed),
its title block, and its page layout.

An example is shown in one of two ways:

- #strong[As a snippet]: the music on a page fitted around it, exactly as
  `rastrum compile --paper auto` writes it. Most examples are shown this way.
- #strong[On its pages]: whole sheets of the paper the example sets, as plain
  `rastrum compile` writes them, with margins, footer and page breaks, and a
  caption naming the paper. An example with a `#set page(…)` rule is shown this
  way automatically. If it names no paper size, its page is fitted to the music.

Options follow the language name, separated by commas:

#table(
  columns: 2,
  table.header([Option], [Effect]),
  [`hide-source`],
  [show only the music],
  [`no-render`],
  [show only the source],
  [`page`],
  [show the example on its pages],
  [`snippet`],
  [show the example as a snippet, even if it sets the paper],
  [`width=120mm`],
  [a snippet's maximum line width (default 150mm; systems are as wide as their content)],
  [`part=horn`],
  [engrave the part score of the part labelled `horn`, with its cues],
  [`template=parts`],
  [engrave with this #cross-link("/layout/templates.typ")[template] (`score`, `parts`, `lead-sheet` or `blank`), over the example's own `#set layout(template: …)`],
  [`layout={parts = ["flute1"; "flute2"]}`],
  [engrave a #cross-link("/layout/parts.typ", reference: <layouts>)[layout], written as in `rastrum.toml` but as an inline table with `;` in place of its commas],
  [`fail`],
  [the example must produce errors; they are shown instead of music, drawn as the command line draws them],
  [`file=path`],
  [the block defines a file that later blocks on the page can `#include`. It is shown, not engraved],
)

An example that fails unexpectedly, or a `fail` example that succeeds, stops
the build with a message naming the chapter. Broken examples can't be published.

= Generated references
<generated-references>
#table(
  columns: 2,
  table.header([Placeholder], [Expands to]),
  [`{{#rastrum style-reference}}`],
  [every style setting, by kind and group],
  [`{{#rastrum style-reference engraving}}`],
  [the settings of one kind: `layout`, `notation` or `engraving`],
  [`{{#rastrum style-reference beams}}`],
  [one group],
  [`{{#rastrum commands}}`],
  [every command],
  [`{{#rastrum commands Dynamics}}`],
  [one category],
  [`{{#rastrum instruments}}`],
  [every instrument],
  [`{{#rastrum instruments brass}}`],
  [one family],
  [`{{#rastrum papers}}`],
  [paper sizes],
  [`{{#rastrum tunings}}`],
  [tuning presets of fretted and bowed instruments],
  [`{{#rastrum cli-help}}`],
  [the CLI's help text; `{{#rastrum cli-help compile}}` the help of one command],
  [`{{#rastrum error-codes}}`],
  [every diagnostic code with its explanation and examples],
  [`{{#rastrum version}}`],
  [the version],
)

These tables come from the same source as the engraver. When a setting,
command or instrument is added, it appears in the book at the next build.

= This book
<this-book>
This book is written in Typst and built with
#link("https://github.com/Myriad-Dreamin/shiroa")[shiroa], which turns a book
of Typst pages into a website. Its examples are engraved by the
#cross-link("/integration/typst.typ")[Typst package] in the repository, the same
package `rastrum compile` typesets with, so they work as the preprocessor's do:

- A #raw("```rastrum") block on a page is shown with the music engraved under it.
- `#example(…)` takes the options above as arguments: `#example(fail: true, page: true, part: "horn", width: 120mm, file: "parts/horn.ras", ...)`, then the #raw("```rastrum") block.
- The #cross-link("/reference/overview.typ")[reference] has a page for each topic, and each command, setting and element an entry on it. `#topic-reference("notes/beams")` writes a page, from the engraver's registries, which it reads from the Typst plugin (`commands()`, `style-docs()`, `elements()`, …), so the entries match the code. Its `samples:` are examples of the settings, by group.
- `docs/reference/topics.toml` says which page each command, style group and element is on, and which instrument the example of a command needs. A new one has to be put there: the build of the book and `cargo test -p rastrum-cli` say which is missing.
- `#settings-links("beams")` names the settings of a group in the guide and links each to its entry. `#tunings-reference()`, `#cli-help(command: "compile")` and `#version()` are written out where they are called.
- The search box looks through the lists of all commands, settings, elements, instruments and diagnostics first, then through the pages. It reads the lines of these lists that are marked `data-ref`.

Example sources are highlighted with the package's grammar
(`typst/rastrum/rastrum.sublime-syntax`), which the tests generate from the
editors' TextMate grammar so the book and the editors color code alike.

The helpers are in `docs/templates/rastrum.typ`, those of the reference in
`docs/templates/reference.typ`. See
#cross-link("/getting-started/installation.typ", reference: <building-this-documentation>)[Building this documentation]
to build the book.
