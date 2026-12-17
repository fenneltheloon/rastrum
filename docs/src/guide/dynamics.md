# Dynamics and hairpins

## Dynamics

A dynamic is attached to the note it belongs to with `-`:

```rastrum
#part(violin)[ c4-pp d-p e-mp f-mf | g-f a-ff b-fff c-sfz | d-fp e-sf f-rfz g-n ]
```

Any combination from `pppppp` to `ffffff` works, as do `sf`, `sfz`, `sffz`,
`sfp`, `sfpp`, `fp`, `fz`, `rf`, `rfz`, `sfzp`, `pf` and `n` (niente).
Their letters join as engravers set them, so the crossbars of `ff` and `fff`
meet (see [the music font](../layout/text.md#the-music-font)).

The `-` tells a dynamic apart from a note, so `c4-f` is forte on c while
`c4 f` is two notes. The command form `#p` also works, after a space.

Dynamics go on a line below the staff, aligned to the notehead and kept clear
of low notes. On vocal staves they go above, out of the way of the lyrics; turn
this off with `#set dynamics(vocal-above: false)`.

## Hairpins

`-<` starts a crescendo and `->` a diminuendo at the note they are attached to.
The hairpin ends at the next dynamic, at `-!`, or where the next hairpin starts:

```rastrum
#part(violin)[ c4-p-< d e f | g1-f | g4-> f e d | c1-! ]
```

`#cresc` and `#dim` are spelled-out names for `-<` and `->`, and `#<`, `#>`
and `#!` work too. Several marks can follow one note: `c4-f-<`.

A dynamic and a hairpin on the same note can be written as one mark.
`-p<` is `-p-<` and `-mf>` is `-mf->`: the hairpin starts on the dynamic.
`-!f` is `-!-f`: the open hairpin ends on the dynamic, at the same point.
(`#f!` is an error: it would put the dynamic before the hairpin's end.) Every
dynamic works, and a name can follow (`-p<@a`, `-!f@a`):

```rastrum
#part(violin)[ c4-p< d e f | g2-!f-> e4 d | c d e f | g1-!pp ]
```

The `-` keeps them apart from the articulation shorthands: `f>` is f with an
accent and `f#!` a forced f♯, while `f->` puts a diminuendo on f and `f#->`
on f♯.

When one hairpin ends on the note where the next begins, a small gap separates
them. They never touch. Set its size with `dynamics.hairpin-gap`:

```rastrum
#part(violin)[ c2-< d | e2-> d | c1-! ]
```

Hairpins that cross a system break are drawn open at the break, so the reader
can see they continue.

A gradual change written out in words, *cresc. - - -*, is a
[line](lines.md) with text: `#line(dashed, text: "cresc.")[ … ]`.

## Overlapping hairpins

Give a hairpin a name with `@name` to let it overlap others. Named hairpins end
with `-!@name`, or when another hairpin with the same name starts. Overlapping
hairpins are stacked in lanes:

```rastrum
#part(violin)[ c4-<@long d e-<@short f | g a-!@short b c-!@long ]
```

## Marks between notes

Sometimes a dynamic or hairpin belongs to a beat where no note starts, such as
a crescendo that begins halfway through a whole note. Write those marks on a
dynamics line: `#dynamics[ … ]` holds spacers that keep time beside the
staff's notes, and the marks attach to the spacers like they attach to notes:

```rastrum
#part(violin)[ #dynamics[ s2 s2-< | s1-f ] c1 | d1 |. ]
```

A dynamics line starts where it is written, so it can cover just a bar or two
in the middle of the music. Here it starts after the half note, and its
crescendo begins on beat 4:

```rastrum
#part(violin)[ c4 d e f | g2 #dynamics[ s4 s4-< | s1-f ] a2 | b1 | c1 |. ]
```

To cover the whole staff, write it first. In a part with several staves, put
it inside the `#staff[ … ]` it belongs to:

```rastrum
#part(piano)[
  #staff[ c2 e | g1 ]
  #staff[ #dynamics[ s2-p s2-< | s1-mf ] c1 | c ]
]
```

A dynamics line can also be one of the voices of `#voices`, in a block of its
own. It is still a dynamics line, so it doesn't count as a voice for stems:

```rastrum
#part(violin)[ #voices[ c1 | d1 ][ #dynamics(place: above)[ s2 s2-< | s1-f ] ] | e1 |. ]
```

`place` chooses the side of the staff: `above`, `below`, or `auto` (the
default), which puts the marks where the staff's dynamics go:

```rastrum
#part(violin)[ #dynamics(place: above)[ s2 s2-< | s1-f ] c1 | d1 |. ]
```

Chord symbols have a line of their own that works the same way:
`#chords[ F7 s2 Bb7 s2 ]` (see [Chord symbols](chord-symbols.md)).

Since a dynamics line holds only spacers, the `s` can be left out: `#dynamics[
2-p 2-< | 1-f ]` is the same line, and `S` or `*n` passes over whole bars
(`#dynamics[ *4 | 2 2-< | 1-f ]`). A dynamic or hairpin can also stand on its
own, without `-`: then it goes where it is written, after the spacer before it.
`#dynamics[ p *4 < 2 2 | f ]` is *p* at the start, a crescendo through
bar 5, and *f* at bar 6. With `-` it goes at the start of its spacer:
`*4-f` is *f* on the first of the four bars. See [Spacers](notes.md#spacers).

A dynamics line never changes stems or rests. It holds only spacers, bars and
marks: a note or rest in it is an error. A hairpin in it needs its end in the
same line, a dynamic or `-!`.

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
#set dynamics(scale: 1.3, hairpin-opening: 1.6)
#part(violin)[ c2-p-< d | e1-f ]
```
