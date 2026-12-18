#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Tuplets")

`#tuplet(3)[ … ]` plays three notes in the time of two. Give any other ratio
as `n:m`, `#tuplet(5:4)[ … ]`; a single number takes the usual ratio
(`3` is `3:2`, `5` is `5:4`):

```rastrum
#part(flute)[ #tuplet(3)[ c8 d e ] #tuplet(3)[ f g a ] b2 | #tuplet(5:4)[ c16 b a g f ] e4 #tuplet(3)[ d4 c b ] ]
```

Each tuplet is beamed on its own by default, even when two tuplets fall in the
same beat group. To let beams run across tuplets, set `#set beams(join-tuplets: true)`.

A tuplet whose notes form exactly one beam needs no bracket, so only the number
is printed. Other tuplets, such as quarter-note triplets, get a bracket.

```rastrum
#set tuplets(bracket: always, number: ratio)
#part(flute)[ #tuplet(3)[ c8 d e ] #tuplet(3)[ f4 g a ] ]
```

#table(
  columns: 2,
  table.header([Setting], [Values]),
  [`tuplets.bracket`],
  [`auto`, `always`, `never`],
  [`tuplets.number`],
  [`number` (3), `ratio` (3:2), `none`],
  [`tuplets.bracket-thickness`],
  [line thickness],
)
