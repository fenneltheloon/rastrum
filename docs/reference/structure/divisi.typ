#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Divisi and ossia")

A section that splits, and alternative passages. The guide has more in
#cross-link("/guide/divisi.typ")[Divisi]
and #cross-link("/guide/ossia.typ")[Ossia staves].

#topic-reference("structure/divisi", samples: (
  "divisi": [
```rastrum
#set divisi(label: "divisi")
#part(violin)[ c'4 d e f | #divisi[ e4 f g a ][ c4 d e f ] | c1 |. ]
```
  ],
  "ossia": [
```rastrum
#set ossia(size: 0.6)
#part(violin)[ c'4 d e f | #ossia[ e4 g c e ] g,4 a b c | d1 |. ]
```
  ],
))
