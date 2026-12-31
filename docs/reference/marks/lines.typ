#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Lines")

Lines over the music and beside chords. The guide has more in
#cross-link("/guide/lines.typ")[Lines].

#topic-reference("marks/lines", samples: (
  "lines": [
```rastrum
#set lines(style: dashed, end: hook)
#part(violin)[ #line(text: "sul tasto")[ c'4 d e f ] | g1 |. ]
```
  ],
))
