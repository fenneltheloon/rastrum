#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Lyrics")

Lyrics go in a `#lyrics[ … ]` block inside the part, after the music. Write
the words split into syllables, and end each syllable that continues its word
with `-`. Rastrum puts one syllable under each note, in order:

```rastrum
#key(g, major)
#part(soprano)[
  g2 g4 f | e2 d | g a | b1 |
  #lyrics[ All peo- ple | that on | earth do | dwell ]
]
```

Each syllable is centred under its note, and a hyphen is drawn between the
syllables of a word. The `|` are ignored: use them to keep your place against the bars of the music.

#table(
  columns: 2,
  table.header([Write], [Meaning]),
  [`syl-`],
  [the syllable continues the word: a hyphen is drawn to the next syllable],
  [`-` or `--`],
  [a separate hyphen: adds a hyphen to the previous syllable],
  [`_`],
  [skip a note: it gets no syllable, and a word before it is extended over it],
  [`two~words`],
  [two words on one note (an elision), joined by an undertie],
  [`"two words"`],
  [several words on one note, as written],
  [`|`],
  [ignored; use it to keep your place],
)

= Melismas, slurs and ties
<melismas-slurs-and-ties>
A syllable sung over several notes is a #strong[melisma]. Slur the notes: every
note under a slur after its first takes no syllable. Notes continued by a tie
take none either. A word that ends on a melisma gets an #strong[extender] line
under the rest of its notes, and a syllable in the middle of a word keeps its
hyphen, drawn after the last note of the melisma. A syllable that starts a
melisma lines up with the left of its note instead of being centred
(`lyrics.melisma-left`):

```rastrum
#meter(3/4)
#part(soprano)[
  g4 a8( b c4) | b2 a4 | g4( a b) | c2.~ | c2 r4 |
  #lyrics[ Sing, ye | bright stars, | A- | men ]
]
```

Punctuation does not count for the centring: `Sing,` sits where `Sing` would,
with the comma hanging to the right. `ye` is sung on a slurred group of three notes and gets an extender,
`A-` is a melisma in the middle of a word and keeps its hyphen, and `men` is
held over the tie, so its extender runs to the end of the tied note.

Without slurs, `_` gives a note no syllable, so that the syllable before it
carries on:

```rastrum
#meter(3/4)
#part(soprano)[
  c4 d e | f2 e4 | d2. |
  #lyrics[ Ah, _ _ | the snow | falls ]
]
```

= Hyphens
<hyphens>
The notes are spaced so that every hyphen fits between its syllables with some
room on each side, also when the word goes on after a barline:

```rastrum
#meter(2/4)
#part(soprano)[
  g'16 a b a g a b c | b8 a16 g a4 |
  #lyrics[ in- de- scrib- a- ble, ev- er- last- | ing ech- o- ing ]
]
```

`lyrics.hyphen-width` sets the length of the hyphens and `lyrics.hyphen-gap`
the room on each side. When a system is too full for all of that, as when one
long bar has to be squeezed onto a line, the room closes up first and then the
hyphen gets shorter, to no less than half its length. A hyphen that would still touch its
syllables is left out.

= Verses
<verses>
Each `#lyrics` block is one verse, set on a line of its own below the one
before. Give a verse a number or other label with `verse:`; it is printed
before the verse's first syllable:

```rastrum
#key(g, major)
#part(soprano)[
  g2 g4 f | e2 d | g a | b1 |
  b2 b4 b | a2 g | c b | a1 |
  #lyrics(verse: "1.")[ All peo- ple | that on | earth do | dwell,
                        Sing to the | Lord with | cheer- ful | voice; ]
  #lyrics(verse: "2.")[ Him serve with | mirth, his | praise forth | tell,
                        Come ye be- | fore him | and re- | joice. ]
]
```

To style one verse, select it by its number:
`#show lyrics.where(verse: 2): set text(style: "italic")` (see
#cross-link("/layout/rules.typ", reference: <selecting-by-field>)[selecting by field]).

When two syllables share a note (an #strong[elision]), join them with `~`: they
are drawn with an undertie between them and count as one syllable:

```rastrum
#part(soprano)[ c4 d e f | g1 | #lyrics[ Mer- cy~and grace a- | bound ] ]
```

A verse that starts later than the music skips the first notes with `_`. One
that ends before the music leaves the notes after it alone: a last word that is
held over more notes has a `_` for each. A verse with more syllables than the notes that can take them warns
(#cross-link("/reference/diagnostics/warnings.typ", reference: <w0018>)[W0018]) and leaves the rest out: look for a
missing hyphen, a slur that swallows notes, or a tie.

= Lyrics in their own file
<lyrics-in-their-own-file>
Lyrics can live in their own file. See #cross-link("/guide/multi-file.typ")[Multi-file projects]:

```text
#lyrics[#include "lyrics/verse2.txt"]
```

= Style
<style>
One syllable can have a colour, size or place of its own, `#lyric(color: red)[Glo-]`:
see #cross-link("/guide/adjusting.typ", reference: <lyrics-and-chord-symbols>)[Adjusting one object].

Lyric size and font are `text.lyric-size` and `text.lyric-font` (see
#cross-link("/layout/text.typ")[Text and fonts]); `#show lyrics: set text(…)` restyles
them. Placement is set by the `lyrics` style group:

#settings-links("lyrics")
