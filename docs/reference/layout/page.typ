#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Page")

Paper, margins, page numbers and the size of the music. The guide has more in
#cross-link("/layout/pages.typ")[Pages and paper sizes].

#topic-reference("layout/page", samples: (
  "page": [
```rastrum
#set page(paper: "a6", flipped: true, margin: 12mm, staff-space: 1.5mm)
#set info(title: [Study], composer: "A. Composer")
#part(violin)[ c'4 d e f | g a b c | d c b a | g1 |. ]
```
  ],
))
