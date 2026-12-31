#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Instruments")

Every built-in instrument, family by family, the most used first. Each links to
its entry. Use the id (or one of its other ids) as the label of `#part`. Transpositions are from written to sounding
pitch: a clarinet in B♭ sounds a major second lower than written (− M2).

"Clefs" lists the usual clef of each staff, then the other clefs its players
read. "Octave lines" are those they are used to. Rastrum
#cross-link("/guide/clefs.typ", reference: <automatic-clefs>)[chooses among these] to fit the music.

#instruments-list()
