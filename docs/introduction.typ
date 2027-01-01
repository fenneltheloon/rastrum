#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(
  title: "Rastrum",
  description: "A music markup language and an engraver: write music as plain text, and Rastrum lays it out with the care of a hand-engraved score.",
)

#logo()

Rastrum is a music markup language and an engraver. You write music as plain
text, and Rastrum lays it out with the care of a hand-engraved score: SMuFL
glyphs from the Bravura font, optical spacing, automatic beaming, collision
avoidance and a style system with more than 550 settings.

```rastrum
#set info(title: [Minuet in G])
#key(g, major)
#meter(3/4)
#tempo(4=112, parens: true)[Allegretto]

#part(piano)[
  #staff[ d4-p g,8( a b c) | d4 g,* g* | e'4( c8 d e f) | g4 g,* g* | ]
  #staff[ <g, b d>2 a4 | b2. | c2. | b2. | ]
]
```

Rastrum is built on #link("https://typst.app")[Typst]. The engraver draws the music,
and Typst sets the text and the pages. That gives you four ways to use it:

- #strong[Standalone scores.] `rastrum compile score.ras` produces a PDF, SVG or PNG, or #cross-link("/integration/musicxml.typ")[MusicXML] for other notation programs, or #cross-link("/integration/midi.typ")[MIDI] to listen to.
  The page size, margins and fonts come from the score's style.
- #strong[Scores inside documents.] The Typst package puts music anywhere in a
  Typst document: articles, theory worksheets, books, slides.
- #strong[Typst inside scores.] A #cross-link("/guide/typst-blocks.typ")[block of Typst] in a score adds
  a preface, a legend or a table, and functions for the score's text.
- #strong[A library.] The Rust crate returns engraved systems as SVG plus positioned
  text, ready for your own layouts or applications.

To try it without installing anything, write a score in the #cross-link("/integration/playground.typ")[web playground].

You need not start from nothing: `rastrum import` turns #cross-link("/integration/musicxml.typ", reference: <musicxml-import>)[MusicXML]
and #cross-link("/integration/midi.typ", reference: <midi-import>)[MIDI] files into source you can edit.

The #link("https://rastrum-engraver.org")[website] has the downloads, and a
#link("https://sketch.rastrum-engraver.org")[playground] to try Rastrum in the browser. Ask questions and
share scores in the #link("https://github.com/fenneltheloon/rastrum/discussions")[forum].

#cross-link("/why-rastrum.typ")[Why Rastrum] says what the project owes to LilyPond, what it
does differently, and why.

= How this book is organised
<how-this-book-is-organised>
- #emph[Getting started] installs Rastrum and walks through a first score.
- #emph[Everyday notation] covers what most scores need, one concept per chapter:
  notes, keys and meters, parts, dynamics, text, lyrics. Each chapter has worked
  examples, and the music under each example is engraved from that source when
  the book is built.
- #emph[More notation] covers the rest in the same way: larger projects, cues and
  doublings, and what belongs to one instrument or style.
- #emph[Layout and engraving] explains the style system, pages, spacing, condensed
  scores and part extraction.
- #emph[Using Rastrum] documents the desktop editor, the command line, every function of the Typst
  package, the Rust API and this documentation's own preprocessor.
- #emph[Reference] contains tables generated from the engraver's source code: all
  style settings, commands and instruments. They cannot fall out of date.
- #emph[Design notes] are for those who work on Rastrum itself.

In each part, the chapters that most scores need come first.

= Where to get help
<where-to-get-help>
- #link("https://discord.gg/eanTRx9YuY")[Discord] has a help forum, a place to show your scores, and
  channels for each way to use Rastrum.
- #link("https://github.com/fenneltheloon/rastrum/discussions")[GitHub Discussions] takes the same questions and
  ideas, where a search engine can find them later.
- #link("https://github.com/fenneltheloon/rastrum/issues")[GitHub issues] track bugs until they are fixed.

= Design principles
<design-principles>
- #strong[Readable input.] Pitches are relative, durations carry forward, and common
  marks have one-character shorthands. A melody reads like a melody.
- #strong[Concert pitch in, written pitch out.] Always enter music at concert pitch.
  Transposing instruments are written transposed automatically.
- #strong[Good defaults, everything adjustable.] The defaults follow published
  engraving practice (Gould, #emph[Behind Bars]; Ross, #emph[The Art of Music Engraving]).
  Every distance, thickness and rule is a style setting.
- #strong[Helpful errors.] Every problem is reported with a file, line, column and
  a suggestion where one is possible.
