#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "All text elements")

The texts that #cross-link("/layout/rules.typ")[set and show rules] name. Each links to
its entry, with its settings, its fields and the rule it starts with.

`#set text(…)` takes Typst's `text()` arguments. Every other element takes the
settings listed in its entry; its text is styled with a show-set rule,
`#show element: set text(…)`, as in Typst. `#show element.where(field: value): …`
selects by the fields listed, and by `text`, what the text says.

#elements-list()

= Engraved elements
<engraved-elements>
What is drawn and has no text takes the settings of its style group:
#engraved-elements().

= Pages and header fields
<pages-and-header-fields>
#cross-link("/reference/layout/page.typ")[`page`] takes `paper`, `width`, `height`,
`flipped`, `margin`, `numbering` and the `page` style settings. `info` takes the
header fields: #info-fields().
