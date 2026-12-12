# Command line

{{#rastrum cli-help}}

## `rastrum compile`

Engraves a `.ras` file (with everything it includes) and typesets it with the
built-in Typst compiler. The output format follows the extension of `-o`, or
`-f`. A multi-page PNG or SVG output writes one file per page (`score-1.png`,
`score-2.png`, …).

`compile` also accepts `.typ` documents. The Rastrum package is available to
them as `@local/rastrum:0.1.0`. `--root` sets the project root for Typst's file
access.

```sh
rastrum compile score.ras                              # score.pdf, A4
rastrum compile score.ras --paper letter --landscape
rastrum compile motif.ras --paper auto -o motif.svg     # page fits the music
rastrum compile score.ras --condensed --staff-space 1.3
rastrum compile score.ras --set spacing.factor=1.2 --set text.font="EB Garamond"
rastrum compile article.typ
```

`--part horn1` engraves the part score of the part labelled `horn1` instead
of the full score, and `--only oboe --only horn1` a full score of just those
parts.

## `rastrum build`

Writes the full score and every part score: `score.pdf`, and
`score.parts/<label>.pdf` for each part. With `-o out/score.pdf` the part scores
go to `out/score.parts/`. See [Full score and part scores](../layout/parts.md).

## `rastrum parts`

Writes the part scores only, one file per part, into a folder (default
`<score>.parts/`, or `-o <dir>`). Each file is named after the part's label.
`--part` (repeatable) picks which parts.

## `rastrum check`

Parses and builds the score without engraving. It prints every error and warning
with its file, line and column and the offending source line. The exit status is
non-zero if there are errors, which makes it useful in CI and editor integrations.

## `rastrum svg`

Writes all systems stacked into one standalone SVG with embedded text. No page
is involved: this is the quickest way to get an image of some music.

## `rastrum engrave`

Prints the raw engraving as JSON: systems (SVG and text items), header, parts,
page geometry, the resolved style and diagnostics. The format is described in
[Rust library](rust.md#the-output).

## `rastrum style`, `rastrum commands`, `rastrum instruments`

Search the built-in tables. Add `--json` to `style` and `commands` for
machine-readable output.

## `rastrum new`

Creates a starting file for the given instruments:

```sh
rastrum new quartet.ras --instruments violin,violin,viola,cello
```

## `rastrum mdbook`

The documentation preprocessor. See [Documentation preprocessor](mdbook.md).

## Style flags

The dedicated flags are shorthands for style settings and can be mixed with `--set`:

| Flag | Setting |
|---|---|
| `--paper <size>` | `page.size` |
| `--landscape` | `page.orientation: landscape` |
| `--staff-space <mm>` | `page.staff-space` |
| `--condensed` | `condense.enabled: true` |
| `--font <name>` | `text.font` |
| `--set key=value` | any setting; the value is read as JSON when it parses (`0.6`, `true`, `["a","b"]`), else as text |
