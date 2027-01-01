#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "All commands")

Commands apply to the preceding note, unless the description says they take
effect where they appear. Their syntax follows Typst's: a command given
arguments or content is written with `#`, like a function call, and a command
given neither is written bare, like a symbol in Typst's math mode:

#table(
  columns: 2,
  table.header([Form], [Example]),
  [`name`],
  [`fermata`, `mark`, `segno`, `break`],
  [`#name(arguments)`],
  [`#key(d, major)`, `#meter(3/4)`, `#clef(bass)`],
  [`#name[content]`],
  [`#markup[dolce]`, `#mark[B]`, `#grace[d16 e]`],
  [`#name(arguments)[content]`],
  [`#mark(enclosure: circle)[Coda]`, `#tuplet(3:2)[c8 d e]`],
)

Parentheses hold only options; text and music are content and go in brackets.
`#mark[B]`, `#tempo(4=72)[Andante]` and `#attacca[subito]` are right, and
`#mark("B")`, `#tempo(text: "Andante")` and `#attacca("subito")` are errors
that show the bracket form. `#volta(2)` is an ending number, an option; a
label such as `1.–3.` is content: `#volta[1.–3.]`.

A bare command is a word of its own, separated from notes and other commands by
whitespace: `c4 fermata`, `fs fermata`, `#mark[A] c1`. (`c4fermata` and
`#p#<` are errors that show the spaced spelling.) A word that is a note keeps
meaning the note, and on a percussion staff a drum name such as `open` is the
drum. Writing `#` on a command without arguments is allowed too (`#fermata`).
A command may touch the bracket that ends a beam or slur, `(a4 b fermata)`.

Dynamics and hairpins attach to their note with `-` instead: `c4-p`, `c4-f`,
`c4-mf<`, `c4-<`, `e2-!`, `e2-!f>`, `c4-f-<`. The `-` sets them apart from notes, so
`c4-f` is forte while `c4 f` is two notes. See
#cross-link("/guide/dynamics.typ")[Dynamics and hairpins].

Arguments are separated by commas. Named arguments (`enclosure: circle`)
override a style setting for that one instance. Every object of the notation
also takes the options `dx`, `dy`, `scale`, `color`, `hide`, `rotate`, `opacity`,
`origin` and `skew`, shown as `…` in the signatures: see
#cross-link("/guide/adjusting.typ")[Adjusting one object]. Text arguments may be quoted
(`#part(violin, name: "Violin I")`). As in Typst, the parentheses and brackets must follow the
name directly, without a space.

Parentheses and brackets that touch a command are always its options and its
content, and only a command written with `#` has them. A slur or beam that starts
after a command is separated from it by a space:

#table(
  columns: 2,
  table.header([Write], [Meaning]),
  [`c4 fermata (d e)`, `c4 #fermata (d e)`],
  [a fermata, then a slur],
  [`c8 fermata [d e]`, `c8 #fermata [d e]`],
  [a fermata, then a beam],
  [`#fermata(long)[ d e ]`],
  [a long fermata on each note],
  [`c4 fermata(d e)`, `c8 fermata[d e]`],
  [errors: a bare command has no options or content],
  [`c4 #fermata(d e)`, `c4 ped(d e)`],
  [errors: these are not options],
)

In text content, write `\]` for a literal `]`.

An unknown name, or a misspelt one, is an error with a suggestion. The old
LilyPond-style `\name` spelling is an error too, and the message names the new
spelling.

Each command below links to its entry, with its signature, its arguments and an
example. The entries are generated from the engraver's command table, the same
table the parser checks commands against, so they always match what Rastrum
accepts. In a signature, `name?` is an optional argument. Those marked
#emph[positional] can also be given by name (`#key(tonic: D)`); all others need
their name. Beside a command's name stands where it goes: after a note, in the
music, or also at the top level of a file, where it applies to every part.

The most common marks also have shorthands written directly after the note:
`*` staccato, `_` tenuto, `>` accent, `^` marcato, `~` tie, `(` `)` slur,
`[` `]` beam. Text has its own shorthand, attached to the note:
`c4^"dolce"` above, `c4_"pizz."` below, `c4-"cantabile"` placed automatically (see
#cross-link("/guide/text.typ")[Staff and system text]).

#commands-list()
