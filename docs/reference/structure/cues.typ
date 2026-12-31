#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Cues")

Notes of another part, in small print over rests. The guide has more in
#cross-link("/guide/cues.typ")[Cues].

#topic-reference("structure/cues", samples: (
  "cues": [
```rastrum
#set cues(in-score: true, size: 0.65)
#part(oboe)[ g'4 a b c | d1 |. ]
#part(violin)[ #cue(@oboe)[R] | g'1 |. ]
```
  ],
))
