// The Rastrum book, built with shiroa (https://github.com/Myriad-Dreamin/shiroa).
//
// From the repository's root:
//
//   shiroa build --root . --mode static-html docs
//   shiroa serve --root . --mode static-html docs
//
// `--root .` lets the pages import the Typst package in `typst/rastrum`,
// which engraves the examples.

#import "@preview/shiroa:0.4.0": *

#show: book

// Within each part the chapters go from what scores need most to what few need.
// The generated references and the editors' completions follow the same idea,
// from the lists in `crates/rastrum-core/src/usage.rs`.
#book-meta(
  title: "Rastrum",
  description: "A music markup language and engraver built on Typst",
  repository: "https://github.com/fenneltheloon/rastrum",
  repository-edit: "https://github.com/fenneltheloon/rastrum/edit/main/docs/{path}",
  language: "en",
  summary: [
    #prefix-chapter("introduction.typ")[Introduction]
    #prefix-chapter("why-rastrum.typ")[Why Rastrum]
    = Getting started
    - #chapter("getting-started/installation.typ")[Installation]
    - #chapter("getting-started/first-score.typ")[Your first score]
    = Everyday notation
    - #chapter("guide/notes.typ")[Notes, rests and durations]
    - #chapter("guide/pitch.typ")[Pitch, octaves and accidentals]
    - #chapter("guide/keys-and-meters.typ")[Keys, meters and polymeter]
    - #chapter("guide/bars.typ")[Bars and barlines]
    - #chapter("guide/parts.typ")[Parts, staves and voices]
    - #chapter("guide/instruments.typ")[Instruments and transposition]
    - #chapter("guide/header.typ")[Score header]
    - #chapter("guide/slurs.typ")[Slurs and ties]
    - #chapter("guide/dynamics.typ")[Dynamics and hairpins]
    - #chapter("guide/articulations.typ")[Articulations and ornaments]
    - #chapter("guide/chords.typ")[Chords]
    - #chapter("guide/beaming.typ")[Beaming]
    - #chapter("guide/clefs.typ")[Clefs and ottavas]
    - #chapter("guide/marks.typ")[Tempo and rehearsal marks]
    - #chapter("guide/text.typ")[Staff and system text]
    - #chapter("guide/tuplets.typ")[Tuplets]
    - #chapter("guide/lyrics.typ")[Lyrics]
    - #chapter("guide/repeats.typ")[Repeats and endings]
    - #chapter("guide/grace-notes.typ")[Grace notes]
    - #chapter("guide/chord-symbols.typ")[Chord symbols]
    = More notation
    - #chapter("guide/variables.typ")[Variables]
    - #chapter("guide/movements.typ")[Movements]
    - #chapter("guide/ensembles.typ")[Starting a score for an ensemble]
    - #chapter("guide/multi-file.typ")[Multi-file projects]
    - #chapter("guide/lines.typ")[Lines]
    - #chapter("guide/adjusting.typ")[Adjusting one object]
    - #chapter("guide/fingering.typ")[Fingering]
    - #chapter("guide/percussion.typ")[Percussion]
    - #chapter("guide/tablature.typ")[Fretted instruments and tablature]
    - #chapter("guide/cues.typ")[Cues]
    - #chapter("guide/doublings.typ")[Players and doublings]
    - #chapter("guide/divisi.typ")[Divisi]
    - #chapter("guide/noteheads.typ")[Noteheads, shape notes and colour]
    - #chapter("guide/typst-blocks.typ")[Typst in a score]
    - #chapter("guide/free-meter.typ")[Irregular bars, free meter and cadenzas]
    - #chapter("guide/harp-and-organ.typ")[Harp and organ]
    - #chapter("guide/ossia.typ")[Ossia staves]
    - #chapter("guide/roman-numerals.typ")[Roman numerals]
    - #chapter("guide/figured-bass.typ")[Figured bass]
    - #chapter("guide/large-project.typ")[A large project]
    = Layout and engraving
    - #chapter("layout/style.typ")[The style system]
    - #chapter("layout/pages.typ")[Pages and paper sizes]
    - #chapter("layout/spacing.typ")[Spacing and line breaks]
    - #chapter("layout/parts.typ")[Full score and part scores]
    - #chapter("layout/text.typ")[Text and fonts]
    - #chapter("layout/templates.typ")[Templates and layout]
    - #chapter("layout/rules.typ")[Set and show rules]
    - #chapter("layout/accidentals.typ")[Accidentals and cautionaries]
    - #chapter("layout/condensing.typ")[Condensed scores]
    = Using Rastrum
    - #chapter("integration/desktop-editor.typ")[The desktop editor]
    - #chapter("integration/cli.typ")[Command line]
    - #chapter("integration/live-preview.typ")[Live preview]
    - #chapter("integration/editors.typ")[Other editors]
    - #chapter("integration/playground.typ")[The web playground]
    - #chapter("integration/typst.typ")[Typst package]
    - #chapter("integration/musicxml.typ")[MusicXML import and export]
    - #chapter("integration/midi.typ")[MIDI import and export]
    - #chapter("integration/language-server.typ")[Language server]
    - #chapter("integration/rust.typ")[Rust library]
    - #chapter("integration/mdbook.typ")[Documentation preprocessor]
    = Reference
    - #chapter("reference/syntax.typ")[Syntax summary]
    - #chapter("reference/commands.typ")[Commands]
    - #chapter("reference/style.typ")[Style settings]
    - #chapter("reference/instruments.typ")[Instruments]
    - #chapter("reference/elements.typ")[Elements]
    - #chapter("reference/papers.typ")[Paper sizes]
    - #chapter("reference/diagnostics.typ")[Diagnostics]
    = Design notes
    - #chapter("design/architecture.typ")[Architecture]
    - #chapter("design/editor-toolkit.typ")[The editor toolkit]
    - #chapter("design/playback.typ")[Playback (proposal)]
    - #chapter("design/checks.typ")[Pull request checks]
    - #chapter("design/releasing.typ")[Releasing]
    - #chapter("design/website.typ")[The website]
    - #chapter("design/bug-reports.typ")[Bug reports]
    - #chapter("design/logo.typ")[The logo]
  ],
)

#build-meta(dest-dir: "book")

// The page template every page uses.
#import "/docs/templates/page.typ": project
#let book-page = project
