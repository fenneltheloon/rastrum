# Part extraction

```sh
rastrum parts score.ras            # → score.parts/score-01-flute.pdf, …
rastrum parts score.ras -f png -o parts/
```

Each part is engraved on its own pages:

- at written pitch, unless you add `--transpose concert`
- uncondensed
- with consecutive empty bars combined into multi-bar rests (`rests.multi-rests: on`)

All other settings come from the score, so a house style applies to the parts
too. Override per run with `--set`.

In Typst, engrave a single part with `parts: ("Flute 1",)`, or with
`parts: (0,)` by index:

```typst
#score(read("score.ras"), parts: ("Horn 1",), style: ("rests.multi-rests": "on"))
```

## Multi-bar rests

```rastrum
style { rests.multi-rests: on }
#time(4/4)
part <trumpet> { c4 d e f | R*12 | g1 }
```

`rests.multi-rests` is `auto` by default. Auto turns multi-bar rests on for
single-part scores and extracted parts, and off in full scores.
