#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Staves and brackets")

Staff lines, the distance between staves, brackets and braces. The guide has more in
#cross-link("/layout/spacing.typ")[Spacing and line breaks].

#topic-reference("layout/staves", samples: (
  "staves": [
```rastrum
#set staves(gap-within-part: 7, line-thickness: 0.2)
#part(piano)[ #staff[ c'4 d e f | g1 |. ] #staff[ c1 | c |. ] ]
```
  ],
  "brackets": [
```rastrum
#set brackets(thickness: 1)
#part(violin)[ c'4 d e f |. ]
#part(viola)[ c1 |. ]
#part(cello)[ c1 |. ]
```
  ],
))
