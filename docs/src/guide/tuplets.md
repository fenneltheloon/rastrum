# Tuplets

`3[ … ]` plays three notes in the time of two. Write `n:m[ … ]` for any other
ratio, or the long form `#tuplet(n/m)[ … ]` (`#tuplet(3)[ … ]` for the usual
ratio):

```rastrum
#part(<flute>)[ 3[ c8 d e ] 3[ f g a ] b2 | 5:4[ c16 b a g f ] e4 3[ d4 c b ] ]
```

Each tuplet is beamed on its own by default, even when two tuplets fall in the
same beat group. To let beams run across tuplets, set `beams.join-tuplets: true`.

A tuplet whose notes form exactly one beam needs no bracket, so only the number
is printed. Other tuplets, such as quarter-note triplets, get a bracket.

```rastrum
#style[ tuplets: (bracket: always, number: ratio) ]
#part(<flute>)[ 3[ c8 d e ] 3[ f4 g a ] ]
```

| Setting | Values |
|---|---|
| `tuplets.bracket` | `auto`, `always`, `never` |
| `tuplets.number` | `number` (3), `ratio` (3:2), `none` |
| `tuplets.bracket-thickness` | line thickness |
