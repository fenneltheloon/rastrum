# Rastrum for VS Code

Everything for writing Rastrum scores in VS Code, from the `rastrum` language server (`rastrum lsp`):

- syntax highlighting for `.ras` files and for ```` ```rastrum ```` blocks in Typst documents;
- errors and warnings as you type, with the compiler's suggested fixes as quick fixes;
- completion of commands (with their arguments as snippets), settings, instruments, part labels, dynamics and variables, and score templates (type `template` at the top of a file, or run **Rastrum: New Score…**, which also takes an ensemble such as `2.2.2.2 - 2.2.0.0 - timp - str`);
- hovers that document commands and settings, and tell you a note's pitch, duration, bar and beat;
- inlay hints: bar numbers, and optionally pitches and carried-over durations (`rastrum.inlayHints.*`);
- the outline, folding, go to definition and references for variables and part labels, links to included files;
- a live preview beside the editor: click a note to jump to its source; the preview follows the cursor (`rastrum.preview.followCursor`) and, optionally, the editor follows the preview's scrolling (`rastrum.preview.syncScroll`);
- the project's `rastrum.toml`: its main file, output folder, layouts and fonts are used for errors, the preview and exports, and a change to it applies at once. A project pinned to another version of Rastrum is served by that version, which is fetched the first time;
- errors, hints and the preview only when you save, if you prefer (`"rastrum.updateOn": "save"`; auto save does not count);
- buttons in the editor's title bar: **Preview**, **Export** (PDF, SVG, PNG, MusicXML, MIDI, full score and parts) and **Profile**;
- **Rastrum: Import MusicXML or MIDI…**, also in the menu of such a file in the explorer.

## Install

The repository's installer (`./install.sh`, or `.\install.ps1` on Windows) does all of this. By hand:

1. Install `rastrum` (`cargo install --path crates/rastrum-cli` from the repository) so that `rastrum` is on your `PATH`, or set `rastrum.serverPath`. The status bar’s tooltip shows which one runs, and a message warns if it is older than the extension.
2. Build the extension: `npm install && npm run compile` in this folder.
3. Link it into VS Code: `ln -sfn "$PWD" ~/.vscode/extensions/rastrum-0.2.0`, then reload the window. (Or `npx @vscode/vsce package` and install the `.vsix`.)

See the documentation's *Editors* chapter for every setting.
