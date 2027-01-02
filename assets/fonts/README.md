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
| `noto-music` | Noto Music | fallback for music symbols in text (♩ ♪ ♭ ♮ ♯, U+1D100–1D1FF) |

The desktop editor (`crates/rastrum-editor`) also embeds `noto-sans-mono`, Noto
Sans Mono, as its font for code; the `rastrum` binary leaves it out.

Noto Music (`ofl/notomusic` in google/fonts) is a static font, regular weight
only, 124 kB.

The binary also embeds the fonts Typst sets code and equations in, DejaVu Sans
Mono (regular and bold) and New Computer Modern Math (the Book weight, which
equations use), 1.3 MB compressed. They are not in this folder: the build script
takes them from the `typst-assets` crate. They are under the DejaVu license
(Bitstream Vera) and the GUST Font License.

`rastrum fonts install` and the installer download Noto fonts for other scripts, and music fonts, into the
user's font folder (`crates/rastrum-cli/src/font_catalog.rs` lists them). Other
fonts come from the font paths (`--font-path`, `[fonts]
paths` in rastrum.toml) and the system's fonts.
