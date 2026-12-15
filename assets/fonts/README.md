# Bundled fonts

The `rastrum` binary embeds these text fonts, alongside Bravura (the music
font, in `../bravura`). All are under the SIL Open Font License 1.1.

| Folder | Family | Styles | Default use |
| --- | --- | --- | --- |
| `noto-serif` | Noto Serif | regular, italic, bold, bold italic | all score text (`text.font`) |
| `noto-serif-display` | Noto Serif Display | regular, italic, bold, bold italic | titles, subtitles and movement headings (`text.display-font`) |
| `noto-sans` | Noto Sans | regular, italic, bold, bold italic | tablature fret numbers (`text.tab-font`) |
| `noto-sans-display` | Noto Sans Display | regular, italic, bold, bold italic | display font paired with Noto Sans |

Other scripts and fonts come from the font paths (`--font-path`, `[fonts]
paths` in rastrum.toml) and the system's fonts.
