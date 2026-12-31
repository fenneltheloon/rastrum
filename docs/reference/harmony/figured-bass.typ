#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Figured bass")

Figures under a bass line. The guide has more in
#cross-link("/guide/figured-bass.typ")[Figured bass].

#topic-reference("harmony/figured-bass", samples: (
  "figured-bass": [
```rastrum
#set figured-bass(scale: 1.6)
#part(cello)[ #figured-bass[ <6>2 <6 5>2 | <_>1 ] e2 f | g1 |. ]
```
  ],
))
