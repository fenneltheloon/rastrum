#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Systems and spacing")

Templates, line breaks, note spacing and system dividers. The guide has more in
#cross-link("/layout/spacing.typ")[Spacing and line breaks]
and #cross-link("/layout/templates.typ")[Templates and layout].

#topic-reference("layout/systems", samples: (
  "layout": [
```rastrum
#set layout(bars-per-system: 2)
#part(flute)[ c4 d e f | g a b c | c b a g | c,1 |. ]
```
  ],
  "spacing": [
```rastrum
#set spacing(factor: 1.5)
#part(flute)[ c4 d e8 f g a | c1 |. ]
```
  ],
))
