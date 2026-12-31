#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Beams")

Automatic beaming, beam groups and the shape of beams. The guide has more in
#cross-link("/guide/beaming.typ")[Beaming].

#topic-reference("notes/beams", samples: (
  "beams": [
```rastrum
#set beams(thickness: 0.6, max-slope: 0.5)
#part(violin)[ c'8 e g c c g e c | c16 d e f g a b c c2 |. ]
```
  ],
))
