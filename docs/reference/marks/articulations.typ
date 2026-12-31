#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Articulations and ornaments")

Fermatas, staccato, accents, trills, turns, breaths and caesuras. The guide has more in
#cross-link("/guide/articulations.typ")[Articulations and ornaments].

#topic-reference("marks/articulations", samples: (
  "articulations": [
```rastrum
#set articulations(scale: 1.3)
#part(violin)[ c'4* d> e_ f^ | g1 fermata |. ]
```
  ],
))
