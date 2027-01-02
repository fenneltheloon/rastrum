#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Clefs and ottavas")

Rastrum chooses each part's clefs, and adds octave lines, to fit the music. Write
`#clef` or `#ottava` where you want something else.

= Automatic clefs
<automatic-clefs>
Every instrument has its usual clef, and some have others that their players
read: a cellist the tenor and treble clefs, a bassoonist the tenor clef, a
pianist either clef on either staff. A part opens in the clef that suits its
music, and changes when a longer passage would need many ledger lines:

```rastrum
#part(cello)[ c4 e g b | e'8 f g a b a g f | a4 b a g | c,,,1 ]
```

The choice follows Gould (_Behind Bars_, pp. 7–8). A part stays in one clef as
long as it can: a few notes on ledger lines do not change it. A change goes
before a barline, or inside the bar where that is easier to read. There it comes
between beats, after rests or between slurred phrases, and never within a tie:

```rastrum
#part(cello)[ c16 d e f g a b c d e f g a b c d | e d c b a g f e d c b a g f e d | c1 ]
```

`#set clefs(changes: "barlines")` keeps the chosen clefs to the barlines:

```rastrum
#set clefs(changes: "barlines")
#part(cello)[ c16 d e f g a b c d e f g a b c d | e d c b a g f e d c b a g f e d | c1 ]
```

A clef the instrument's players do not
read is never used, so a trumpet stays in the treble clef and a tuba in the bass
clef. The #cross-link("/reference/instruments.typ")[instrument reference] lists
the clefs and octave lines of each instrument.

In a concert-pitch score (`#transpose(concert)`), low transposing wind
instruments, such as a bass clarinet, may also use the bass clef. Music with
#cross-link("/guide/parts.typ", reference: <music-without-a-part>)[no part] uses the treble and bass clefs.

= Writing clefs
<writing-clefs>
`#clef` sets the clef by hand. It holds until the next `#clef`; `#clef(auto)` has
the clef chosen again from there:

```rastrum
#part(cello)[ #clef(tenor) c4 d e f | #clef(treble) d e f g | #clef(auto) c,,2 e | g1 ]
```

Available clefs: `treble`, `bass`, `alto`, `tenor`, `soprano`, `mezzosoprano`,
`baritone`, `treble_8` (tenor voice, guitar), `treble^8`, `treble^15`,
`bass_8`, `bass^8`, `percussion`.

A clef change in the middle of a system is drawn smaller, before the barline or
note where it applies. That holds for every clef, including percussion and the
octave clefs, which have no smaller form in the music font and are scaled down. At a barline it sits in the space the bar before leaves
for it, clear of the barline. A change at the start of a system
is also shown at the end of the system before. Pitches are unaffected: a clef change is only in how notes are
written. Only a `#clef` at the very start of a staff counts for the octave of its
#cross-link("/guide/pitch.typ")[first note]. After a change inside a bar, an accidental is printed again for a note
altered before it.

= Ottava lines
<ottava-lines>
Passages too high or too low for ledger lines get an octave line, on instruments
that use them: flutes, bowed strings, guitars, tuned percussion, keyboards and
the harp. It comes only where no other clef would help, so a cello moves to
the treble clef first. A few isolated notes keep their ledger lines:

```rastrum
#part(violin)[ g'4 a b c | g'8 a b c d c b a | g4 a b g | g,,1 ]
```

To write one yourself, `#ottava(1)` starts an 8va line and `#ottava(0)` ends it.
`#ottava(-1)` gives an 8vb, and `#ottava(2)` and `#ottava(-2)` give 15ma and 15mb. Keep writing the
pitches you mean. Under the line they are drawn an octave lower (or higher):

```rastrum
#part(flute)[ g'4 a b c #ottava(1) | d e f g | a1 #ottava(0) | c,4 d e f ]
```

`before:`, `after:` and `along:` put text on the line, as on
#cross-link("/guide/dynamics.typ", reference: <text-on-a-hairpin>)[a hairpin]:

```rastrum
#part(flute)[ #ottava(1, along: "sempre", after: "loco") d''4 c b a | g a b c #ottava(0) | c,1 |. ]
```

As with clefs, a written `#ottava` holds: no more lines are added in that voice after
it, until `#ottava(auto)`. `#ottava(0)` at the start of a part keeps all its
notes in place.

A line that goes on in the next system runs to the last barline, and starts
again there with its label in brackets.

The labels (8va, 8vb, 15ma and 15mb) are glyphs of the
#cross-link("/layout/text.typ")[music font]. To set them as text, which show rules
can restyle, choose the text font:

```rastrum
#set ottava(label-font: "text")
#show ottava: set text(fill: blue)
#part(flute)[ #ottava(1) d''4 e f g | a1 #ottava(0) ]
```

= Settings
<clef-settings>
```typ
#set clefs(auto: false)          // each staff stays in its usual clef
#set clefs(octave-lines: false)  // no octave lines but those you write
#set clefs(ledger-lines: 4)      // read more ledger lines before changing
#set clefs(changes: "barlines")  // no clef changes inside a bar
#set clefs(octave-label-font: "text") // 8va in the text font
```

#settings-links("clefs")
