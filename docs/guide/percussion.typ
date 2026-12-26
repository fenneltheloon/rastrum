#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Percussion")

= Drum kit
<drum-kit>
On a five-line percussion staff, instruments are written by name:

#table(
  columns: 4,
  table.header([Name], [Instrument], [Name], [Instrument]),
  [`bd`],
  [bass drum],
  [`ride`, `rb`],
  [ride cymbal, ride bell],
  [`sn`],
  [snare],
  [`cr`, `spl`, `ch`],
  [crash, splash, china],
  [`ss`],
  [side stick],
  [`tomh`, `tomm`],
  [high and mid tom],
  [`hh`, `hho`, `hhp`],
  [hi-hat closed, open, pedal],
  [`ft`, `ftl`],
  [floor toms],
  [`cb`, `tamb`, `cl`, `wb`],
  [cowbell, tambourine, claves, woodblock],
  [],
  [],
)

Each name sets the staff position and the notehead. Write hands and feet as two
voices:

```rastrum
#time(4/4)
#part(drums)[
  #voices[
    hh8 hh <hh sn> hh hh hh <hh sn> hh | cr8 hh <hh sn> hh <sn tomh>16 sn tomh tomm ft4
  ][
    bd4 r8 bd bd4 r | bd4 r bd2
  ]
]
```

= One- and two-line staves
<one--and-two-line-staves>
Instruments such as triangle, congas and tabla use one- or two-line
staves. Write `x` (or `tone`) for a stroke. On two-line staves, `hi`/`slap`
and `lo`/`bass` choose the line. Tabla bols (`dha`, `ge`, `na`, `tin`, `ka`, …)
map to the right line automatically:

```rastrum
#part(tabla)[ dha8 ge na tin na ka dha4 | dha8 ge na tin na ka dha4 ]
#part(triangle)[ x4 x8 x x4 r | x2 x ]
```

Sticking (`x8-R x-L`) and mallet numbers attach to notes like fingerings; see #cross-link("/guide/fingering.typ", reference: <woodwinds-harp-and-percussion>)[Fingering].

= Several instruments
<several-instruments>
A percussionist who moves between instruments, such as triangle and
glockenspiel, changes with `#instrument-change(…)`. Each kind of staff they need is
a staff of its own, or the one staff changes: see
#cross-link("/guide/doublings.typ", reference: <percussionists>)[Players and doublings].
