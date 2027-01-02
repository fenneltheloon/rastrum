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
    - #chapter("guide/scordatura.typ")[String tunings and scordatura]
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
    - #chapter("reference/overview.typ")[Overview]
    - #chapter("reference/syntax.typ")[Syntax summary]
    - #chapter("reference/structure.typ")[Score structure]
      - #chapter("reference/structure/files.typ")[Files, variables and rules]
      - #chapter("reference/structure/parts.typ")[Parts, staves and voices]
      - #chapter("reference/structure/names.typ")[Instrument names and transposition]
      - #chapter("reference/structure/movements.typ")[Movements]
      - #chapter("reference/structure/cues.typ")[Cues]
      - #chapter("reference/structure/divisi.typ")[Divisi and ossia]
      - #chapter("reference/structure/condensing.typ")[Condensed scores]
    - #chapter("reference/layout.typ")[Page and layout]
      - #chapter("reference/layout/page.typ")[Page]
      - #chapter("reference/layout/header.typ")[Titles and header]
      - #chapter("reference/layout/systems.typ")[Systems and spacing]
      - #chapter("reference/layout/staves.typ")[Staves and brackets]
      - #chapter("reference/layout/fonts.typ")[Text and music fonts]
    - #chapter("reference/notes.typ")[Notes and rhythm]
      - #chapter("reference/notes/notes.typ")[Notes, noteheads and stems]
      - #chapter("reference/notes/accidentals.typ")[Accidentals]
      - #chapter("reference/notes/rests.typ")[Rests]
      - #chapter("reference/notes/beams.typ")[Beams]
      - #chapter("reference/notes/tuplets.typ")[Tuplets]
      - #chapter("reference/notes/grace-notes.typ")[Grace notes]
    - #chapter("reference/staff.typ")[Clefs, meters and bars]
      - #chapter("reference/staff/clefs.typ")[Clefs and octave lines]
      - #chapter("reference/staff/meters.typ")[Keys and meters]
      - #chapter("reference/staff/bars.typ")[Barlines and bar numbers]
      - #chapter("reference/staff/repeats.typ")[Repeats]
    - #chapter("reference/marks.typ")[Marks and text]
      - #chapter("reference/marks/dynamics.typ")[Dynamics and pedal]
      - #chapter("reference/marks/slurs.typ")[Slurs and ties]
      - #chapter("reference/marks/articulations.typ")[Articulations and ornaments]
      - #chapter("reference/marks/tempo.typ")[Tempo and rehearsal marks]
      - #chapter("reference/marks/text.typ")[Staff and system text]
      - #chapter("reference/marks/lines.typ")[Lines]
    - #chapter("reference/harmony.typ")[Lyrics and harmony]
      - #chapter("reference/harmony/lyrics.typ")[Lyrics]
      - #chapter("reference/harmony/chords.typ")[Chord symbols]
      - #chapter("reference/harmony/numerals.typ")[Roman numerals]
      - #chapter("reference/harmony/figured-bass.typ")[Figured bass]
    - #chapter("reference/playing.typ")[Instrument techniques]
      - #chapter("reference/playing/techniques.typ")[Playing techniques]
      - #chapter("reference/playing/fingering.typ")[Fingering and hands]
      - #chapter("reference/playing/tablature.typ")[Tablature, tunings and capo]
      - #chapter("reference/playing/harp.typ")[Harp]
      - #chapter("reference/playing/organ.typ")[Organ]
    - #chapter("reference/commands.typ")[All commands]
    - #chapter("reference/style.typ")[All style settings]
    - #chapter("reference/elements.typ")[All text elements]
    - #chapter("reference/instruments.typ")[Instruments]
      - #chapter("reference/instruments/woodwind.typ")[Woodwinds and saxophones]
      - #chapter("reference/instruments/brass.typ")[Brass]
      - #chapter("reference/instruments/strings.typ")[Bowed strings]
      - #chapter("reference/instruments/plucked.typ")[Plucked strings and rhythm section]
      - #chapter("reference/instruments/keyboard.typ")[Keyboards]
      - #chapter("reference/instruments/voice.typ")[Voices]
      - #chapter("reference/instruments/percussion.typ")[Percussion]
      - #chapter("reference/instruments/world.typ")[World instruments]
      - #chapter("reference/instruments/sketch.typ")[Sketch staves]
    - #chapter("reference/papers.typ")[Paper sizes]
    - #chapter("reference/diagnostics.typ")[Diagnostics]
      - #chapter("reference/diagnostics/syntax.typ")[Syntax errors]
      - #chapter("reference/diagnostics/structure.typ")[Structure errors]
      - #chapter("reference/diagnostics/notation.typ")[Notation and text errors]
      - #chapter("reference/diagnostics/warnings.typ")[Warnings and information]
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
