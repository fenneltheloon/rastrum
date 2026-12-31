#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "All style settings")

Every setting, by what it is about. Each links to its entry, with its type, its
default and what it does. An entry also says its kind: layout, notation or
engraving (see #cross-link("/layout/style.typ", reference: <three-kinds-of-setting>)[the style system]).
Set them with `#set layout(…)`, `#set notation(…)` or `#set engraving(…)`
(`#set engraving(beams: (thickness: 0.6))`), the short form
`#set beams(thickness: 0.6)`, `--set beams.thickness=0.6`, or Typst's
`style:` argument. Lengths are in staff spaces unless
stated otherwise. To find a setting by name or by what it does, press #kbd[S]
and type.

#settings-list()
