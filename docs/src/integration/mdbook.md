# Documentation preprocessor

This book is built with [mdbook](https://rust-lang.github.io/mdBook/) and
`rastrum mdbook`, a preprocessor you can use for your own books: course
material, theory texts, project documentation.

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

Copy `theme/rastrum.css` and `theme/rastrum.js` from this book's `docs/theme/`.

## Engraved examples

Every ```` ```rastrum ```` code block is shown as source, with the engraved
music below it as inline SVG. The music goes through the same Typst
typesetting as `rastrum compile`, so what you see is the real output: the
score's fonts (drawn as outlines, so the reader needs none of them installed),
its title block, and its page layout.

An example is shown in one of two ways:

- **As a snippet**: the music on a page fitted around it, exactly as
  `rastrum compile --paper auto` writes it. Most examples are shown this way.
- **On its pages**: whole sheets of the score's paper (A4 unless the example
  says otherwise), as plain `rastrum compile` writes them, with margins,
  footer and page breaks, and a caption naming the paper. An example that sets
  `page.size`, `page.orientation`, `page.width`, `page.height`, a margin,
  `page.page-numbers` or a `copyright` line is shown this way automatically.

Options follow the language name, separated by commas:

| Option | Effect |
|---|---|
| `hide-source` | show only the music |
| `no-render` | show only the source |
| `page` | show the example on its pages |
| `snippet` | show the example as a snippet, even if it sets the paper |
| `width=120mm` | a snippet's maximum line width (default 150mm; systems are as wide as their content) |
| `part=horn` | engrave the part score of the part labelled `horn`, with its cues |
| `template=parts` | engrave with this [template](../layout/templates.md) (`score`, `parts`, `lead-sheet` or `blank`), over the example's own `#set layout(template: …)` |
| `fail` | the example must produce errors; they are shown instead of music, drawn as the command line draws them |
| `file=path` | the block defines a file that later blocks on the page can `#include`. It is shown, not engraved |

An example that fails unexpectedly, or a `fail` example that succeeds, stops
the build with a message naming the chapter. Broken examples can't be published.

## Generated references

| Placeholder | Expands to |
|---|---|
| `\{{#rastrum style-reference}}` | every style setting, by kind and group |
| `\{{#rastrum style-reference engraving}}` | the settings of one kind: `layout`, `notation` or `engraving` |
| `\{{#rastrum style-reference beams}}` | one group |
| `\{{#rastrum commands}}` | every command |
| `\{{#rastrum commands Dynamics}}` | one category |
| `\{{#rastrum instruments}}` | every instrument |
| `\{{#rastrum instruments brass}}` | one family |
| `\{{#rastrum papers}}` | paper sizes |
| `\{{#rastrum tunings}}` | tuning presets of fretted instruments |
| `\{{#rastrum cli-help}}` | the CLI's help text; `\{{#rastrum cli-help compile}}` the help of one command |
| `\{{#rastrum error-codes}}` | every diagnostic code with its explanation and examples |
| `\{{#rastrum version}}` | the version |

These tables come from the same source as the engraver. When a setting,
command or instrument is added, it appears in the book at the next build.
