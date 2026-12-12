# Text and fonts

Music symbols come from Bravura. All text (titles, names, lyrics, tempo marks,
expressions, chord symbols) uses **Noto Serif** by default. Change it with
`text.font`:

```rastrum
style { text.font: "Libertinus Serif" }
#tempo[Andante]
part <violin> { c4 #text[dolce] d e f | g1 }
```

`text.lyric-font` and `text.chord-font` set separate fonts for lyrics and chord
symbols. Sizes are set per kind of text: `text.lyric-size`, `text.chord-size`,
`text.expression-size`, `text.tempo-size`, `text.name-size`,
`text.rehearsal-size`, `text.volta-size` and `text.label-size`, in staff spaces.
The title block uses `text.title-size`, `text.subtitle-size` and
`text.header-size`, in points.

## How text is set

The engraver does not draw text itself. For each system it returns a list of
positioned text items, each with a **role** (`lyric`, `chord`, `name`, `tempo`,
`expression`, `measure-number`, `rehearsal`, `tuplet`, `ottava`, `volta`,
`label`). Typst sets them, so the text gets real font shaping, kerning and
fallback. In Typst you can restyle any role:

```typst
#score(read("song.ras"), styles: (
  chord: (font: "Inter", weight: "bold"),
  lyric: (style: "italic"),
))
```

The command-line tool embeds Noto Serif, so scores look the same on every
machine. When you use the Typst package with the standard `typst` binary,
install Noto Serif or set another font.
