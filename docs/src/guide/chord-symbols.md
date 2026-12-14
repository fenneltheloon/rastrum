# Chord symbols

Chord symbols go in a `#chords[ … ]` block, the way dynamics between notes go
in a `#dynamics[ … ]` block. Each symbol is a quoted string written before the
spacer it belongs to, and the spacers keep time beside the music. In chord
symbols, `b` and `#` after a root become ♭ and ♯. Unlike note names, chord
symbols do not follow the key signature: `"F7"` is F7 in any key.

```rastrum
#key(f, major)
#time(4/4)
#part(voice, name: "")[
  #chords[ "F7" s1 | "Bb7" s1 | "F7" s1 | "Gm7" s2 "C7" s2 ]
  c8 a f ab~ ab2 | b8 ab f d f2 | c'8 a f ab~ ab2 | g4 b c b |
]
```

Because the symbols sit on spacers, a chord can change anywhere, even in the
middle of a held note, and the music itself needs no ties or splits for it.

A chords block holds spacers, bars and symbols. A note or rest in it is an
error ([E0117](../reference/diagnostics.md)), and so is a quoted string in
ordinary music: the error shows how to move it into a `#chords` block.

## On a staff

Written in music, a chords block is a line of the staff it is in. It starts
where it is written, so it can cover a few bars in the middle of the music.
Write it first to cover the whole staff, and in a part with several staves put
it inside the `#staff[ … ]` it belongs to:

```rastrum
#part(piano)[
  #staff[ #chords[ "C" s2 "Am" s2 | "Dm7" s2 "G7" s2 | "C" s1 ] e2 e | f d | e1 |. ]
  #staff[ c2 a | d g, | c1 |. ]
]
```

It can also be one of the voices of `#voices`, in a block of its own. Like a
dynamics line, it never counts as a voice for stems or rests:

```rastrum
#part(guitar)[ #voices[ e2 g | f1 ][ #chords[ "C" s2 "Em" s2 | "F" s1 ] ] |. ]
```

`place` chooses the side of the staff: `above`, `below`, or `auto` (the
default), which follows the `chords.place` setting (above, unless set to
`below`):

```rastrum
#part(cello)[ #chords(place: below)[ "C" s1 | "G7" s1 ] c1 | g |. ]
```

## For the whole score

A `#chords[ … ]` block at the top level, outside every part, is the score's
own chord line. It is written once, like `#global[ … ]`, and drawn like a
separate part that shows only the chord symbols: by default above the top
staff of each bracketed group of instruments, and above each part that is not
in a group:

```rastrum
#key(c, major)
#time(4/4)
#chords[ "C" s1 | "Am7" s2 "Dm7" s2 | "G7" s1 | "C" s1 ]
#part(flute)[ e2 g | a f | d1 | c1 |. ]
#part(oboe)[ c2 e | c a | b1 | c1 |. ]
#part(violin)[ g1 | a2 d | g,1 | e'1 |. ]
#part(cello)[ c1 | a2 d | g,1 | c1 |. ]
```

The setting `chords.system` chooses the staves:

| Value | The system-wide chord symbols go |
|---|---|
| `groups` | above the top staff of each bracketed group, and of each part outside a group (the default) |
| `top` | above the top staff of each system only |
| `parts` | above the top staff of every part |
| `none` | nowhere: the line is not drawn |

```rastrum
#set chords(system: top)
#key(c, major)
#time(4/4)
#chords[ "C" s1 | "G7" s1 | "C" s1 ]
#part(trumpet)[ e'1 | d | c |. ]
#part(trombone)[ c1 | b | c |. ]
#part(piano)[ #staff[ <c e g>1 | <b d f> | <c e g> |. ] #staff[ c1 | g, | c |. ] ]
```

When the staff that would show the symbols is hidden because it is empty, they
go on the highest staff of the group that is shown. In a part score the part's
own top staff shows them. The groups are the ones the brackets draw (see
`brackets.by-family`); with `#set brackets(show: off)` every part is its own group.

A system-wide chords block has no `place`. In a work with movements, write it
inside the movement it belongs to, as with `#global[ … ]`.

## In variables

A `#let` variable may hold chord symbols, to be used in a chords block:

```rastrum
#let changes = [ "F7" s1 | "Bb7" s1 | "F7" s1*2 | ]
#part(guitar)[ #chords[ #changes ] f1 | bb | f | f |. ]
```

## Style

| Setting | Effect |
|---|---|
| `chords.system` | staves that show the system-wide chord line (see above) |
| `chords.place` | side of the staff for a chords block in music: `above` or `below` |
| `chords.staff-distance` | minimum distance of chord symbols from the middle of the staff |
| `text.chord-size` | size of chord symbols |
| `text.chord-font` | font of chord symbols; empty uses `text.font` |

In Typst you can restyle them with
`styles: (chord: (font: "Inter", weight: "bold"))`.

Chord symbols leave a bar out of a multi-bar rest. Cues show the cued staff's
chord symbols at the cued notes when `cues.chord-symbols` is on.
