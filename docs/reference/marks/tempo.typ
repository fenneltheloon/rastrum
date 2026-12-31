#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Tempo and rehearsal marks")

Tempo marks, metronome marks and rehearsal marks. The guide has more in
#cross-link("/guide/marks.typ")[Tempo and rehearsal marks].

#topic-reference("marks/tempo", samples: (
  "marks": [
```rastrum
#set marks(rehearsal-enclosure: circle, rehearsal-sequence: numbers)
#part(flute)[ mark #tempo(4=72)[Andante] c4 d e f | mark g1 |. ]
```
  ],
))
