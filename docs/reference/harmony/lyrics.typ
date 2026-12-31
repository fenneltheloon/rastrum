#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Lyrics")

Verses, syllables and where they stand. The guide has more in
#cross-link("/guide/lyrics.typ")[Lyrics].

#topic-reference("harmony/lyrics", samples: (
  "lyrics": [
```rastrum
#set lyrics(distance: 3)
#part(soprano)[ c4 d e2 |. #lyrics[ Glo- ri- a ] ]
```
  ],
))
