#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Ossia staves")

An #emph[ossia] ("or") is an alternative to a passage: an easier version of a
difficult bar, another reading from a different source, or the sounding
pitches of harmonics. Write it with `#ossia[ … ]` where it starts; the part's
own music goes on after it as written:

#example(width: 170mm, ```rastrum
#meter(4/4)
#key(d, major)
#part(violin, name: "Violin")[
  d4-mf e f g | a2 a | #ossia[ a4 b c d | e2 d ] b8 c d e f e d c | b2 a |
  g4 f e d | e4 f #ossia(label: "easier")[ g4 a ] g8 a b c | d1 |.
]
```)

As Gould sets out (#emph[Behind Bars], "The ossia" and "Cue stave"):

- the ossia goes on a cue-sized staff (`ossia.size`, three quarters of a
  normal staff), above the part's staff, for as long as it lasts: it can
  start and end anywhere in a bar, and its staff lines are drawn only there;
- it is labelled #emph[ossia] (`ossia.label`, or `label:` on one ossia);
- at the start of a system it is joined to the part's staff by a solid
  barline; elsewhere each barline of the ossia is joined to the part's staff by
  a dotted line (`ossia.barlines`). Where an ossia starts at a barline, only the
  dotted line between the staves is drawn there, and an ossia starting
  partway through a bar is not joined at its start at all;
- where it starts partway through a system it shows its clef (and, at a
  barline, its key signature), with room made for them (`ossia.clef`).

Systems without an ossia leave its staff out, so the space it takes is only
where it is needed. The ossia's notes are entered like any other music in the
part: relative to the note before it, at concert pitch in a score at concert
pitch, and transposed with the part. Write the dynamics, articulations and
other marks the player needs in the ossia as well, as Gould advises, so that
the alternative is complete.

= Options
<options>
`place: below` puts the staff below the part's (`ossia.place` for every
ossia). `clef:` gives it a clef of its own, for example treble-clef sounding
pitches above a cello:

#example(width: 170mm, ```rastrum
#meter(3/4)
#part(cello)[
  c4 d e | #ossia(clef: treble, label: "sounding")[ g''2. | e ] c2. | g | c,2. |.
]
```)

#settings-links("ossia")

An ossia is part of its part, so it appears in the full score and in the part
score. For an alternative that replaces a missing instrument, use a
#cross-link("/guide/cues.typ")[cue] instead.
