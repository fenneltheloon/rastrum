#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Rust library")

The #link("https://crates.io/crates/rastrum-core")[`rastrum-core`] crate contains
the whole engraver, and #link("https://crates.io/crates/rastrum-ide")[`rastrum-ide`]
the editor intelligence (completion, hover, outline) the language server is
built on. Both are on crates.io, and docs.rs has the documentation of their
published versions, generated from the comments in the source:
#link("https://docs.rs/rastrum-core")[docs.rs/rastrum-core] and
#link("https://docs.rs/rastrum-ide")[docs.rs/rastrum-ide]. This page is an
overview; every module, type and function is listed there. For the code in a
checkout, see
#cross-link("/integration/rust.typ", reference: <source-documentation>)[Documentation from the source].
To use the engraver:

```toml
[dependencies]
rastrum-core = "0.1"
```

```rust
use rastrum_core::{engrave, Options};

let src = r#"#key(g, major)
#part(violin)[ g4 a b c | d1 ]"#;
let out = engrave(src, &Options::default()).expect("no errors");
for sys in &out.systems {
    println!("system {}×{} staff spaces", sys.width, sys.height);
}
let svg = out.to_combined_svg(4.0, 8.0); // standalone SVG of all systems
```

= Functions
<functions>
#table(
  columns: 2,
  table.header([Function], [Purpose]),
  [`engrave(src, &Options) -> Result<Output, Vec<Diagnostic>>`],
  [engrave a self-contained source],
  [`engrave_project(src, loader, &Options)`],
  [the same, resolving `#include`s through `loader`],
  [`check(src)`, `check_project(src, loader)`],
  [diagnostics without engraving],
  [`Diagnostic::render(&files, color)`, `diagnostic::render_all(…)`],
  [draw diagnostics as rustc does; `files` is a `diagnostic::Files` (`SourceFiles`, `MapFiles`, or your own)],
  [`codes::explain(code)`, `codes::CODES`],
  [the explanation of each diagnostic code],
  [`musicxml::export(src, loader, &Options) -> Result<MusicXml, …>`],
  [the score as #cross-link("/integration/musicxml.typ")[MusicXML]: a file for each movement (`files[].xml`)],
  [`musicxml::import(&[u8]) -> Result<Imported, String>`],
  [a MusicXML file, plain or compressed, as Rastrum `source`, with `notes` on what was left out],
  [`write::source(&Piece) -> String`],
  [music as Rastrum source, for importers of your own],
  [`midi::export(src, loader, &Options) -> Result<Midi, …>`],
  [the score as #cross-link("/integration/midi.typ")[MIDI]: a file for each movement (`files[].bytes`)],
  [`midi::import(&[u8]) -> Result<Imported, String>`],
  [a MIDI file as Rastrum `source`, with `notes` on what was guessed or left out],
  [`missing_includes(src, &files)`],
  [included paths not yet in `files` (for hosts without file access)],
  [`resolve_style(&doc, &sources, &opts, &mut diags) -> Style`],
  [the effective style for a parsed document],
  [`page_for(&style, &opts, staves) -> PageOut`],
  [page geometry and line width],
  [`parser::parse(src)`, `parser::parse_project(src, loader)`],
  [the syntax tree],
  [`model::build(...)`],
  [the semantic score (pitches, bars, voices, spans)],
  [`layout::engrave(...)`],
  [spacing, line breaking and drawing, as a `Laid` whose `out` is the engraving],
  [`Style::docs()`, `Style::keys()`, `Style::resolve(layers)`],
  [the style system],
  [`commands::COMMANDS`, `instruments::INSTRUMENTS`],
  [the command and instrument tables],
)

A loader is any `&dyn Fn(&str) -> Result<String, String>`. It receives paths
relative to the main file's folder, already normalised (`parts/../x.ras` →
`x.ras`).

= Incremental compilation
<incremental-compilation>
`engrave`, `engrave_project` and the functions that parse a project are
memoized with #link("https://github.com/typst/comemo")[comemo] (the same caches as
Typst's own, when both are in one program). Calling them again with the same
sources and options returns the earlier result; after an edit, only the
movements whose music changed are laid out again, and in them only the systems
that changed are drawn. See
#cross-link("/integration/live-preview.typ", reference: <how-it-is-incremental>)[Live preview].

#table(
  columns: 2,
  table.header([Item], [Purpose]),
  [`incremental::World`],
  [a trait for the project's files: `main()` and `load(path)`; every read is tracked],
  [`incremental::engrave(&world, &Options)`],
  [engrave from a `World` instead of a loader],
  [`incremental::parse(&world)`],
  [the memoized parse: syntax tree, diagnostics and sources],
  [`incremental::evict(max_age)`],
  [drop results unused for `max_age` compilations; call it after each compilation in a long-running program],
  [`incremental::hash128(&value)`],
  [the content hash used as the layout key (source spans hash as nothing)],
)

A program that compiles over and over (an editor, a preview server) calls
`incremental::evict(10)` after each compilation, as Typst's CLI does.

= `Options`
<options>
#table(
  columns: 2,
  table.header([Field], [Meaning]),
  [`width: Option<f64>`],
  [system width in staff spaces; overrides the page],
  [`line_width_mm: Option<f64>`],
  [system width in millimetres; the staff size comes from the style],
  [`transpose: Option<String>`],
  [`"written"` or `"concert"`],
  [`parts: Option<Vec<String>>`],
  [a smaller full score of these parts (label, index, instrument id or name)],
  [`part: Option<String>`],
  [the part score of the part with this label: `#set part(…)` settings and cues apply],
  [`embed_text: bool`],
  [also write `<text>` elements into each system's SVG],
  [`style: serde_json::Value`],
  [style overrides (dotted or nested)],
  [`text_extents: BTreeMap<String, Extent>`],
  [the widths and heights of texts as your program typesets them, in staff spaces (see #cross-link("/integration/rust.typ", reference: <measured-text>)[Measured text])],
)

`rastrum_core::part_score_labels(src, loader)` lists the labels of the parts
that get a part score without engraving anything.

`Options` deserialises from JSON with kebab-case keys, which is how the Typst
plugin receives it.

= Measured text
<measured-text>
The engraver has no text fonts, so it estimates the width of a text from the
advance widths of Noto Serif, and its height from its size. To give it the real
sizes, measure the texts before you engrave. `outline_project` evaluates a
project without laying it out, and `measure::text_requests(&outline, all)` lists
the texts whose estimate may be wrong: those with markup, in another font or
italics, or under a show rule. With `all`, it lists every text whose measured
size the layout uses. Measure them as you will typeset them, then engrave:

```rust
use rastrum_core::{engrave_project, outline_project, measure::{self, Extent}, Options};

let outline = outline_project(src, loader, &Options::default())?;
let ask = measure::text_requests(&outline, false);
// Plain text; give `above` and `below` yourself for frames and several lines.
let text_extents = ask.texts.iter().map(|t| (t.key.clone(), Extent::line(my_width(t), t.size))).collect();
let out = engrave_project(src, loader, &Options { text_extents, ..Default::default() })?;
```

An `Extent` is a text's `width` and its reach `above` and `below` its first
baseline, in staff spaces (in JSON, `[width, above, below]`).
`Extent::line(width, size)` is that of a line of plain text: 0.75 em above and
0.25 em below, whether or not the text has ascenders and descenders, so that
texts line up. For a text whose request has `framed: true`, which goes in an
enclosure, `below` is 0.25 em plus only what a show rule adds.

Chord symbols and Roman numerals are markup that calls the Typst package's own functions
(`#cs-glyph("…")`); the music font's glyphs in them are in `glyphs`. If you cannot typeset those, leave
them out.

The outline is an `Output` whose systems hold only texts, one system for each
movement with music. Nothing is spaced or drawn for it, and engraving next with
the same sources evaluates nothing again. A text that depends on the system
breaks, such as `(cresc.)` after one, is listed even if it is not drawn in the
end. Texts without an extent keep their estimate.

= The output
<the-output>
```text
Output
├── width                 line width used, in staff spaces
├── systems[]
│   ├── width, height     in staff spaces
│   ├── svg               the music (paths only; glyphs as <defs>)
│   ├── texts[]           { x, y (baseline), text, size, anchor, style, role,
│   │                       markup, args, scope (index into scopes),
│   │                       enclosure { shape, stroke, pad, rx, ry, cy, rect },
│   │                       transform [a, b, c, d] (as in SVG, about x, y),
│   │                       color, opacity (when it is adjusted) }
│   ├── staves[]          y of each staff's middle line (NaN when hidden)
│   └── measures          first and last bar number
├── typst[]               the score's blocks of Typst, in the order to evaluate them:
│                           { code (markup), dir (what its paths are relative
│                             to), defs (code that returns a dictionary of
│                             what it defines for the rest), place (before,
│                             start, end; none: nothing to show), movement
│                             (number, or none), pages (breaks pages), flow
│                             (the code without page setup), dynamics }
├── header                title, composer, … (Typst markup)
├── parts[]               names of the engraved parts
├── labels[]              labels of every part in the project
├── part_scores[]         labels of the parts that get a part score
├── page                  { width_mm, height_mm (null = auto), margin_*_mm,
│                           staff_space_mm, line_width, fit_width }
├── style                 the effective style (all groups)
├── scopes[]              set and show rules: for each scope, its rules
│                           { kind (set, show), element, roles[], selector,
│                             body } (Typst source), outermost first
├── movements[]           in a work with movements, one per engraved movement:
│                           { number, handle, title, heading ("II. Adagio"),
│                             header, first_system, systems, start (none,
│                             system, page, odd-page), tacet, tacet_text,
│                             tacet_list, attacca, attacca_fx { dx, dy,
│                             transform, color, opacity }, heading_size,
│                             heading_align, gap, scope }
└── diagnostics[]         { severity, code, message, file, start, end, line,
                            column, label, labels[], notes[], help[],
                            suggestions[] } (see Diagnostics)
```

All coordinates are in staff spaces, with the origin at the top-left of the
system. Multiply by the staff space (`page.staff_space_mm`) for physical sizes.

= Documentation from the source
<source-documentation>
docs.rs documents the published versions. For the code in a checkout, build the
same pages with rustdoc:

```sh
cargo doc --workspace --no-deps --open
```

This also documents `rastrum-cli`. Its library is what the `rastrum` command
and the #cross-link("/integration/desktop-editor.typ")[desktop editor] share: the
`session` module checks a project, compiles its views and exports them from
texts that need not be saved. It is made for those two and changes with them;
to use the command, see #cross-link("/integration/cli.typ")[Command line].

The #emph[Docs] workflow (`.github/workflows/docs.yml`) builds them on every pull
request, #cross-link("/design/checks.typ")[when it is its turn], and fails on a rustdoc warning, such as a link to an item that does not
exist or is private. To run the same check:

```sh
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```
