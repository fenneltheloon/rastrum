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
```

## Engraved examples

Every ```` ```rastrum ```` code block is shown as source, with the engraved
music below it as inline SVG. Options follow the language name, separated by commas:

| Option | Effect |
|---|---|
| `hide-source` | show only the music |
| `no-render` | show only the source |
| `width=120mm` | maximum line width (default 150mm; systems are as wide as their content) |
| `fail` | the example must produce errors; they are shown instead of music |
| `file=path` | the block defines a file that later blocks on the page can `#include`. It is shown, not engraved |

An example that fails unexpectedly, or a `fail` example that succeeds, stops
the build with a message naming the chapter. Broken examples can't be published.

## Generated references

| Placeholder | Expands to |
|---|---|
| `\{{#rastrum style-reference}}` | every style setting, grouped |
| `\{{#rastrum style-reference beams}}` | one group |
| `\{{#rastrum commands}}` | every command |
| `\{{#rastrum commands Dynamics}}` | one category |
| `\{{#rastrum instruments}}` | every instrument |
| `\{{#rastrum instruments brass}}` | one family |
| `\{{#rastrum papers}}` | paper sizes |
| `\{{#rastrum tunings}}` | tuning presets of fretted instruments |
| `\{{#rastrum cli-help}}` | the CLI's help text |
| `\{{#rastrum version}}` | the version |

These tables come from the same source as the engraver. When a setting,
command or instrument is added, it appears in the book at the next build.
