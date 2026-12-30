#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Style settings")

Every setting, generated from the engraver's source, by kind: layout,
notation and engraving (see #cross-link("/layout/style.typ", reference: <three-kinds-of-setting>)[the style system]).
Set them with `#set layout(…)`, `#set notation(…)` or `#set engraving(…)`
(`#set engraving(beams: (thickness: 0.6))`), the short form
`#set beams(thickness: 0.6)`, `--set beams.thickness=0.6`, or Typst's
`style:` argument. Lengths are in staff spaces unless
stated otherwise. In each kind, the groups that are changed most come first.

#style-reference()
