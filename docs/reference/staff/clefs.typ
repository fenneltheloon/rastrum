#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Clefs and octave lines")

Clefs, 8va and 15ma, written or chosen for you. The guide has more in
#cross-link("/guide/clefs.typ")[Clefs and ottavas].

#topic-reference("staff/clefs", samples: (
  "clefs": [
```rastrum
#set clefs(auto: false)
#part(cello)[ c4 g d' a | e'1 |. ]
```
  ],
))
