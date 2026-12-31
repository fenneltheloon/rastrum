#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Harp")

Pedal settings, lever settings and Salzedo's signs. The guide has more in
#cross-link("/guide/harp-and-organ.typ")[Harp and organ].

#topic-reference("playing/harp", samples: (
  "pedals": [
```rastrum
#set pedals(opening: names)
#part(harp)[ #pedals("d cs bf | ef f g a") cs'4 d ef f |. ]
```
  ],
  "levers": [
```rastrum
#set levers(changes: names)
#part(lever-harp)[ #levers("c d e f g a b") c'4 d e f | #levers("fs5") g1 |. ]
```
  ],
))
