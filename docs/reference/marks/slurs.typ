#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Slurs and ties")

One slur or tie, and the shape of all of them. The guide has more in
#cross-link("/guide/slurs.typ")[Slurs and ties].

#topic-reference("marks/slurs", samples: (
  "slurs": [
```rastrum
#set slurs(max-height: 1.5)
#part(violin)[ c'4( e g c | b g e d) | c2~ c |. ]
```
  ],
))
