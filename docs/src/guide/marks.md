# Text, tempo and rehearsal marks

## Tempo

`tempo` at the top level, or `\tempo` anywhere in the music, prints a tempo
mark above the top staff:

```rastrum
tempo "Allegro" 4=132
part flute { c4 d e f | \tempo "Meno mosso" 4=96 g1 | \tempo (4.=60) a1 }
```

| Write | Printed |
|---|---|
| `tempo "Allegro"` | Allegro |
| `tempo 4=120` | ♩ = 120 |
| `tempo "Allegro" 4=120` | Allegro ♩ = 120 |
| `tempo "Allegro" (4=120)` | Allegro (♩ = 120) |

The metronome mark is put in parentheses **only** when you write the
parentheses. Dotted beats work as expected: `4.=60`. The text is bold unless
`marks.tempo-bold` is off. The note symbol's size is `marks.metronome-scale`.

## Rehearsal marks

`\mark` places the next automatic rehearsal mark (A, B, C, … by default);
`\mark "X"` uses your own label:

```rastrum
style { marks.rehearsal-enclosure: circle }
part flute { \mark c1 | d1 | \mark e1 | \mark "Coda" f1 }
```

| Setting | Values |
|---|---|
| `marks.rehearsal-sequence` | `letters` (A–Z, AA, AB, …), `numbers`, `bar-numbers` |
| `marks.rehearsal-skip-i` | leave out the letter I (traditional) |
| `marks.rehearsal-enclosure` | `box`, `circle`, `none` |

## Segno and coda

```rastrum
part flute { \segno c1 | d1 | \coda e1 }
```

## Expressive text

`\text "…"` puts italic text above the preceding note and `\textbelow "…"`
puts it below:

```rastrum
part violin { c4\text "dolce" d e f\textbelow "pizz." | g1 }
```

## Pedalling

```rastrum
part piano {
  staff { c,4 e g c | b g e c }
  staff { c2\ped g\pedup | g2\ped c\pedup }
}
```
