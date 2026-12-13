# Diagnostics

Rastrum reports two kinds of problems:

- **Errors** stop engraving: syntax errors, unknown commands, missing include
  files, include cycles and invalid time signatures.
- **Warnings** are reported but the score is still engraved: failed bar checks,
  notes outside an instrument's range, unknown style settings and unknown paper sizes.

Each diagnostic has a file, a line, a column and a byte range. Where possible
the message includes a suggestion:

```rastrum,fail
#part(<violin>)[ c4 #stacato d e f ]
```

```rastrum,fail
#part(<violin>)[ c4\p d e f\fermata ]
```

Blocks and header fields written the older way, without `#`, show the command
form:

```rastrum,fail
title "Serenade"
part <violin1> "Violin I" { c4 d e f }
```

```rastrum,fail
#part(<violin>)[ c4 d e f | #include "missing.ras" ]
```

```rastrum
#time(3/4)
#style[ bar-number.show: all ]
#part(<violin>)[ c4 d e f | g2. ]
```

On the command line, diagnostics are printed with the source line and a marker
under the problem. In Typst, errors abort compilation with the same messages.
`check(…)` returns all diagnostics as data.
