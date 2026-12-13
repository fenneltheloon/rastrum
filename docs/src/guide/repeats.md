# Repeats and endings

Repeat barlines are `|:` and `:|`, and `:|:` is both. A repeat at the start of
the music needs no start barline:

```rastrum
#part(<flute>)[ |: c4 d e f | g1 :| a4 g f e | d1 |. ]
```

## First and second endings

`#volta(n)` (or `#volta[1.-3.]`) starts an ending bracket at the bar where it
appears. The bracket closes at the repeat barline or at the next ending:

```rastrum
#part(<flute>)[ |: c4 d e f | #volta(1) g1 :| #volta(2) c1 |. ]
```

When a system starts with a repeat, the start-repeat barline is placed after
the clef, key and time signature, with space on both sides.
