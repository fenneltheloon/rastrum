#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Beaming")

= Automatic beaming
<automatic-beaming>
Eighth notes and shorter are beamed automatically by beat:

#table(
  columns: 2,
  table.header([Meter], [Default grouping]),
  [2/4, 3/4, 4/4],
  [by quarter note. In 4/4, eighths are beamed in half bars, and sixteenths by beat],
  [2/2, 3/2],
  [by half note],
  [6/8, 9/8, 12/8],
  [by dotted quarter],
  [5/8, 7/8, …],
  [2s and 3s, or as written: `#time(2+2+3/8)`],
)

```rastrum
#time(4/4)
#part(flute)[ c8 d e f g a b c | c16 b a g f e d c c8 d e f ]
```

```rastrum
#time(6/8)
#part(flute)[ c8 d e f g a | b4 c8 d4. ]
```

```rastrum
#time(2+2+3/8)
#part(flute)[ c8 d e f g a b | c b a g f e d ]
```

Rests end a beam unless `beams.beam-over-rests` is on. Each tuplet gets its own
beam unless `beams.join-tuplets` is on (see #cross-link("/guide/tuplets.typ")[Tuplets]).

= Manual beams
<manual-beams>
Square brackets beam exactly the notes you choose, overriding the automatic
groups. `[` goes after the first note and `]` after the last:

```rastrum
#time(4/4)
#part(flute)[ c8[ d e f] g[ a b c] | c8[ d e] f g4 a ]
```

= Breaking and switching off beams
<breaking-and-switching-off-beams>
`nobeam` keeps a note out of automatic beams. `#autobeam(off)` switches
automatic beaming off for a voice, so only `[ ]` beams are drawn (common in
vocal music). `#autobeam(on)` switches it back on.

```rastrum
#part(flute)[ c8 d nobeam e f g a b c | #autobeam(off) c8 d e f [g a b c] ]
```

= Custom beat groups
<custom-beat-groups>
`#beamgroups` sets the grouping for the rest of the voice, in units of the time
signature's denominator. `#beamgroups(default)` restores the meter's grouping.

```rastrum
#time(8/8)
#part(flute)[ #beamgroups(3+3+2) c8 d e f g a b c | #beamgroups(default) c d e f g a b c ]
```

= Style settings
<style-settings>
#table(
  columns: 2,
  table.header([Setting], [Effect]),
  [`beams.auto`],
  [automatic beaming on or off for the whole score],
  [`beams.thickness`, `beams.spacing`],
  [beam and gap thickness],
  [`beams.max-slope`],
  [the steepest a beam may slant],
  [`beams.min-stem`],
  [the shortest stem allowed under a beam],
  [`beams.join-tuplets`],
  [let one beam run across several tuplets],
  [`beams.sixteenths-by-beat`],
  [split sixteenth beams at each beat in 4/4 and 2/2],
  [`beams.grace-beams`],
  [beam consecutive grace notes],
  [`beams.beam-over-rests`],
  [continue beams across rests],
)
