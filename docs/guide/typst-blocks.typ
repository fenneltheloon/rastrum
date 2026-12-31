#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Typst in a score")

A score can hold #link("https://typst.app/docs")[Typst], as a Typst document can hold
Rastrum: in a block that starts with #raw("```typst") and ends with three
backticks. Use one for a preface, a legend, performance notes, a table of
the instruments, or the words between two movements:

````rastrum
#set info(title: [Nocturne], composer: "A. Composer")

```typst
Play this piece in the dark. The two players sit
*as far apart as they can*, and begin at #p.

#table(
  columns: 2, stroke: 0.5pt,
  [×], [breathe into the instrument],
  [↑], [a quarter tone higher],
)
```

#part(flute)[ c'4-p g e d | c1 ]
#part(cello)[ c2-p g | c1 ]

```typst
#align(right)[_Tromsø, in January_]
```
````

Everything Typst can typeset can go in a block: headings, tables, figures,
equations, images, packages. It is Typst markup, so code starts with `#`.
#raw("```typ") is short for #raw("```typst"). A block that contains three
backticks itself starts and ends with four.

= Where a block goes
<where-a-block-goes>
A block is typeset where it is written:

- #strong[Before the parts], it is above the music, under the title block.
- #strong[After the parts], it is below the music.
- #strong[In a movement], it is above that movement's music, under its heading, or below the music.
- #strong[Between two movements], it is above the heading of the second. After
  the last movement, it is below the music of the last.

````rastrum
#movement(prelude, title: "Prelude")[
  ```typst _Attacca from silence._```
  #part(cello)[ c4 g e' g, | c1 |. ]
]

```typst
#align(center)[The lights go out. A long pause.]
```

#movement(air, title: "Air")[
  #part(cello)[ e4 d c g | c1 |. ]
]
````

The full score and every part score show the blocks. The `blank`
#cross-link("/layout/templates.typ")[template] does not. The exports to MusicXML and
MIDI leave them out.

A block is as wide as the page's text. On a page that
#cross-link("/layout/pages.typ")[fits the music], it makes the page as wide as it
needs, up to a line of 170 mm.

= Names for the rest of the score
<names-for-the-rest-of-the-score>
What a block defines with `#let` or `#import` can be used in all the Typst code
of the score: in `#markup[…]`, in show rules, in the header fields and in the
blocks after it. A block with only definitions takes no space.

````rastrum
```typst
#let soft(it) = text(fill: rgb("#4a6fa5"), it)
#let boxed = box.with(stroke: 0.5pt, inset: 3pt, radius: 2pt)
```

#set info(title: [Study in #soft[blue]])
#show mark: boxed
#set mark(enclosure: none)
#part(violin)[ #mark c4^#markup[#soft[_lontano_]] d e f | g1 ]
````

The block may come after the code that uses its names. The definitions of a
block inside a movement stay in that block. Typst's `#let` in a block names
Typst values; for music, write
#cross-link("/guide/variables.typ")[Rastrum's own `#let`] outside the block.

`#set` and `#show` rules in a block change that block only. The texts of
the music have #cross-link("/layout/rules.typ")[set and show rules of their own].

= Pages of their own
<pages-of-their-own>
A block that breaks pages (`#pagebreak()`), sets up its own (`#set page(…)`) or
makes one (`#page[…]`) gets pages of its own, and the music goes on after them.
Before the music, these pages come before the title block, and after the
#cross-link("/layout/pages.typ", reference: <title-pages>)[title page] if there is one: this is the place for a
preface or a list of instruments. They have no page number.

````typst
#set info(title: [Quartet])
#set page(paper: "a4", title-page: "on")

```typst
#set page(columns: 2)
= Performance notes
…

#pagebreak()
= Instruments
…
```

#part(violin1)[ … ]
````

In a bound score, an empty page follows them where the music would otherwise
start on the wrong side. A block that is longer than a page starts on a new
page too. On a page that fits the music, and in a `score(…)` in a Typst
document, there is only one page, so the breaks and the `#set page(…)` rules are
left out.

= Files and packages
<files-and-packages>
Paths are relative to the file the block is written in, as in Typst. Paths
that start with `/` begin at the main file's folder, and Typst cannot read
files outside it.

````typst
```typst
#import "lib/notation.typ": legend
#import "@preview/cetz:0.4.2"
#legend
#image("images/setup.svg", width: 60%)
```
````

The built-in Typst finds the packages Typst itself has installed or downloaded
on this computer. It downloads none: to get a package, compile a document that
imports it with `typst` once, or typeset the score with an
#cross-link("/integration/cli.typ")[installed Typst] (`--typst`).
`rastrum watch` and the live preview typeset the score again when one of these
files changes.

In a Typst document that reads the score with `score(…)`, Typst resolves paths from
the package unless you tell it otherwise: see
#cross-link("/integration/typst.typ", reference: <typst-in-the-score>)[Typst in the score].

= Blocks in music
<blocks-in-music>
In music, a block is a text on the note before it, the same as
#cross-link("/guide/text.typ", reference: <markup-typst-markup-and-options>)[`#markup[…]`], and takes the same prefixes. Use it when
the text has brackets that do not pair up, or runs over several lines:

````rastrum
#part(violin)[
  c4^```typst _poco_ *rit.*``` d e_```typst [sempre ♭``` f | g1
]
````

= Scores in the Typst in a score
<scores-in-blocks>
A block can use the #cross-link("/integration/typst.typ")[Rastrum package] for music examples in
its text. Its fence has four backticks, as it holds one with three:

`````text
````typst
#import "@local/rastrum:0.2.0": *
#show: rastrum-blocks

Begin every trill on the note above:
```ras
#part(flute)[ c4 #trill d ]
```
````
`````

= Mistakes
<mistakes>
Typst checks the blocks with the rest of the score's Typst code, and
`rastrum check` and the editors show what it finds at its place in the score
(#cross-link("/reference/diagnostics/notation.typ", reference: <e0204>)[E0204]):

````text
error[E0204]: unknown variable: legnd
 --> score.ras:3:2
  |
3 | #legnd
  |  ^^^^^ in this Typst code
````

A block in another language is an error, as is one that is not closed.
