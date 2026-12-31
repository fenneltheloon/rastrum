#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Organ")

Registration, manuals, stops, drawbars and stop jambs. The guide has more in
#cross-link("/guide/harp-and-organ.typ")[Harp and organ].

#topic-reference("playing/organ", samples: (
  "registration": [
```rastrum
#set registration(enclosure: box)
#part(organ)[ #registration(sw: "Oboe 8'", gt: "Principal 8'") c'4 d e f |. ]
```
  ],
  "drawbars": [
```rastrum
#set drawbars(shading: false)
#part(drawbar-organ)[ #drawbars("88 8000 000") c'4 d e f |. ]
```
  ],
  "stop-jamb": [
```rastrum
#set stop-jamb(rows: 4, scale: 0.8)
#part(organ)[ #stop-jamb(sw: "+Gedackt 8', Oboe 8'", gt: "+Principal 8', Mixture IV") c'4 d e f |. ]
```
  ],
))
