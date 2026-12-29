#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Chords")

Write the notes of a chord between `<` and `>`, followed by the duration:

```rastrum
#part(piano)[ <c e g>4 <d f a> <e g b>2 | <c e g c>1 ]
```

Inside a chord each note is relative to the one before it, so chords are
usually written bottom to top. After the chord, the next note is relative to
the chord's #emph[first] note.

Accidentals, ties and articulations work as on single notes:

```rastrum
#key(a, major)
#part(piano)[ <a c e>4* <b d f>> <c e a>2~ | <c e a>1 ]
```

To tie only some of a chord's notes, write `~` on them inside the chord,
`<c e g~>2 g`, or `#tie(…)` for a tie with options, `<c e g #tie(dashed)>2 g`:
see #cross-link("/guide/slurs.typ", reference: <ties>)[Ties].

Rastrum handles the details of chord engraving:

- Notes a second apart sit on opposite sides of the stem.
- Accidentals are stacked in columns so they don't collide.
- Dots are placed in the spaces.
