# Bundled fonts

The `rastrum` binary embeds these text fonts, alongside Bravura (the music
font, in `../bravura`). They are the variable fonts from google/fonts
(`ofl/notoserif`, …), upright and italic, with a weight axis (`wght`, 100 to
900) and a width axis (`wdth`, 62.5 to 100), so every weight and width is
available. The CLI's build script compresses them with zstd (4.3 MB in
the binary instead of 8.7 MB) and unpacks them on first use. All are under the SIL Open Font License 1.1 (`*/OFL.txt`).

| Folder | Family | Default use |
| --- | --- | --- |
| `noto-serif` | Noto Serif | all score text, titles included (`text.font`) |
| `noto-sans` | Noto Sans | tablature fret numbers (`text.tab-font`) |

Other scripts and fonts come from the font paths (`--font-path`, `[fonts]
paths` in rastrum.toml) and the system's fonts.
