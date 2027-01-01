#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Rests")

Rests, full-bar rests and rests of many bars. The guide has more in
#cross-link("/guide/notes.typ")[Notes, rests and durations].

#topic-reference("notes/rests", samples: (
  "rests": [
```rastrum
#set rests(multi-rests: on)
#part(horn)[ c4 d e f | R*8 | g1 |. ]
```
```rastrum
#set rests(multi-rests: on, multi-rest-style: "old-style")
#part(horn)[ c4 d e f | R*7 | g1 |. ]
```
  ],
))
