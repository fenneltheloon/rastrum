#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Tablature, tunings and capo")

Tab staves, the capo, and the tunings of fretted and bowed strings. The guide has
more in #cross-link("/guide/tablature.typ")[Fretted instruments and tablature] and
#cross-link("/guide/scordatura.typ")[String tunings and scordatura].

#topic-reference("playing/tablature", samples: (
  "tab": [
```rastrum
#set tab(show: both, rhythms: on)
#part(guitar)[ e4 g b g | c1 |. ]
```
  ],
  "scordatura": [
```rastrum
#set scordatura(notation: fingered, label: text)
#part(cello)[ #tuning(preset: bach-suite-5) g4 a bf c |. ]
```
  ],
  "capo": [
```rastrum
#set capo(notation: sounding)
#part(guitar)[ #capo(fret: 2) a4 b c d |. ]
```
  ],
))
