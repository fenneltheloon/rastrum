# Commands

Commands start with `#` and apply to the preceding note, unless the
description says they take effect where they appear. A command and a note are
separate objects, so put whitespace between them: `c4 #p`, `f# #fermata`,
`#mark[A] c1`. Two commands are separated the same way: `c4 #p #<`. (`c4#p`
and `#p#<` are errors that show the spaced spelling.) Commands may touch
brackets: `[a8 #p( b)]`. Their syntax follows Typst's function calls:

| Form | Example |
|---|---|
| `#name` | `#fermata`, `#p`, `#mark` |
| `#name(arguments)` | `#key(d, major)`, `#time(3/4)`, `#clef(bass)` |
| `#name[content]` | `#text[dolce]`, `#mark[B]`, `#grace[d16 e]` |
| `#name(arguments)[content]` | `#mark(enclosure: circle)[Coda]`, `#tuplet(3/2)[c8 d e]` |

Arguments are separated by commas. Named arguments (`enclosure: circle`)
override a style setting for that one instance. Text arguments may be quoted
(`#text("dolce")`). As in Typst, the parentheses and brackets must follow the
name directly, without a space. Commands that take no arguments leave a
following `(` or `[` alone, so `c4 #p( d e)` starts a slur and `c8 #p[ d e]` a
beam. In text content, write `\]` for a literal `]`.

An unknown name, or a misspelt one, is an error with a suggestion. The old
LilyPond-style `\name` spelling is an error too, and the message names the new
spelling.

This list is generated from the engraver's command table, the same table the
parser checks commands against, so it always matches what Rastrum accepts. In
the signatures, `name?` is an optional argument and `name: values` a named
one. Positional arguments can also be given by name (`#key(tonic: d)`). The
**Where** column says whether a command belongs after a note, anywhere in the
music, or also at the top level of a file, where it applies to every part.

The most common marks also have shorthands written directly after the note:
`*` staccato, `_` tenuto, `>` accent, `^` marcato, `~` tie, `(` `)` slur,
`[` `]` beam.

{{#rastrum commands}}
