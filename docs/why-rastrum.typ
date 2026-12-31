#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(
  title: "Why Rastrum",
  description: "What Rastrum owes to LilyPond, what it does differently, and why.",
)

Rastrum exists because of #link("https://lilypond.org")[LilyPond]. For decades,
LilyPond has shown that you can write music as plain text and get a score that
looks engraved by hand. Its developers have done an enormous amount of work,
given it away as free software, and written down what they learned about
engraving in an #link("https://lilypond.org/doc/v2.26/Documentation/essay-big-page")[essay]
that is worth reading whichever program you use. They have our deepest respect
and our thanks.

We also have opinions. A project that starts today can choose its syntax, its
fonts and its tools afresh, with no existing scores to keep working. This page
says what we want from a music language, and how Rastrum goes about it. These
are preferences, and LilyPond's choices have good reasons of their own.

= What we keep
<what-we-keep>
If you know LilyPond, much of Rastrum will look familiar:

- A score is a text file, so you can search it, compare versions and keep it in Git.
- Notes are letters and durations are numbers: `c4 d e8 f`. A duration carries
  forward until the next one, and `'` and `,` move by octaves.
- The program does the engraving. You write the music, and the defaults should
  already look good.

= Writing music the way you think of it
<writing-music-the-way-you-think-of-it>
We want the source to say what a musician would say, with as little around it
as possible.

```rastrum
#key(d, major)
#time(3/4)
#part(clarinet)[ d4-p( f a) | d2.> | c4*-< b* a* | d,2.-f |. ]
```

- #strong[Notes follow the key.] In D major, `f` is F♯, as it is when you read
  or name it. An accidental is written only where the music departs from the
  key. LilyPond asks for the full pitch each time (`fis`), which keeps a
  passage the same whatever key surrounds it. We chose the way players read.
  See #cross-link("/guide/pitch.typ", reference: <which-key-a-note-follows>)[Which key a note follows].
- #strong[An instrument brings what it needs.] `#part(clarinet)` sets the name, the
  clef, the range and the transposition. You write at concert pitch, and the
  clarinet's part comes out transposed.
- #strong[Common marks are one or two characters.] Dynamics, hairpins, slurs and
  articulations are written against their note, so a melody still reads as a melody.

= Syntax that carries over
<syntax-that-carries-over>
We want what you learn here to be useful elsewhere, and what you know from
elsewhere to be useful here. So Rastrum borrows its conventions from
#link("https://typst.app")[Typst] instead of inventing them. Everything in a score
is a command with the same shape, `#name(arguments)[content]`, and what you
write most has a shorter form. Notes are commands too: `c4` is all you need for
most of them, and #cross-link("/guide/adjusting.typ")[`#note(color: blue)[c4]`]
is there when one needs options. The look of a whole score is changed with the
#cross-link("/layout/rules.typ")[set and show rules] of a Typst document:

```rastrum
#set beams(thickness: 0.6)
#show tempo: set text(style: "italic")
#tempo(4=96)[Allegretto]
#part(violin)[ g8 a b c #note(color: blue)[d4] b | g1 |. ]
```

= Names you choose
<names-you-choose>
We want to call the first violin's music `violin1`. Names of
#cross-link("/guide/variables.typ")[variables] can have letters, digits, hyphens and
underscores:

```rastrum
#let violin1-theme = [ g4 a b c ]
#let violin2-theme = [ d4 c b a ]
#part(violin1)[ #violin1-theme | g1 |. ]
#part(violin2)[ #violin2-theme | g1 |. ]
```

The one restriction is that a variable cannot take the name of a command.
Rastrum says so when it happens.

= Extending without a second language
<extending-without-a-second-language>
We want the step from using Rastrum to customizing it to be a small one.
LilyPond is extended in Scheme, which reaches deep into the engraver and can
change almost anything it does. Rastrum starts from the other end: the language
of its commands and rules is also the one you extend it with. A
#cross-link("/guide/typst-blocks.typ")[block of Typst] defines functions, and the
score uses them:

````rastrum
```typst
#let boxed = box.with(stroke: 0.5pt, inset: 3pt, radius: 2pt)
```
#show mark: boxed
#set mark(enclosure: none)
#part(violin)[ #mark c4 d e f | #mark g1 |. ]
````

This has limits. Functions and show rules work on a score's text and on what
stands around the music. The drawing of the music itself is changed through
#cross-link("/reference/style.typ")[style settings] and
#cross-link("/guide/adjusting.typ")[options on single objects], and LilyPond's Scheme
goes further there. For programs that need the engraving itself, there is a
#cross-link("/integration/rust.typ")[Rust library].

= Any music font
<any-music-font>
We want changing the music font to be as easy as changing the text font.
#link("https://www.smufl.org")[SMuFL], a shared standard for music fonts, is
much younger than LilyPond, which draws with Emmentaler, a font made for it.
Rastrum could build on the standard from the start, so any SMuFL font works:

#example(render: false, ```rastrum
#set music(font: "Leland")
```)

The #cross-link("/getting-started/installation.typ", reference: <fonts-the-installer-downloads>)[installer]
downloads a choice of them. Emmentaler is on the list too, in MuseScore's SMuFL
version. See #cross-link("/layout/text.typ", reference: <the-music-font>)[The music font].

= Editors as part of the project
<editors-as-part-of-the-project>
We want good editing tools to come with the language.
#link("https://frescobaldi.org")[Frescobaldi] and the many editor modes for LilyPond
show how much a tool that knows the notation helps. Rastrum develops
its tools in the same repository as the engraver, so a new feature reaches both together:

- a #cross-link("/integration/language-server.typ")[language server] that uses the
  engraver's own parser, with errors as you type, completion, and bar numbers and pitches
  shown in the source
- a #cross-link("/integration/live-preview.typ")[live preview] where a click on a
  note goes to its source
- #cross-link("/integration/editors.typ")[support for the editor you have], and a
  #cross-link("/integration/desktop-editor.typ")[desktop editor] if you would rather not set one up

= Documentation that answers the question
<documentation-that-answers-the-question>
We want you to find the answer on the first page you open. Each chapter of this book
covers one concept, and the chapters most scores need come first. The music
under an example is engraved from the source above it when the book is built, and the
#cross-link("/reference/commands.typ")[reference] tables are generated from the
engraver's code. Error messages count as documentation too: they show
the place, suggest a fix where they can, and have a
#cross-link("/reference/diagnostics.typ")[code you can look up].

= Answers that stay findable
<answers-that-stay-findable>
We want a problem that was solved once to stay solved for whoever has it
next. LilyPond's mailing lists hold decades of generous, expert help. For
Rastrum we chose a forum on the web,
#link("https://github.com/fenneltheloon/rastrum/discussions")[GitHub Discussions],
where each question has its own page that you can search for and link to. Quick
questions are welcome on #link("https://discord.gg/eanTRx9YuY")[Discord] as well.

= Which one to use
<which-one-to-use>
LilyPond is mature, and has been proven on a vast range of music. Rastrum is
young, and its language can still change. If LilyPond suits the way you work,
it is an excellent choice. If the preferences on this page are also yours, try
#cross-link("/getting-started/first-score.typ")[your first score], and
#link("https://github.com/fenneltheloon/rastrum/discussions")[tell us] where we
fall short of them.
