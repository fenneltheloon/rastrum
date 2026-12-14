# Grace notes

| Command | Grace notes |
|---|---|
| `#grace[…]` or `#grace[c8]` | unslashed grace notes |
| `#acciaccatura` | slashed (crushed) grace notes |
| `#appoggiatura` | unslashed (leaning) grace notes |

Grace notes come *before* the note they lead to:

```rastrum
#part(flute)[ #acciaccatura[e8] d4 #grace[e16 f#] g4 #appoggiatura[b8] a2 ]
```

Consecutive grace eighths and shorter are beamed together. Turn this off with
`#set beams(grace-beams: false)`. Grace notes are drawn at `notes.grace-scale` of
normal size and take only a little horizontal space.
