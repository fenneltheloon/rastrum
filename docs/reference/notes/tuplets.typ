#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Tuplets")

Triplets and every other ratio, with their brackets and numbers. The guide has more in
#cross-link("/guide/tuplets.typ")[Tuplets].

#topic-reference("notes/tuplets", samples: (
  "tuplets": [
```rastrum
#set tuplets(number: ratio, bracket: always)
#part(flute)[ #tuplet(3)[c8 d e] #tuplet(5:4)[c16 d e f g] c2 |. ]
```
  ],
))
