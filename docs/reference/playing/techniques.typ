#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Playing techniques")

Slides, bends, harmonics, bowings, palm muting and other techniques. The guide has more in
#cross-link("/guide/tablature.typ")[Fretted instruments and tablature]
and #cross-link("/guide/articulations.typ")[Articulations and ornaments].

#topic-reference("playing/techniques", samples: (
  "techniques": [
```rastrum
#set techniques(slide-style: wavy)
#part(violin)[ c'2 #slide g' | c,1 |. ]
```
  ],
))
