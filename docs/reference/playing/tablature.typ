#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Tablature, tuning and capo")

Fretted instruments: tab staves, tunings and the capo. The guide has more in
#cross-link("/guide/tablature.typ")[Fretted instruments and tablature].

#topic-reference("playing/tablature", samples: (
  "tab": [
```rastrum
#set tab(show: both, rhythms: on)
#part(guitar)[ e4 g b g | c1 |. ]
```
  ],
  "capo": [
```rastrum
#set capo(notation: sounding)
#part(guitar)[ #capo(fret: 2) a4 b c d |. ]
```
  ],
))
