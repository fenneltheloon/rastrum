# Dynamics and hairpins

## Dynamics

A dynamic is written after the note it belongs to, as a word of its own,
without `#`:

```rastrum
#part(<violin>)[ c4 pp d p e mp f mf | g #f a ff b fff c sfz | d fp e sf f rfz g n ]
```

Any combination from `pppppp` to `ffffff` works, as do `sf`, `sfz`, `sffz`,
`sfp`, `sfpp`, `fp`, `fz`, `rf`, `rfz`, `sfzp`, `pf` and `n` (niente).

Forte alone is the one exception: a lone `f` is the note F, so forte is written
`#f`. Every dynamic may also be written with `#` (`#p`, `#mf`).

Dynamics go on a line below the staff, aligned to the notehead and kept clear
of low notes. On vocal staves they go above, out of the way of the lyrics; turn
this off with `dynamics.vocal-above: false`.

## Hairpins

`<` starts a crescendo and `>` a diminuendo, at the preceding note. The
hairpin ends at the next dynamic, at `!`, or where the next hairpin starts:

```rastrum
#part(<violin>)[ c4 p < d e f | g1 #f | g4 > f e d | c1 ! ]
```

`#cresc` and `#dim` are spelled-out names for `<` and `>`, and `#<`, `#>`
and `#!` work too.

A dynamic and a hairpin on the same note can be written as one word.
`p<` is `p <` and `mf>` is `mf >`: the hairpin starts on the dynamic.
`!f` is `! #f`: the open hairpin ends on the dynamic, at the same point.
(`#f!` is an error: it would put the dynamic before the hairpin's end.) Every
dynamic works, forte included (`!f`, `#f<`), and a name can follow (`p<@a`,
`!f@a`):

```rastrum
#part(<violin>)[ c4 p< d e f | g2 !f > e4 d | c d e f | g1 !pp ]
```

Dynamics and hairpins are always separated from their note by a space: `f>` is
f with an accent and `f#!` a forced f♯, while `f >` puts a diminuendo on f and
`f# >` on f♯.

When one hairpin ends on the note where the next begins, a small gap separates
them. They never touch. Set its size with `dynamics.hairpin-gap`:

```rastrum
#part(<violin>)[ c2 < d | e2 > d | c1 ! ]
```

Hairpins that cross a system break are drawn open at the break, so the reader
can see they continue.

## Overlapping hairpins

Give a hairpin a name with `@name` to let it overlap others. Named hairpins end
with `!@name`, or when another hairpin with the same name starts. Overlapping
hairpins are stacked in lanes:

```rastrum
#part(<violin>)[ c4 <@long d e <@short f | g a !@short b c !@long ]
```

## Style settings

| Setting | Effect |
|---|---|
| `dynamics.scale` | glyph size |
| `dynamics.staff-distance` | distance of the dynamics line below the staff |
| `dynamics.note-clearance` | minimum distance from low notes |
| `dynamics.hairpin-opening` | height of the open end |
| `dynamics.hairpin-thickness` | line thickness |
| `dynamics.hairpin-gap` | gap between meeting hairpins, and between a hairpin and a dynamic |
| `dynamics.hairpin-lane-gap` | distance between stacked hairpins |

```rastrum
#style[ dynamics: (scale: 1.3, hairpin-opening: 1.6) ]
#part(<violin>)[ c2 p < d | e1 #f ]
```
