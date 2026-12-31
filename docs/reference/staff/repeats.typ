#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Repeats")

Endings, segno and coda, bar repeats, slashes and bar counts. The guide has more in
#cross-link("/guide/repeats.typ")[Repeats and endings].

#topic-reference("staff/repeats", samples: (
  "bar-repeats": [
```rastrum
#set bar-repeats(number: false)
#part(flute)[ c4 d e f | g a b c | #bar-repeat(2) | c1 |. ]
```
  ],
  "count": [
```rastrum
#set count(every: 2)
#part(flute)[ #count[ c4 d e f | #bar-repeat(times: 3) ] | g1 |. ]
```
  ],
))
