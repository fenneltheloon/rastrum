# Syntax summary

## File structure

Everything that structures a file is a command, written as in Typst:
`#name(arguments)[content]`. Arguments are positional or `name: value`;
the content in square brackets is text (header fields) or music and other
commands (blocks).

```text
// comment
#title[…]   #subtitle[…]   #composer[…]   …    header fields
#key(d, major)                                  score-wide key
#time(3/4)                                      score-wide meter
#tempo(4=120, parens: true)[Allegro]            tempo mark
#transpose(concert)                             concert-pitch score
#style[ group.setting: value  group { setting: value; … } ]
#let name = [ music ]                           variable
#include "path"                                  another file
#global[ s1*4 #key(a, major) #mark ]            score-wide changes over time
#part(<label>, name: "Full name", short: "Short")[   label: instrument id + optional number
  music                                         single staff, single voice
  #lyrics[ syl- la- bles ]
  #staff[ #voice[ … ] #voice[ … ] ]             several staves / voices
]
#part(<label>, name: "Full name")               player list entry (works with movements)
#movement(<handle>, title: "Full name")[        one movement: what the top level holds
  #tacet(<label>, <label>)                      players who sit it out
  #include "parts/<label>/2.ras"                one file per player of the list
]
#score[ header fields, #style[ … ], #commands ] full-score settings
#parts[ … ]                                     settings for every part score
#parts(part: horn1)[ … ]                        settings for one part score
#parts(only: (oboe, horn1))[ … ]                only these parts get part scores
```

## Structural commands

| Command | Where | Arguments and content |
|---|---|---|
| `#title[…]`, `#subtitle[…]`, `#composer[…]`, `#arranger[…]`, `#lyricist[…]`, `#poet[…]`, `#opus[…]`, `#copyright[…]`, `#dedication[…]`, `#instrument[…]`, `#piece[…]`, `#date[…]`, `#source[…]`, `#tagline[…]` | top level, movement, `#score`/`#parts` | the text; `\]` writes a bracket. See [Score header](../guide/header.md) |
| `#part(label, name:, short:)[music]` | top level, movement | `label`: `<violin1>`; `name`, `short`: quoted strings (may also be given in that order without names); no content: a player-list entry. See [Parts](../guide/parts.md) |
| `#staff[…]` | part | music, `#voice[…]`, `#lyrics[…]` |
| `#voice[…]` | part, staff | music |
| `#lyrics[…]` | part, staff | syllables, or `#include "verse.txt"`. See [Lyrics](../guide/lyrics.md) |
| `#global[…]` | top level, movement | spacers and structural commands. See [Keys and meters](../guide/keys-and-meters.md) |
| `#movement(handle, title:)[…]` | top level | both optional; the content holds what a file's top level holds. See [Movements](../guide/movements.md) |
| `#tacet(label, …)` | movement | the players who do not play |
| `#let name = [music]` | top level, movement | music to insert with `#name`. See [Variables](../guide/variables.md) |
| `#include "path"` | anywhere | a file, read where it is written; in a movement, a path with `<label>` reads one file per player. See [Multi-file projects](../guide/multi-file.md) |
| `#style[…]` | top level, movement, `#score`/`#parts` | `key: value` settings. See [Style](../layout/style.md) |
| `#score[…]`, `#parts(part:, only:)[…]` | top level, movement | header fields, `#style`, top-level commands. See [Part scores](../layout/parts.md) |

## Music

| Syntax | Meaning |
|---|---|
| `c d e f g a b` | pitches |
| `#` `b` `x` `bb` `n` | sharp, flat, double sharp, double flat, natural |
| `!` `?` | forced accidental, cautionary accidental |
| `'` `,` | octave up, down (from the closest octave) |
| `1 2 4 8 16 32 64 128` `0` | durations (`0` = breve) |
| `.` | dot |
| `r` `R` `s` | rest, full-bar rest, spacer |
| `*n` | multiply a rest or spacer: `R*8`, `s1*4` |
| `<c e g>4` | chord |
| `2s4` `2s4 8` `xs5` | tab note: fret 2 on string 4; as an eighth note; a dead note (fretted instruments, see [Tablature](../guide/tablature.md)) |
| `c4s3` `cs3` | play the note on string 3 |
| `tab { … }` | a group of tab notes |
| `~` | tie |
| `(` `)` / `(@n` `)@n` | slur / named slur |
| `[` `]` | manual beam |
| `3{ … }` `5:4{ … }` | tuplet |
| `*` `_` `>` `^` | staccato, tenuto, accent, marcato |
| `#name`, `#name(args)`, `#name[content]`, `#name(args)[content]` | commands, separated from notes and other commands by whitespace (`c4 #p #<`), see [Commands](commands.md) |
| `#<` `#>` `#!` / `#<@n` `#!@n` | hairpins / named hairpins |
| `#p<` `#mf>` / `#!f` | a dynamic that starts a hairpin / a hairpin that ends on a dynamic |
| `"Cmaj7"` | chord symbol |
| `#name` | insert a variable |
| `#cue(part: oboe)[R*2]` | cue another part over this part's rests, see [Cues](../guide/cues.md) |
| `#only(in: parts)[#break]` | commands for part scores (or `in: score`) only |
| `#tab(show: tab)` `#tuning(preset: drop-d)` `#capo(fret: 2)` `#position(fret: 5)` | staves, tuning, capo and hand position of a fretted part |
| `#attacca`, `#attacca[attacca subito]` | go straight on to the next [movement](../guide/movements.md#attacca) |
| `\|` `\|\|` `\|.` `\|:` `:\|` `:\|:` `\|!` | barlines |
