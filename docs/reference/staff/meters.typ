#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Keys and meters")

Key and time signatures, pickups, polymeter and free meter. The guide has more in
#cross-link("/guide/keys-and-meters.typ")[Keys, meters and polymeter]
and #cross-link("/guide/free-meter.typ")[Irregular bars, free meter and cadenzas].

#topic-reference("staff/meters", samples: (
  "polymeter": [
```rastrum
#set polymeter(align: beats)
#part(flute)[ #meter(3/4) c'4 d e | f2. |. ]
#part(clarinet)[ #meter(9/8) c8 d e f g a b c d | e4. d c |. ]
```
  ],
  "free-meter": [
```rastrum
#set free-meter(signature: always)
#part(flute)[ #meter(none) c4 d e f g a b c2 |. ]
```
  ],
))
