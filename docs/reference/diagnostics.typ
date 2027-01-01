#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *
#import "/docs/templates/reference.typ": *

#show: book-page.with(title: "Diagnostics")

Rastrum reports problems the way the Rust compiler does. Each one has a
severity, a code, the line of the score it is about with the problem marked,
and, where it can, `help:` with the fix:

```text
error[E0006]: unknown command or variable `#stacato`
 --> score.ras:1:19
  |
1 | #part(violin)[ c4 #stacato d e f ]
  |                   ^^^^^^^^ not a command or variable
  |
  = help: define variables with `#let stacato = [ … ]` before using them
help: a command with a similar name exists
  |
1 | #part(violin)[ c4 #staccato d e f ]
  |                    ~~~~~~~~
```

- #strong[Errors] (`E…`) stop engraving: syntax errors, unknown commands, missing
  include files, include cycles, unknown parts.
- #strong[Warnings] (`W…`) are reported but the score is still engraved: failed bar
  checks, notes outside an instrument's range, unknown style settings and
  paper sizes. A score with no music yet
  (#cross-link("/reference/diagnostics/warnings.typ", reference: <w0023>)[W0023]) is a warning too: it
  gives a page with only the title, if there is one.
- #strong[Information] (`I…`) is worth knowing, but nothing is wrong: a long score
  with no page size is one very wide system
  (#cross-link("/reference/diagnostics/warnings.typ", reference: <i0001>)[I0001]). It is not counted as a warning.

A diagnostic is made of:

#table(
  columns: 2,
  table.header([Part], [What it shows]),
  [`error[E0006]: …`],
  [the severity, the code and the problem],
  [`--> file:line:column`],
  [where it is; `:::` introduces a place in another file],
  [`^^^` and its label],
  [the span the problem is about],
  [`---` and their labels],
  [related places: where an unclosed part opens, where a label was first used],
  [`= note:`],
  [background that explains the rule],
  [`= help:`],
  [what to do],
  [`help:` with a source line],
  [a suggested fix, shown as the line would read with it (`~` replaced, `+` added, `-` removed)],
)

The command line ends with a summary (#raw("error: could not engrave `score.ras` due to 2 previous errors; 1 warning emitted")) and draws in colour on a
terminal (`--color always|never|auto`; `NO_COLOR` turns it off).

`rastrum explain E0006` prints the explanation of a code, with examples; the
list is #link(<every-code>)[below].

= Examples
<examples>
Each example below is engraved by the documentation's build; the diagnostics
are the real output.

#example(fail: true, ```rastrum
#part(violin)[ c4 #stacato d e f ]
```)

#example(fail: true, ```rastrum
#part(violin)[ c4\p d e f\fermata ]
```)

Blocks and header fields written the older way, without `#`, show the command
form:

#example(fail: true, ```rastrum
title "Serenade"
part <violin1> "Violin I" { c4 d e f }
```)

#example(fail: true, ```rastrum
#part(violin)[ c4 d e f | #include "missing.ras" ]
```)

An unclosed bracket points at the end of the file and at where it opens:

#example(fail: true, ```rastrum
#part(violin)[ c4 d e f | g1
```)

Warnings come with the music:

```rastrum
#meter(3/4)
#set accidentals(duration: baroque)
#part(violin)[ c4 d e f | g2. ]
```

= Typst markup in text
<typst-markup-in-text>
Some of a score is Typst code, which Typst evaluates when the score is typeset:

- text in brackets: staff and system text (`#markup[…]`), text on lines
  (`#line(text: […])`), fingerings, organ marks and header fields
  (`#set info(title: […])`);
- arguments passed on to Typst's `text()`, in `#markup(fill: red)[…]` and
  `#set text(…)`;
- show rules (`#show mark: …`).

A mistake in it is reported where it is written in the `.ras` file, as `E0204`,
with Typst's message:

```text
error[E0204]: unknown variable: foo
 --> score.ras:1:38
  |
1 | #part(violin)[ c4 d #markup[*dolce* #foo bar] e f ]
  |                                      ^^^ in this Typst markup
  |
  = note: staff and system text in brackets is Typst markup
```

`rastrum check` and the language server check all of this too, including text
that is not in the score being compiled.

In the #cross-link("/integration/typst.typ", reference: <errors>)[Typst package],
syntax errors (an unclosed `*`) and unknown names are reported in the same way.
Other mistakes, such as an argument of the wrong type (`#text(size: red)[…]` in markup),
are reported by Typst inside the package, which has no way to catch them:
`rastrum check` shows where they are.

= In Typst and as data
<in-typst-and-as-data>
In Typst, a score with errors stops compilation with the same drawing (after
Typst's `plugin errored with:`); pass `name: "song.ras"` to `score` or
`engrave` to show the file's name. `check(…)` returns every diagnostic as a
dictionary, and `rastrum check --json` prints them as JSON
(`severity` is `error`, `warning` or `info`):

```json
{
  "severity": "error",
  "code": "E0108",
  "message": "no part is labelled `@violn`",
  "file": "", "start": 58, "end": 64, "line": 3, "column": 19,
  "label": "unknown part",
  "labels": [],
  "notes": ["the parts are: violin, oboe"],
  "help": [],
  "suggestions": [{ "message": "a part with a similar label exists",
                    "replacement": "@violin", "file": "", "start": 58,
                    "end": 64, "line": 3, "column": 19,
                    "preview": "#cue(@violin)[R1]" }]
}
```

`file` is relative to the main file (`""` is the main file), `start` and `end`
are byte offsets in it, `column` counts characters, and a `line` of 0 means
the problem has no place in the source (an unknown `--part`). Empty `labels`,
`notes`, `help` and `suggestions` are left out. Editors can offer each
suggestion as a quick fix: replace `start..end` with `replacement`.

= Every code
<every-code>
#diagnostics-list()
