# Condensed scores

In a condensed score, players of the same instrument share a staff (*Flute 1.2*,
*Horn 1.3*), and staves with nothing to play in a system are left out. This is
the standard format for large ensemble scores and conductor's scores. Turn it on
with `condense.enabled: true`, or `--condensed` on the command line.

```rastrum,width=170mm
#style[ condense.enabled: true ]
#key(f, major)
#time(4/4)
#part(<flute1>, name: "Flute 1")[ c'4 #mf d e f | g2 g | a4 g f e | f1 | c4 d e f | g1 ]
#part(<flute2>, name: "Flute 2")[ a4 #mf bb c d | e2 e | f4 e d c | c1 | R*2 ]
#part(<clarinet1>, name: "Clarinet 1")[ f2 #p g | a1 | bb2 a | g1 | c,4 d e f | g1 ]
#part(<clarinet2>, name: "Clarinet 2")[ f2 #p g | a1 | bb2 a | g1 | a4 bb c b | c1 ]
#part(<violin>)[ f4 g a bb | c1 | c4 bb a g | a1 | R*2 ]
```

## How lines are combined

For each bar, Rastrum compares the players' music and chooses the notation that
conventional practice uses:

| Situation | Result |
|---|---|
| identical music | one line, marked **a2** (`condense.unison-label`) |
| only one player has notes | that player's line, marked **1.** or **2.** |
| same rhythm, different notes | chords on one stem (when `condense.chords` is on) |
| different rhythms | two voices: player 1 stems up, player 2 stems down |
| nobody plays | a rest |

A label is printed only when the arrangement changes. When both players return
after a solo, the label is **1.2.**. Dynamics, articulations, slurs and hairpins
are kept.

## Which parts are combined

By default, consecutive parts with the same instrument are paired: two flutes,
two oboes, four horns (as 1.2 and 3.4), and so on, up to
`condense.max-players` per staff. Families in `condense.exclude-families`,
by default strings, voices, keyboards and percussion, are never condensed
automatically. Divisi strings and choirs are usually notated differently.

```text
#style[
  condense.enabled: true
  condense.horn-pairing: "1.3,2.4"                          // high and low horns
  condense.groups: [["Trumpet 1", "Trumpet 2", "Trumpet 3"]]  // explicit groups
  condense.max-players: 3
]
```

Explicit `groups` name parts by instrument id, name or index. Parts in a group
must be next to each other in the score.

## Hiding empty staves

With condensing on, a staff whose instruments rest for a whole system is hidden
(`condense.hide-empty-staves`). The first system always shows every staff
unless `staves.hide-empty-first-system` is on. Hiding can also be used without
condensing: `staves.hide-empty: true`.

## All settings

{{#rastrum style-reference condense}}
