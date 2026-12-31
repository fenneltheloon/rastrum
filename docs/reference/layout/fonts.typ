#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Text and music fonts")

The font and size of every kind of text, and the font of the music. The guide has more in
#cross-link("/layout/text.typ")[Text and fonts].

#topic-reference("layout/fonts", samples: (
  "text": [
```rastrum
#set text(font: "Noto Sans", tempo-size: 3)
#tempo(4=72)[Andante]
#part(flute)[ c4^"dolce" d e f |. ]
```
  ],
))
