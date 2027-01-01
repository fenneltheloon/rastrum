#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Your first score")

Create a file called `hello.ras`:

#example(page: true, ```rastrum
#set info(title: [Hello], composer: [Me])
#key(g, major)
#meter(4/4)

#part(violin)[ g4 a b c | d2 b | c4 b a g | a1 |. ]
```)

Compile it, and you get the page above:

```sh
rastrum compile hello.ras          # → hello.pdf
rastrum compile hello.ras -o hello.png
rastrum compile hello.ras --paper a4   # on A4 paper
```

The page is sized to fit the music unless you choose a
#cross-link("/layout/pages.typ", reference: <paper>)[paper size], with `--paper` or with
`#set page(paper: "a4")` in the file.

The pieces of the file:

- #strong[Header fields] (`#set info(title: […], composer: "…")`) appear in the title block.
- #strong[`#key` and `#meter`] at the top level apply to every part.
- #strong[`#part(violin)[ … ]`] creates a part played by a violin. The instrument id
  sets the clef, the name, the range and the transposition.
- #strong[The music] is a list of notes. `g4` is a G quarter note. Durations carry
  forward, so `a b c` are quarters too. `|` checks that a bar is complete, and
  `|.` ends the piece with a final barline.

= Adding a second instrument
<adding-a-second-instrument>
```rastrum
#key(g, major)
#meter(4/4)

#part(violin)[ g4 a b c | d2 b | c4 b a g | a1 |. ]
#part(cello)[ g2 d | g2 b | c2 a | d1 |. ]
```

Parts are stacked in the order you write them. Brackets and braces follow the
instrument families.

= Making it look different
<making-it-look-different>
Every engraving decision can be changed with a #cross-link("/layout/rules.typ")[set rule]:

```rastrum
#set page(paper: "a5")
#set bar-numbers(show: all)
#set notes(notehead-scale: 1.15)
#key(g, major)
#meter(4/4)
#part(violin)[ g4 a b c | d2 b | c4 b a g | a1 |. ]
```

The same settings can come from the command line
(`--set bar-numbers.show=all`) or from Typst (`style: ("bar-numbers.show": "all")`).
See #cross-link("/layout/style.typ")[The style system].

= Checking for mistakes
<checking-for-mistakes>
```sh
rastrum check hello.ras
```

#example(fail: true, ```rastrum
#meter(4/4)
#part(flute)[ c4 d e f | g a b c | c1 #fermatta ]
```)

Problems are reported with their position and, where possible, a suggestion.
In this example `#fermatta` is misspelt. Warnings, such as a bar that is too
short or a note outside the instrument's range, are reported without stopping
the engraving.
