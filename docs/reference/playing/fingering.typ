#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Fingering and hands")

Fingers, woodwind diagrams, strings, positions, barrés and which hand plays. The guide has more in
#cross-link("/guide/fingering.typ")[Fingering].

#topic-reference("playing/fingering", samples: (
  "fingering": [
```rastrum
#set fingering(size: 1.6)
#part(piano)[ c4-1 d-2 e-3 f-1 | g1-2 |. ]
```
  ],
  "fingering-diagram": [
```rastrum
#set fingering-diagram(direction: horizontal)
#part(oboe)[ c2-#fingering-diagram f-#fingering-diagram("I 123 | 1-3 Eb") |. ]
```
  ],
  "string-number": [
```rastrum
#set string-number(style: roman)
#part(guitar)[ e4v2 g bv3 c |. ]
```
  ],
  "position": [
```rastrum
#set position(style: ordinal)
#part(violin)[ #position(3) d'4 e f g |. ]
```
  ],
  "extension": [
```rastrum
#set extension(style: x)
#part(double-bass)[ #extension(auto) g,4 a r2 | d,2 e |. ]
```
  ],
  "barre": [
```rastrum
#set barre(label: "B", line: solid)
#part(guitar)[ #barre(5)[ a,4 c e a ] |. ]
```
  ],
  "hand": [
```rastrum
#set hand(labels: italian)
#part(piano)[ c4 rh d e lh f |. ]
```
  ],
))
