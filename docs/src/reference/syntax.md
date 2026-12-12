# Syntax summary

## File structure

```text
// comment
title "…"   subtitle "…"   composer "…"   …     header fields
#key(d, major)                                  score-wide key
#time(3/4)                                      score-wide meter
#tempo(4=120, parens: true)[Allegro]            tempo mark
#transpose(concert)                             concert-pitch score
style { group.setting: value  group { setting: value; … } }
let name = { music }                            variable
include "path"                                  another file
global { s1*4 #key(a, major) #mark }            score-wide changes over time
part <instrument> ["Full name"] ["Short"] {
  music                                         single staff, single voice
  lyrics { syl- la- bles }
  staff { voice { … } voice { … } }             several staves / voices
}
```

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
| `~` | tie |
| `(` `)` / `(@n` `)@n` | slur / named slur |
| `[` `]` | manual beam |
| `3{ … }` `5:4{ … }` | tuplet |
| `*` `_` `>` `^` | staccato, tenuto, accent, marcato |
| `#name`, `#name(args)`, `#name[content]`, `#name(args)[content]` | commands, see [Commands](commands.md) |
| `#<` `#>` `#!` / `#<@n` `#!@n` | hairpins / named hairpins |
| `"Cmaj7"` | chord symbol |
| `#name` | insert a variable |
| `\|` `\|\|` `\|.` `\|:` `:\|` `:\|:` `\|!` | barlines |
