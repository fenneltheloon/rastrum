# Rastrum

Rastrum is a music markup language and an engraver. You write music as plain
text, and Rastrum lays it out with the care of a hand-engraved score: SMuFL
glyphs from the Bravura font, optical spacing, automatic beaming, collision
avoidance and a style system with well over a hundred settings.

```rastrum
#set info(title: [Minuet in G])
#key(g, major)
#time(3/4)
#tempo(4=112, parens: true)[Allegretto]

#part(piano)[
  #staff[ d4-p g,8( a b c) | d4 g,* g* | e'4( c8 d e f#) | g4 g,* g* | ]
  #staff[ <g, b d>2 a4 | b2. | c2. | b2. | ]
]
```

Rastrum is built on [Typst](https://typst.app). The engraver draws the music,
and Typst sets the text and the pages. That gives you three ways to use it:

- **Standalone scores.** `rastrum compile score.ras` produces a PDF, SVG or PNG.
  The page size, margins and fonts come from the score's style.
- **Scores inside documents.** The Typst package puts music anywhere in a
  Typst document: articles, theory worksheets, books, slides.
- **A library.** The Rust crate returns engraved systems as SVG plus positioned
  text, ready for your own layouts or applications.

## How this book is organised

- *Getting started* installs Rastrum and walks through a first score.
- *The language* covers every notation feature, one concept per chapter. Each
  has worked examples, and the music under each example is engraved from that
  source when the book is built.
- *Layout and engraving* explains the style system, pages, spacing, condensed
  scores and part extraction.
- *Using Rastrum* documents the command line, every function of the Typst
  package, the Rust API and this documentation's own preprocessor.
- *Reference* contains tables generated from the engraver's source code: all
  style settings, commands and instruments. They cannot fall out of date.

## Design principles

- **Readable input.** Pitches are relative, durations carry forward, and common
  marks have one-character shorthands. A melody reads like a melody.
- **Concert pitch in, written pitch out.** Always enter music at concert pitch.
  Transposing instruments are written transposed automatically.
- **Good defaults, everything adjustable.** The defaults follow published
  engraving practice (Gould, *Behind Bars*; Ross, *The Art of Music Engraving*).
  Every distance, thickness and rule is a style setting.
- **Helpful errors.** Every problem is reported with a file, line, column and
  a suggestion where one is possible.
