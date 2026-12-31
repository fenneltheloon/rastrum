#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Other editors")

Rastrum has #cross-link("/integration/desktop-editor.typ")[an editor of its own]. This
chapter is about using it in the editor you have.

Rastrum comes with what an editor needs to be a good place to write music,
in the spirit of #link("https://github.com/Myriad-Dreamin/tinymist")[tinymist] for
Typst:

- #strong[Highlighting] for every editor: a TextMate grammar (VS Code, JetBrains
  IDEs, Sublime Text), a tree-sitter grammar (Neovim, Zed, Helix, Emacs), a
  Vim syntax file, an Emacs mode and a Notepad++ language definition. A
  Sublime syntax generated from the TextMate grammar
  (`typst/rastrum/rastrum.sublime-syntax`) highlights Rastrum code in Typst
  documents and in this book. The TextMate grammar also marks a command that
  touches the note before it (`c4#p`, `f#text[x]`) as an error, as the
  compiler does: write `c4 #p`, and `fs #p` for a sharp. In VS Code and the
  editors with tree-sitter, a #cross-link("/guide/typst-blocks.typ")[block of Typst] in a score is
  highlighted as Typst, if the editor has a grammar for it (in VS Code, from tinymist).
  Vim highlights it with its `typst` syntax.
- #strong[The language server], `rastrum lsp`, which any editor with an LSP client
  can run: errors and warnings as you type with quick fixes, completion with
  snippets and score templates, hovers, inlay hints (bar numbers, pitches,
  durations), the outline, folding, go to definition and references. See
  #cross-link("/integration/language-server.typ")[Language server].
- #strong[The live preview], run by the language server from your unsaved text:
  click a note to jump to its source, and the preview follows your cursor.
- #strong[Projects.] The main file, output folder and fonts of a
  #cross-link("/guide/multi-file.typ", reference: <the-project-file>)[`rastrum.toml`] apply in the editor as on
  the command line; see #cross-link("/integration/language-server.typ", reference: <the-main-file>)[The project].
- #strong[Import] of #cross-link("/integration/musicxml.typ", reference: <musicxml-import>)[MusicXML] and
  #cross-link("/integration/midi.typ", reference: <midi-import>)[MIDI] files into new scores.
- #strong[Buttons] (or commands, in editors without buttons) for the preview,
  export to PDF, SVG, PNG and #cross-link("/integration/musicxml.typ")[MusicXML] and #cross-link("/integration/midi.typ")[MIDI], the full score with every part, and profiling.

Every editor below needs `rastrum` on your `PATH` (see
#cross-link("/getting-started/installation.typ")[Installation]). The files are in the
repository's `editors/` folder.

If you have the desktop editor, #emph[Help → Set Up Rastrum…] does most of
what this chapter describes, without a checkout.

The #cross-link("/getting-started/installation.typ", reference: <the-installer>)[installer]
(`./install.sh`) does most of what this chapter describes for you: it finds
your editors, sets up the ones you choose and lists what is left to do by
hand. The sections below are for setting an editor up yourself.

#table(
  columns: 5,
  table.header([Editor], [Highlighting], [Language server], [Preview and click-to-source], [Buttons]),
  [VS Code (and VSCodium, Cursor)],
  [TextMate],
  [built in],
  [beside the editor, follows the cursor],
  [title bar, status bar],
  [Neovim],
  [tree-sitter, or `syntax/`],
  [built in (`vim.lsp`)],
  [browser, follows the cursor],
  [`:Rastrum…` commands],
  [Vim],
  [`syntax/`],
  [vim-lsp, coc.nvim or ALE],
  [browser (`--jump`)],
  [—],
  [Emacs],
  [`rastrum-mode`, `rastrum-ts-mode`],
  [Eglot],
  [browser, follows the cursor],
  [`C-c C-p`, `C-c C-e`, `C-c C-r`],
  [Zed],
  [tree-sitter],
  [built in],
  [browser],
  [tasks],
  [JetBrains IDEs],
  [TextMate bundle],
  [LSP4IJ],
  [browser],
  [external tools],
  [Helix],
  [tree-sitter],
  [built in],
  [browser],
  [—],
  [Notepad++],
  [user-defined language],
  [NppLspClient],
  [browser (`--jump`)],
  [#emph[Run] menu],
)

= VS Code
<vs-code>
Build and link the extension from `editors/vscode` (see its README):

```sh
cd editors/vscode && npm install && npm run compile
ln -sfn "$PWD" ~/.vscode/extensions/rastrum-0.2.0
```

Open a `.ras` file. The editor's title bar has three buttons:

- #strong[Preview] (also `Ctrl+K V`, or the status bar's #emph[Rastrum]): the score
  beside the editor. Click a note, or a dynamic, slur, clef or anything else
  written in the score, and the editor selects it in the source; move the
  cursor and the preview highlights what is under it.
- #strong[Export]: PDF, SVG, PNG, MusicXML (plain or compressed), MIDI, or the full score and every part score.
- #strong[Profile]: how long each phase of a compilation takes.

#emph[Rastrum: Preview Layout…] and #emph[Rastrum: Export Layout as PDF…] ask for one of the
#cross-link("/layout/parts.typ", reference: <layouts>)[layouts] in the project's `rastrum.toml`, such as a vocal score.

#emph[Rastrum: Import MusicXML or MIDI…], also in the explorer's menu for such a file,
writes a score beside the file and opens it.

#emph[Rastrum: New Score…] starts a score from a template, or for an ensemble in
#cross-link("/guide/ensembles.typ")[shorthand]; at the
top of an empty file, typing `template` offers the same templates.

The extension runs the first `rastrum` on your `PATH`, or else the one in `~/.cargo/bin` or
`~/.local/bin`. Point at #emph[Rastrum] in the status bar to see which one, and its version. If it is
older than the extension, a message says so: the preview then shows errors for anything newer
than that version. Delete the old copy, or set `rastrum.serverPath` to the new one, and run
#emph[Rastrum: Restart Language Server].

#table(
  columns: 3,
  table.header([Setting], [Default], []),
  [`rastrum.serverPath`],
  [`rastrum`],
  [the `rastrum` command],
  [`rastrum.inlayHints.barNumbers`],
  [`every`],
  [bar numbers before the first note of `every` bar, the first bar on each `line`, or `off`],
  [`rastrum.inlayHints.barPrefix`],
  [`m.`],
  [the text before a bar number],
  [`rastrum.inlayHints.pitches`],
  [`false`],
  [each note's pitch with octave and key accidental (`F♯4`)],
  [`rastrum.inlayHints.durations`],
  [`false`],
  [durations carried over from the note before],
  [`rastrum.preview.followCursor`],
  [`true`],
  [the preview highlights the note at the cursor],
  [`rastrum.preview.syncScroll`],
  [`false`],
  [the editor follows the preview's scrolling],
  [`rastrum.preview.openIn`],
  [`editor`],
  [`editor` or `browser`],
  [`rastrum.compileArgs`],
  [`[]`],
  [extra options for every compilation: `["--paper", "a5"]`],
  [`rastrum.updateOn`],
  [`type`],
  [when errors, hints and the preview update: at a pause as you `type`, or when you `save`],
  [`rastrum.debounce`],
  [`200`],
  [milliseconds to wait after typing before checking],
)

The preview, the error underlines and the inlay hints follow the text as you
type; there is no need to save. If that is too much for a large score or a
small computer, set `rastrum.updateOn` to `save`: they then update only when you
save the file yourself (`Ctrl+S`). VS Code's auto save does not count, whether
after a delay or when the window loses focus. The preview also works in a remote window
(Remote SSH, Codespaces, code-server): VS Code forwards its port.

If completions and error underlines do not appear, open the #emph[Rastrum] output
(#emph[View → Output]) to see whether the server started, and after installing a
new `rastrum`, run #emph[Rastrum: Restart Language Server].

= Neovim
<neovim>
`editors/nvim` is a plugin (Neovim 0.10 or later). With lazy.nvim:

```lua
{
  "fenneltheloon/rastrum",
  config = function(plugin)
    vim.opt.rtp:append(plugin.dir .. "/editors/nvim")
    require("rastrum").setup({
      settings = { inlayHints = { barNumbers = "every", pitches = true } },
      follow_cursor = true,
    })
  end,
}
```

`:TSInstall rastrum` (with nvim-treesitter) builds the tree-sitter grammar;
without it, `syntax/rastrum.vim` highlights. Commands: `:RastrumPreview [layout]`
(opens the preview in the browser; a click there moves Neovim's cursor),
`:RastrumExport [pdf|svg|png|musicxml|mxl|mid|parts] [layout]` (a
#cross-link("/layout/parts.typ", reference: <layouts>)[layout] of the project; without one, the file), `:RastrumImport {file}` (MusicXML or MIDI), `:RastrumProfile`, `:RastrumFollow`
and `:RastrumNew [template or players]`, which also takes an ensemble in
#cross-link("/guide/ensembles.typ")[shorthand]. Inlay hints are turned on for Rastrum buffers.
`updateOn = "save"` in `settings` checks and updates the preview on `:write` only.
Neovim does not tell the server which writes an auto-save plugin made, so
those count too.

= Vim
<vim>
Put `editors/nvim` on the runtime path for the syntax file and file type
(`set rtp+=/path/to/rastrum/editors/nvim`). With
#link("https://github.com/prabirshrestha/vim-lsp")[vim-lsp]:

```vim
au User lsp_setup call lsp#register_server({
  \ 'name': 'rastrum',
  \ 'cmd': ['rastrum', 'lsp'],
  \ 'allowlist': ['rastrum'],
  \ 'initialization_options': {'preview': {'openBrowser': v:true}},
  \ })
```

For the preview, `rastrum preview % --open --jump "vim --remote-silent +{line} {file}"`
(with a Vim started as a server, `vim --servername RASTRUM`).

= Emacs
<emacs>
```elisp
(add-to-list 'load-path "/path/to/rastrum/editors/emacs")
(require 'rastrum-mode)
(add-hook 'rastrum-mode-hook #'eglot-ensure)
```

Eglot (built into Emacs 29) runs the language server. `C-c C-p` opens the
preview in the browser, `C-c C-e` exports (with `C-u` before them, both ask for a
#cross-link("/layout/parts.typ", reference: <layouts>)[layout] of the project), `C-c C-o` imports a MusicXML or MIDI file, `C-c C-r` profiles, and
`rastrum-follow-mode` (`C-c C-f`) makes the preview follow point. For
tree-sitter highlighting, run `M-x rastrum-install-grammar` once and use
`rastrum-ts-mode`.

= Zed
<zed>
#emph[Extensions → Install Dev Extension], and pick `editors/zed`. Settings go
under `lsp.rastrum` in `settings.json` (see the folder's README). Zed has no
buttons for extensions: copy `editors/zed/tasks.json` into your project's
`.zed/tasks.json` for preview, export (PDF, SVG, PNG, MusicXML, MIDI), import and profile tasks.

= JetBrains IDEs
<jetbrains-ides>
For highlighting, add `editors/vscode` as a TextMate bundle (#emph[Settings →
Editor → TextMate Bundles]). For the language server, install the free
#link("https://plugins.jetbrains.com/plugin/23257-lsp4ij")[LSP4IJ] plugin and import
`editors/jetbrains/lsp4ij-template` as a custom template. External tools give
the preview, export (PDF, MusicXML and MIDI), import and profile commands a menu entry and a toolbar button
(see `editors/jetbrains/README.md`).

= Helix
<helix>
Add `editors/helix/languages.toml` to your `languages.toml`, run
`hx --grammar fetch && hx --grammar build`, and copy the tree-sitter queries
to `runtime/queries/rastrum/`.

= Notepad++
<notepad>
Import `editors/notepad++/rastrum.udl.xml` (#emph[Language → User Defined
Language → Define your language… → Import]). The
#link("https://github.com/Ekopalypse/NppLspClient")[NppLspClient] plugin runs the
language server; see `editors/notepad++/README.md`.

= Any other editor
<any-other-editor>
Run `rastrum lsp` as the language server for `.ras` files, with the language
id `rastrum`. The commands of #cross-link("/integration/language-server.typ", reference: <commands>)[the language server]
open the preview and export; a client that does not handle
`window/showDocument` can still use `rastrum preview --jump`.
