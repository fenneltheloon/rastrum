# Rastrum

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/rastrum-logo-plan-dark.svg">
  <img src="assets/logo/rastrum-logo-plan.svg" alt="The Rastrum logo: rows of code run into a five-nibbed staff pen and come out as engraved music, and together they draw the r of the name" width="720">
</picture>

Rastrum is a markup language and an engraver for sheet music. You write the music as plain text, and Rastrum spaces, beams and breaks it into a finished score, built on [Typst](https://typst.app) and following published engraving practice.

```rastrum
#set info(title: [Minuet in G], composer: [Christian Petzold])
#key(g, major)
#time(3/4)
#tempo(4=112, parens: true)[Allegretto]

#part(piano)[
  #staff[ d4-p g,8( a b c) | d4 g,* g* | e'4( c8 d e f) | g4 g,* g* | ]
  #staff[ <g, b d>2 a4 | b2. | c2. | b2. | ]
]
```

<img src="docs/images/readme/minuet.png" alt="The four bars above, engraved for piano with a title, a tempo mark, slurs and staccato dots" width="720">

It writes PDF, SVG, PNG, MusicXML and MIDI, and reads MusicXML and MIDI.

## What it makes

Each picture is engraved from a file in [`examples/`](examples).

**A band score**, with lyrics, chord symbols, tablature and a drum kit in two voices ([`band.ras`](examples/band.ras)):

<img src="docs/images/readme/band.png" alt="Four bars of a rock song for vocals, electric guitar and bass with tablature, and drum set" width="100%">

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>A lead sheet</strong> (<a href="examples/leadsheet.ras"><code>leadsheet.ras</code></a>)<br><br>
      <img src="docs/images/readme/leadsheet.png" alt="A twelve-bar blues: a melody with chord symbols on four systems">
      <br><br><strong>A chorale</strong> with verses (<a href="examples/chorale.ras"><code>chorale.ras</code></a>)<br><br>
      <img src="docs/images/readme/chorale.png" alt="Four bars for soprano, alto, tenor and bass, with lyrics under each staff">
    </td>
    <td width="50%" valign="top">
      <strong>One page of a 200-bar orchestral score</strong> (<a href="examples/passacaglia"><code>passacaglia/</code></a>), with one file per player, resting staves hidden and transposing instruments written transposed<br><br>
      <img src="docs/images/readme/passacaglia.png" alt="An orchestral page with three systems, rehearsal marks and system dividers">
    </td>
  </tr>
</table>

## Quick start

Pick the way in that suits how you work. They all use the same engraver and the same files.

| You want to | Start with |
| --- | --- |
| write scores in an app, with nothing else to set up | [the desktop editor](#in-the-desktop-editor) |
| work in the terminal | [the `rastrum` command](#in-the-terminal) |
| stay in VS Code, Neovim, Emacs or another editor | [editor support](#in-the-editor-you-have) |
| put music in an article, a worksheet or a book | [the Typst package](#in-a-typst-document) |
| bring a score from MuseScore, Dorico, Sibelius or Finale | [importing](#from-a-score-you-already-have) |
| engrave music from your own program | [the Rust library](#from-your-own-program) |

> [!NOTE]
> The latest release, 0.1.0, does not have the desktop editor, importing or MusicXML and MIDI export yet. Until the next one, [build them from a checkout](#from-source), as `./install.sh` offers to do.

### In the desktop editor

Your files, the source and a live preview share one window. Click a note to go to its source, start from a template, and read the documentation offline.

Download the installer for Windows, macOS or Linux from the [releases page](https://github.com/fenneltheloon/rastrum/releases/latest). It needs nothing else, and can set up the `rastrum` command, the Typst package, fonts and other editors for you.

<img src="docs/images/desktop-editor-light.png" alt="The desktop editor: a list of files, the source of a minuet, and its engraved preview with the note at the cursor highlighted" width="100%">

More: [The desktop editor](docs/integration/desktop-editor.typ)

### In the terminal

Install the command with [Rust](https://rustup.rs), or download a binary from the [releases page](https://github.com/fenneltheloon/rastrum/releases/latest):

```sh
cargo install rastrum-cli
```

Then start a score and watch it change in your browser as you save:

```sh
rastrum new quartet.ras --instruments violin,violin,viola,cello
rastrum new overture.ras --ensemble "2.2.2.2 - 2.2.0.0 - timp - strings"
rastrum preview quartet.ras --open
rastrum compile quartet.ras            # quartet.pdf
```

More: [Your first score](docs/getting-started/first-score.typ), [Command line](docs/integration/cli.typ)

### In the editor you have

There is support for VS Code, Neovim, Vim, Emacs, Zed, JetBrains IDEs, Helix and Notepad++. In most of them, the language server adds completion, quick fixes and a live preview that follows your cursor. The installer sets up the editors it finds:

```sh
git clone https://github.com/fenneltheloon/rastrum
cd rastrum
./install.sh                           # .\install.ps1 on Windows
```

More: [Other editors](docs/integration/editors.typ)

### In a Typst document

Write music in a `rastrum` block, or read it from a file with `#score(read("minuet.ras"))`:

````typst
#import "@local/rastrum:0.1.0": rastrum-blocks
#show: rastrum-blocks

= The Dorian mode

A minor scale with a raised sixth. On D, that is B natural:

```rastrum
#time(4/4)
#part(flute, name: "")[ d4 e f g | a b c d | (d c b a) | g f e d |. ]
```
````

<img src="docs/images/readme/typst.png" alt="The document above: a heading, a sentence, and the scale engraved below it" width="720">

`rastrum compile article.typ` has the package built in. To use it with Typst itself, [install the package](docs/getting-started/installation.typ) first. It also works the other way round: a score can hold [Typst blocks](docs/guide/typst-blocks.typ) for a preface or performance notes.

More: [Typst package](docs/integration/typst.typ)

### From a score you already have

Export MusicXML or MIDI from your notation program, and turn it into source you can edit:

```sh
rastrum import song.musicxml           # song.ras; also .mxl and .mid
```

More: [MusicXML](docs/integration/musicxml.typ), [MIDI](docs/integration/midi.typ)

### From your own program

The engraver is a Rust crate that returns each system as SVG with positioned text:

```sh
cargo add rastrum-core
```

More: [Rust library](docs/integration/rust.typ), [API reference](https://docs.rs/rastrum-core)

### From source

With [Rust](https://rustup.rs) and a checkout of this repository:

```sh
./install.sh --compile                                         # choose what to install
cargo run --release -p rastrum-cli -- preview examples/minuet.ras --open
cargo run --release -p rastrum-editor -- examples/minuet.ras   # the desktop editor
```

More: [Installation](docs/getting-started/installation.typ), [Architecture](docs/design/architecture.typ)

## Documentation

Read the manual at [docs.rastrum-engraver.org](https://docs.rastrum-engraver.org), and ask questions in the [forum](https://github.com/fenneltheloon/rastrum/discussions).

The manual is a book in [`docs/`](docs), and every example in it is engraved from the source shown. The desktop editor includes it for reading offline. To read it from a checkout, install [shiroa](https://github.com/Myriad-Dreamin/shiroa/releases) 0.4 and run:

```sh
shiroa serve --root . --mode static-html --font-path assets/fonts docs
```

On GitHub, these pages show their source:

- **Read the motivation**: [why Rastrum](docs/why-rastrum.typ), and what it owes to LilyPond
- **Learn the language**: [notes](docs/guide/notes.typ), [pitch](docs/guide/pitch.typ), [parts, staves and voices](docs/guide/parts.typ), [lyrics](docs/guide/lyrics.typ), or the whole [syntax on one page](docs/reference/syntax.typ)
- **Change the look**: [the style system](docs/layout/style.typ), [paper sizes](docs/layout/pages.typ), [fonts](docs/layout/text.typ)
- **Write for ensembles**: [part scores](docs/layout/parts.typ), [condensed scores](docs/layout/condensing.typ), [projects of many files](docs/guide/multi-file.typ)
- **Look something up**: the [reference by topic](docs/reference/overview.typ), [instruments](docs/reference/instruments.typ), [commands](docs/reference/commands.typ), [style settings](docs/reference/style.typ)

Want to talk to other people who use Rastrum? Join the [Discord server](https://discord.gg/eanTRx9YuY), with forums for help and for showing your scores.

Found a bug or missing something? See the [open issues](https://github.com/fenneltheloon/rastrum/issues), or open a new one.

## License

Rastrum is licensed under [Apache-2.0](LICENSE). The bundled Bravura and Noto fonts are under the SIL Open Font License.
