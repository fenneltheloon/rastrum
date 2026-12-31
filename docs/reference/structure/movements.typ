#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Movements")

Works in several movements, their headings and what a tacet player sees. The guide has more in
#cross-link("/guide/movements.typ")[Movements].

#topic-reference("structure/movements", samples: (
  "movements": [
```rastrum
#set movements(heading-align: left, numbers: none)
#movement(adagio, title: "Adagio")[ #part(flute)[ c2 d | e1 |. ] ]
#movement(finale, title: "Finale")[ #part(flute)[ g4 f e d | c1 |. ] ]
```
  ],
))
