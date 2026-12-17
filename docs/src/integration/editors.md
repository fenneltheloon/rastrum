# Editors

Rastrum comes with what an editor needs to be a good place to write music,
in the spirit of [tinymist](https://github.com/Myriad-Dreamin/tinymist) for
Typst:

- **Highlighting** for every editor: a TextMate grammar (VS Code, JetBrains
  IDEs, Sublime Text), a tree-sitter grammar (Neovim, Zed, Helix, Emacs), a
  Vim syntax file, an Emacs mode and a Notepad++ language definition.
- **The language server**, `rastrum lsp`, which any editor with an LSP client
  can run: errors and warnings as you type with quick fixes, completion with
  snippets and score templates, hovers, inlay hints (bar numbers, pitches,
  durations), the outline, folding, go to definition and references. See
  [Language server](language-server.md).
- **The live preview**, run by the language server from your unsaved text:
  click a note to jump to its source, and the preview follows your cursor.
- **Buttons** (or commands, in editors without buttons) for the preview,
  export to PDF, SVG and PNG, the full score with every part, and profiling.

Every editor below needs `rastrum` on your `PATH` (see
[Installation](../getting-started/installation.md)). The files are in the
repository's `editors/` folder.

The [installer](../getting-started/installation.md#the-installer)
(`./install.sh`) does most of what this chapter describes for you: it finds
your editors, sets up the ones you choose and lists what is left to do by
hand. The sections below are for setting an editor up yourself.

| Editor | Highlighting | Language server | Preview and click-to-source | Buttons |
|---|---|---|---|---|
| VS Code (and VSCodium, Cursor) | TextMate | built in | beside the editor, follows the cursor | title bar, status bar |
| Neovim | tree-sitter, or `syntax/` | built in (`vim.lsp`) | browser, follows the cursor | `:Rastrum…` commands |
| Vim | `syntax/` | vim-lsp, coc.nvim or ALE | browser (`--jump`) | — |
| Emacs | `rastrum-mode`, `rastrum-ts-mode` | Eglot | browser, follows the cursor | `C-c C-p`, `C-c C-e`, `C-c C-r` |
| Zed | tree-sitter | built in | browser | tasks |
| JetBrains IDEs | TextMate bundle | LSP4IJ | browser | external tools |
| Helix | tree-sitter | built in | browser | — |
| Notepad++ | user-defined language | NppLspClient | browser (`--jump`) | *Run* menu |

## VS Code

Build and link the extension from `editors/vscode` (see its README):

```sh
cd editors/vscode && npm install && npm run compile
ln -sfn "$PWD" ~/.vscode/extensions/rastrum-0.2.0
```

Open a `.ras` file. The editor's title bar has three buttons:

- **Preview** (also `Ctrl+K V`, or the status bar's *Rastrum*): the score
  beside the editor. Click a note, or a dynamic, slur, clef or anything else
  written in the score, and the editor selects it in the source; move the
  cursor and the preview highlights what is under it.
- **Export**: PDF, SVG, PNG, or the full score and every part score.
- **Profile**: how long each phase of a compilation takes.

*Rastrum: New Score from Template* starts a score from a template; at the
top of an empty file, typing `template` offers the same templates.

| Setting | Default | |
|---|---|---|
| `rastrum.serverPath` | `rastrum` | the `rastrum` command |
| `rastrum.inlayHints.barNumbers` | `every` | bar numbers before the first note of `every` bar, the first bar on each `line`, or `off` |
| `rastrum.inlayHints.barPrefix` | `m.` | the text before a bar number |
| `rastrum.inlayHints.pitches` | `false` | each note's pitch with octave and key accidental (`F♯4`) |
| `rastrum.inlayHints.durations` | `false` | durations carried over from the note before |
| `rastrum.preview.followCursor` | `true` | the preview highlights the note at the cursor |
| `rastrum.preview.syncScroll` | `false` | the editor follows the preview's scrolling |
| `rastrum.preview.openIn` | `editor` | `editor` or `browser` |
| `rastrum.compileArgs` | `[]` | extra options for every compilation: `["--paper", "a5"]` |
| `rastrum.debounce` | `200` | milliseconds to wait after typing before checking |

The preview, the error underlines and the inlay hints follow the text as you
type; there is no need to save. The preview also works in a remote window
(Remote SSH, Codespaces, code-server): VS Code forwards its port.

If completions and error underlines do not appear, open the *Rastrum* output
(*View → Output*) to see whether the server started, and after installing a
new `rastrum`, run *Rastrum: Restart Language Server*.

## Neovim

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
without it, `syntax/rastrum.vim` highlights. Commands: `:RastrumPreview`
(opens the preview in the browser; a click there moves Neovim's cursor),
`:RastrumExport [pdf|svg|png|parts]`, `:RastrumProfile`, `:RastrumFollow`
and `:RastrumNew [template]`. Inlay hints are turned on for Rastrum buffers.

## Vim

Put `editors/nvim` on the runtime path for the syntax file and file type
(`set rtp+=/path/to/rastrum/editors/nvim`). With
[vim-lsp](https://github.com/prabirshrestha/vim-lsp):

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

## Emacs

```elisp
(add-to-list 'load-path "/path/to/rastrum/editors/emacs")
(require 'rastrum-mode)
(add-hook 'rastrum-mode-hook #'eglot-ensure)
```

Eglot (built into Emacs 29) runs the language server. `C-c C-p` opens the
preview in the browser, `C-c C-e` exports, `C-c C-r` profiles, and
`rastrum-follow-mode` (`C-c C-f`) makes the preview follow point. For
tree-sitter highlighting, run `M-x rastrum-install-grammar` once and use
`rastrum-ts-mode`.

## Zed

*Extensions → Install Dev Extension*, and pick `editors/zed`. Settings go
under `lsp.rastrum` in `settings.json` (see the folder's README). Zed has no
buttons for extensions: copy `editors/zed/tasks.json` into your project's
`.zed/tasks.json` for preview, export and profile tasks.

## JetBrains IDEs

For highlighting, add `editors/vscode` as a TextMate bundle (*Settings →
Editor → TextMate Bundles*). For the language server, install the free
[LSP4IJ](https://plugins.jetbrains.com/plugin/23257-lsp4ij) plugin and import
`editors/jetbrains/lsp4ij-template` as a custom template. External tools give
the preview, export and profile commands a menu entry and a toolbar button
(see `editors/jetbrains/README.md`).

## Helix

Add `editors/helix/languages.toml` to your `languages.toml`, run
`hx --grammar fetch && hx --grammar build`, and copy the tree-sitter queries
to `runtime/queries/rastrum/`.

## Notepad++

Import `editors/notepad++/rastrum.udl.xml` (*Language → User Defined
Language → Define your language… → Import*). The
[NppLspClient](https://github.com/Ekopalypse/NppLspClient) plugin runs the
language server; see `editors/notepad++/README.md`.

## Any other editor

Run `rastrum lsp` as the language server for `.ras` files, with the language
id `rastrum`. The commands of [the language server](language-server.md#commands)
open the preview and export; a client that does not handle
`window/showDocument` can still use `rastrum preview --jump`.
