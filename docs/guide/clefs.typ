#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Clefs and ottavas")

Every instrument has a default clef. Change it with `#clef`:

```rastrum
#part(cello)[ c4 d e f | #clef(tenor) g a b c | #clef(treble) d e f g | #clef(bass) c,,1 ]
```

Available clefs: `treble`, `bass`, `alto`, `tenor`, `soprano`, `mezzosoprano`,
`baritone`, `treble_8` (tenor voice, guitar), `treble^8`, `treble^15`,
`bass_8`, `bass^8`, `percussion`.

A clef change in the middle of a system is drawn smaller, before the barline or
note where it applies. That holds for every clef, including percussion and the
octave clefs, which have no smaller form in the music font and are scaled down. At a barline it sits in the space the bar before leaves
for it, clear of the barline. Pitches are unaffected: clefs change only how notes are
written.

= Ottava lines
<ottava-lines>
`#ottava(1)` starts an 8va line and `#ottava(0)` ends it. `#ottava(-1)` gives an
8vb, and `#ottava(2)` and `#ottava(-2)` give 15ma and 15mb. Keep writing the
pitches you mean. Under the line they are drawn an octave lower (or higher):

```rastrum
#part(flute)[ g'4 a b c #ottava(1) | d e f g | a1 #ottava(0) | c,4 d e f ]
```
