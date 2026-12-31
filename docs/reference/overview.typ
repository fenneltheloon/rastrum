#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Overview")

The reference has a page for each topic. A page holds the commands of its
topic, then the settings of its set rules, then its text elements, and each has
an entry of its own with its type, its default and what it does. The guide
explains the same things in the order you need them.

To look something up, press #kbd[S] and type its name, or a word of what it does:
`max-slope`, `fermata`, `alto flute`, `E0006`. Matches in the reference come before
the pages of the book.

There are also lists of everything:
#cross-link("/reference/commands.typ")[commands],
#cross-link("/reference/style.typ")[style settings],
#cross-link("/reference/elements.typ")[text elements],
#cross-link("/reference/instruments.typ")[instruments],
#cross-link("/reference/papers.typ")[paper sizes] and
#cross-link("/reference/diagnostics.typ")[diagnostics]. The
#cross-link("/reference/syntax.typ")[syntax summary] has the shorthands on one page.

= Topics
<topics>
#topics-reference()
