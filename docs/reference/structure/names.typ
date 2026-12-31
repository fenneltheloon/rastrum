#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Instrument names and transposition")

Names before the systems, instrument changes and transposing parts. The guide has more in
#cross-link("/guide/instruments.typ")[Instruments and transposition].

#topic-reference("structure/names", samples: (
  "names": [
```rastrum
#set names(show: full)
#part(violin, name: "Violin")[ c4 d e f | #break g1 |. ]
```
  ],
  "instruments": [
```rastrum
#set instruments(change-supplement: "Change to")
#part(flute)[ c'4 d e f | r1 | #instrument-change(piccolo) g'4 a b c |. ]
```
  ],
  "transposition": [
```rastrum
#set transposition(fewer-key-accidentals: false)
#key(b, major)
#part(clarinet)[ b4 cs ds e | fs1 |. ]
```
  ],
))
