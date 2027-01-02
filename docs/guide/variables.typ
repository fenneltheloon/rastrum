#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Variables")

`#let name = [ … ]` stores music, and `#name` inserts it:

```rastrum
#let motif = [ c8 d e f g4 g ]
#let answer = [ a8 g f e d4 c ]
#part(violin)[ #motif | #answer | #motif | c1 ]
```

Variables can contain any music, including other variables, chords, slurs and
commands. Each insertion is a fresh copy, placed relative to the note before it.
That makes variables handy for sequences:

```rastrum
#let cell = [ c8( d e c) ]
#part(flute)[ #cell #cell | e8( f g4) e8( f g4) ]
```

Note names in a variable follow the key signature where it is inserted (see
#cross-link("/guide/pitch.typ", reference: <which-key-a-note-follows>)[Pitch]), so a figure written once fits
every key it is used in. In D major `#cell` above plays C♯:

```rastrum
#let cell = [ c8( d e c) ]
#part(flute)[ #cell #cell | #key(d, major) #cell #cell | d1 ]
```

Variables and commands share the `#` sign, so a variable cannot have the name
of a command. Rastrum tells you when it does:

#example(fail: true, ```rastrum
#let turn = [ c8 d e f ]
#part(violin)[ turn ]
```)

= Line types
<line-types>
`#let` also names a line with options of its own, from `line`, `vline`, `cresc` or
`dim`:

```rastrum
#let pressure = line.with(zigzag, text: "press.")
#part(violin)[ #pressure[ c4 d e f ] | #pressure(text: "più press.")[ g4 a b c ] |. ]
```

See #cross-link("/guide/lines.typ", reference: <line-types-of-your-own>)[Line types of your own].
