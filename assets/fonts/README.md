# Bundled fonts

The `rastrum` binary embeds these text fonts, alongside Bravura (the music
font, in `../bravura`). They are the variable fonts from google/fonts
(`ofl/notoserif`, …), upright and italic, with a weight axis (`wght`, 100 to
900) and a width axis (`wdth`, 62.5 to 100), so every weight and width is
available. All are under the SIL Open Font License 1.1 (`*/OFL.txt`).

| Folder | Family | Default use |
| --- | --- | --- |
| `noto-serif` | Noto Serif | all score text (`text.font`) |
| `noto-serif-display` | Noto Serif Display | titles, subtitles and movement headings (`text.display-font`) |
| `noto-sans` | Noto Sans | tablature fret numbers (`text.tab-font`) |
| `noto-sans-display` | Noto Sans Display | display font paired with Noto Sans |

Other scripts and fonts come from the font paths (`--font-path`, `[fonts]
paths` in rastrum.toml) and the system's fonts.
