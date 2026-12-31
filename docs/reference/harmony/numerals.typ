#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Roman numerals")

Roman numeral analysis under or over a staff. The guide has more in
#cross-link("/guide/roman-numerals.typ")[Roman numerals].

#topic-reference("harmony/numerals", samples: (
  "numerals": [
```rastrum
#set numerals(place: above)
#part(piano)[ #numerals[ I s2 V7 s2 | I s1 ] <c e g>2 <b d f g> | <c e g>1 |. ]
```
  ],
))
