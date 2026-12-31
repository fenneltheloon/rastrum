#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Notes, noteheads and stems")

The look of one note, or of all: size, shape, colour, stem and dots. The guide has more in
#cross-link("/guide/noteheads.typ")[Noteheads, shape notes and colour]
and #cross-link("/guide/adjusting.typ")[Adjusting one object].

#topic-reference("notes/notes", samples: (
  "notes": [
```rastrum
#set notes(notehead-scale: 1.2)
#part(flute)[ c4 d e8 f g a |. ]
```
  ],
  "noteheads": [
```rastrum
#set noteheads(shape-notes: four)
#part(voice)[ c4 d e f | g a b c |. ]
```
  ],
))
