// Embedding Rastrum scores in an ordinary Typst document.
// Compile with `typst compile --root ../.. article.typ` (package via relative import)
// or `rastrum compile article.typ` (package bundled as @local/rastrum:0.1.0).
#import "/typst/rastrum/lib.typ": score, rastrum-blocks, engrave

#set page(paper: "a4", margin: 15mm)
#set text(font: "Libertinus Serif", size: 10pt)
#show: rastrum-blocks

= The Dorian Mode

The Dorian mode is a minor scale with a raised sixth. Here it is on D,
engraved inline from a raw block:

```rastrum
#time(4/4)
#part(<flute>)[ d4 e f g | a b c d | (d c b a) | g f e d |. ]
```

Score text is set by Typst in Noto Serif by default; pass `font:` (or the
`text.font` style setting) to match your document:

#score(staff-space: 1.5mm, font: "Libertinus Serif", ```rastrum
#key(d, dorian)
#time(3/4)
#part(<soprano>)[
  d4 e f | g2 a4 | b2. |.
  #lyrics[ Ky- ri- e | e- lei- | son. ]
]
```)

#let data = engrave("#part(<violin>)[ c4 d e f | g1 ]", width: 60.0)
The engraver can also be queried directly: that phrase needs
#data.systems.len() system and spans measures #data.systems.first().measures.at(0)–#data.systems.first().measures.at(1).
