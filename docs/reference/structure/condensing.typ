#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Condensed scores")

Players of the same instrument on one staff. The guide has more in
#cross-link("/layout/condensing.typ")[Condensed scores].

#topic-reference("structure/condensing", samples: (
  "condense": [
```rastrum
#set condense(enabled: true)
#part(flute1)[ e'4 f g a | g1 |. ]
#part(flute2)[ c'4 d e f | e1 |. ]
```
  ],
))
