#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Barlines and bar numbers")

Kinds of barlines, how they join staves, and bar numbers. The guide has more in
#cross-link("/guide/bars.typ")[Bars and barlines].

#topic-reference("staff/bars", samples: (
  "barlines": [
```rastrum
#set barlines(connect: all)
#part(flute)[ c'4 d e f | g1 |. ]
#part(oboe)[ c'2 d | e1 |. ]
```
  ],
  "bar-numbers": [
```rastrum
#set bar-numbers(show: all, enclosure: box)
#part(flute)[ c4 d e f | g1 | c,1 |. ]
```
  ],
))
