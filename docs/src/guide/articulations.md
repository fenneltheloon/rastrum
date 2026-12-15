# Articulations and ornaments

The four common articulations have one-character shorthands written directly
after the note (after any duration):

| Shorthand | Command | Mark |
|---|---|---|
| `*` | `staccato` | staccato |
| `_` | `tenuto` | tenuto |
| `>` | `accent` | accent |
| `^` | `marcato` | marcato |

```rastrum
#part(violin)[ c4* d_ e> f^ | g8*> a* b_ c* d2^ ]
```

Other marks are commands:

```rastrum
#part(violin)[ c4 staccatissimo d fermata e trill f turn | g mordent a prall b upbow c downbow | d harmonic e open f stopped g snap | a2 breath b caesura ]
```

A trill goes to the next note of the scale. To trill to another note, give the
upper note's accidental, which is printed above the sign:

```rastrum
#key(f, major)
#part(violin)[ c4 #trill(upper: sharp) d g4 #trill(upper: flat) a ]
```

See [Trills](../layout/accidentals.md#trills) for the style setting that also
shows key-signature intervals.

Articulations go on the notehead side, away from the stem. Fermatas, ornaments
and bowings go above the staff. Placement distances and glyph size are set by
the `articulations` style group:

```rastrum
#set articulations(scale: 1.5)
#part(violin)[ c4* d> e^ f fermata ]
```

See the [command reference](../reference/commands.md#articulations) for the full list.

Fingerings attach the same way as these marks; see [Fingering](fingering.md).
