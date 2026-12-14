# Text and fonts

Music symbols come from Bravura. All text (titles, names, lyrics, tempo marks,
expressions, chord symbols) uses **Noto Serif** by default. Change it with
`text.font`:

```rastrum
#set text(font: "Libertinus Serif")
#tempo[Andante]
#part(violin)[ c4^"dolce" d e f | g1 ]
```

`text.lyric-font` and `text.chord-font` set separate fonts for lyrics and chord
symbols. Tablature fret numbers use `text.tab-font`, **Noto Sans** by default,
and their size is `tab.fret-size` (see [tablature](../guide/tablature.md)). Sizes are set per kind of text: `text.lyric-size`, `text.chord-size`,
`text.expression-size`, `text.tempo-size`, `text.name-size`,
`text.rehearsal-size`, `text.volta-size` and `text.label-size`, in staff spaces.
The title block uses `text.title-size`, `text.subtitle-size` and
`text.header-size`, in points.

## How text is set

The engraver does not draw text itself. For each system it returns a list of
positioned text items, each with a **role** (`lyric`, `chord`, `name`, `tempo`,
`expression` for staff text, `system-text`, `measure-number`, `rehearsal`, `tuplet`, `ottava`, `volta`,
`label`, `tab` for fret numbers, `tuning` for tuning and capo labels, `fingering`, `pluck`, `string-number`, `position`, `barre`, `sul` and `hand` for [fingering](../guide/fingering.md)). Typst sets them, so the text gets real font shaping, kerning and
fallback. Each role is an element that [set and show rules](rules.md) name,
so the score itself restyles its text:

```rastrum
#show chords: set text(weight: "bold")
#show lyrics: set text(style: "italic")
#part(soprano)[ #chords[ "C" s1 | "G7" s1 ] c'4 d e f | g1 | #lyrics[ la la la la la ] ]
```

In Typst, the `styles:` argument still maps a role to extra `text()`
arguments, below every rule of the score.

Staff and system text (`^"dolce"`, `#markup[…]`) is Typst markup: Typst
evaluates it, applies the rules and then the text's own options, so
`#markup(fill: red)[…]` wins over `#show markup: set text(fill: blue)`. See
[Staff and system text](../guide/text.md).

The command-line tool embeds Noto Serif and Noto Sans, so scores look the same
on every machine. When you use the Typst package with the standard `typst`
binary, install Noto Serif (and Noto Sans, for tablature) or set other fonts.
