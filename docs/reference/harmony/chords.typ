#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Chord symbols")

Chord symbols: how they are spelled, drawn and placed. The guide has more in
#cross-link("/guide/chord-symbols.typ")[Chord symbols].

#topic-reference("harmony/chords", samples: (
  "chords": [
```rastrum
#set chords(preset: jazz-standards, minor: minus)
#part(guitar)[ #chords[ Cmaj7 s2 Am7 s2 | Dm7 s2 G7(b9) s2 ] e4 g b g | f a g f |. ]
```
  ],
))
