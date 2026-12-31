#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Dynamics and pedal")

Dynamics, hairpins, cresc. and dim. in words, and the piano's pedal. The guide has more in
#cross-link("/guide/dynamics.typ")[Dynamics and hairpins].

#topic-reference("marks/dynamics", samples: (
  "dynamics": [
```rastrum
#set dynamics(hairpin-opening: 1.8)
#part(violin)[ c'4-p< d e f | g1-f |. ]
```
  ],
  "cresc": [
```rastrum
#set cresc(cresc-text: "crescendo", poco: middle)
#part(violin)[ c'4-p #cresc d e f | g a b c | c1-f |. ]
```
  ],
))
