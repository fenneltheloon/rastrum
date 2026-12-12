# Cues

A cue shows a player what another part plays while they rest, in small notes
over their own rests. In Rastrum a cue is not a copy: it names the part, and the
notes are read from that part each time the score is engraved. Change the oboe
part and every oboe cue changes with it.

```rastrum,part=horn
#key(f, major)
#time(4/4)
part <oboe> { f4#p( g a bb) | c2.#< bb8 a | g1#f | R | f1 |. }
part <horn> "Horn in F" { R | R | #cue(part: oboe)[R] | R | c1 |. }
```

The brackets hold the horn's own music for the span the cue covers, usually
rests. Their length sets the cue's length. Over them, the notes the oboe plays
in the same bars are drawn small with stems up, labelled with the oboe's short
name, and the horn's rests move down out of the way. The music above is the
horn's part score; in the full score the cue is left out.

- `part:` takes the cued part's [label](parts.md#labels). A misspelt label is an
  error that suggests the right one, and a part cannot cue itself.
- Only notes that lie wholly inside the span are shown. Where the cued part
  rests, the cue shows nothing.
- `staff:` and `voice:` pick a staff and voice of the cued part, counted from 1:
  `#cue(part: piano, staff: 2)`. The default is the first of each.
- A cue copies only the cued part's own music, never its cues.
- Bars with a cue in them are never folded into a multi-bar rest.

`#cue` takes named arguments only, in any order:
`#cue(part: oboe, slurs: false)` and `#cue(slurs: false, part: oboe)` are the
same.

## What a cue includes

Everything that belongs to the notes is included by default, except dynamics
and hairpins, which would read as instructions to the player. Switch a kind on
or off for the whole score in the `cues` style group, or for one cue with a
named argument of the same name:

```rastrum,part=flute
style { cues.chord-symbols: off }
#time(4/4)
part <clarinet> { c4#mf( d e f) | g4*> g* a8( g f e) | c1 }
part <flute> { #cue(part: clarinet, dynamics: on)[R] | #cue(part: clarinet, slurs: false, articulations: false, label: "Cl. solo")[R] | c1 }
```

| Setting | Default | Covers |
|---|---|---|
| `cues.articulations` | on | staccato, accents, tenuto, fermatas, ornaments, bowings |
| `cues.dynamics` | off | dynamics and hairpins |
| `cues.slurs` | on | slurs and phrase marks (ties are always kept) |
| `cues.beams` | on | the cued part's manual beams |
| `cues.tuplets` | on | tuplet brackets and numbers |
| `cues.grace-notes` | on | grace notes |
| `cues.text` | off | text above and below notes |
| `cues.lyrics` | off | lyrics of a sung part |
| `cues.chord-symbols` | off | chord symbols |
| `cues.label` | `short` | `short`, `full`, `none`, or any text |
| `cues.size` | 0.7 | size of cue notes |
| `cues.in-score` | off | also draw cues in the full score |

Key and time signatures, tempo and rehearsal marks never come from a cue: the
part showing it already has them.

## Pitch and clef

By default a cue is written in the transposition of the part that shows it, so
the player reads it in their own key, and in the cued instrument's clef:

1. If the cued instrument transposes by octaves only (piccolo, double bass,
   guitar, contrabassoon), the cue starts from the notes as its own part writes
   them; otherwise from concert pitch.
2. If the part showing the cue transposes by anything other than whole octaves
   (horn in F, clarinet in B♭, alto sax), the cue is transposed exactly as that
   part's own notes are, under its key signature.
3. A part that transposes by whole octaves, or not at all, adds no shift.
4. The cue uses the clef the cued part uses at that point, including its clef
   changes. A clef change is added before the cue and the part's own clef is
   restored after it.

| Part showing the cue | Cued part | Sounding | Cue shows | Clef |
|---|---|---|---|---|
| Horn in F | Oboe | A4 | E5 | treble |
| Clarinet in B♭ | Cello | C3 | D3 | bass |
| Double bass | Cello | C3 | C3 | bass |
| Cello | Double bass | C2 | C3, as the bass part writes it | bass |
| Flute | Piccolo | C7 | C6, as the piccolo part writes it | treble |
| Clarinet in B♭ | Double bass | C2 | D3: the bass's written C3, up a step | bass |

```rastrum,part=clarinet
#key(f, major)
part <cello> { f,1 | f4( g a bb) | c1 }
part <clarinet> "Clarinet in B♭" { c1 | #cue(part: cello)[R] | f1 }
```

Change this with `cues.transpose`, for the score or per cue:

| `cues.transpose` | The cue is written |
|---|---|
| `auto` (default) | by the rules above |
| `host` | always in the showing part's transposition, octaves included |
| `concert` | at sounding pitch |
| `written` | as the cued part writes it |
| an interval: `-P8`, `M2`, `+m3` | at concert pitch moved by that interval |

`cues.clef: host` writes the cue in the showing part's clef instead, moved by
octaves so it sits near the staff. `octave:` moves one cue by hand:
`#cue(part: cello, clef: host, octave: 1)`.
