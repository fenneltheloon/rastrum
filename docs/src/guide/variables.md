# Variables

`let name = { … }` stores music, and `#name` inserts it:

```rastrum
let motif = { c8 d e f g4 g }
let answer = { a8 g f e d4 c }
part violin { #motif | #answer | #motif | c1 }
```

Variables can contain any music, including other variables, chords, slurs and
commands. Each insertion is a fresh copy, placed relative to the note before it.
That makes variables handy for sequences:

```rastrum
let cell = { c8( d e c) }
part flute { #cell #cell | e8( f g4) e8( f g4) }
```

The backslash is for commands only. If you write `\motif` for a variable,
Rastrum tells you to use `#motif`:

```rastrum,fail
let motif = { c8 d e f }
part violin { \motif }
```
