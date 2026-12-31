#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Paper sizes")

Names accepted by `page.size` and `--paper` (in portrait orientation). Common
aliases: `letter`, `legal`, `tabloid`/`ledger`, `executive`, `b4`, `b5`, `9x12`
(concert) and `9.5x12.5` (part), plus the tablet aliases `ipad-air` (`ipad`),
`ipad-air-13` and `ipad-pro-12.9` (`ipad-pro-13`), `remarkable-2` and
`remarkable-paper-pro`. Custom sizes are written `width x height`, for
example `230mm x 305mm` or `9in x 12in`, and `auto`, the default, fits the page to the music,
with #cross-link("/layout/pages.typ", reference: <margins>)[narrow margins].

#papers-reference()

The tablet sizes (`ipad`, `galaxy-tab-s`, `surface-pro`, `remarkable`,
`kindle-scribe` and their variants) are the screen's visible area at its
true size (its pixels divided by its pixels per inch), in portrait. A PDF on
one of these fills the screen edge to edge in a reader such as forScore, and
staves come out at the size they would be on paper. Sizes in a family barely
change between generations, so `ipad-pro-13` suits any 13-inch or 12.9-inch
iPad Pro or iPad Air, and `galaxy-tab-s` any 11-inch Galaxy Tab S.
