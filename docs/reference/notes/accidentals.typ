#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Accidentals")

How long an accidental lasts, and which cautionary ones are printed. The guide has more in
#cross-link("/layout/accidentals.typ")[Accidentals and cautionaries]
and #cross-link("/guide/pitch.typ")[Pitch, octaves and accidentals].

#topic-reference("notes/accidentals", samples: (
  "accidentals": [
```rastrum
#set accidentals(scope: instrument)
#part(piano)[ #staff[ cs'4 d e f | g1 |. ] #staff[ r2 c4 cs | c1 |. ] ]
```
  ],
  "cautionary": [
```rastrum
#set cautionary(next-bar: parentheses)
#part(violin)[ cs'4 d e f | c1 |. ]
```
  ],
  "modernist": [
```rastrum
#set accidentals(duration: modernist)
#part(violin)[ cs'4 cs d c | gs1 |. ]
```
  ],
  "second-viennese": [
```rastrum
#set accidentals(duration: second-viennese)
#part(violin)[ cs'4 d ef g |. ]
```
  ],
))
