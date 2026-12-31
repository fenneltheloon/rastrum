# Rastrum for Neovim

The language server (`rastrum lsp`), tree-sitter highlighting and commands
for the preview, export and profiling. Neovim 0.10 or later.

With [lazy.nvim](https://github.com/folke/lazy.nvim):

```lua
{
  "fenneltheloon/rastrum",
  config = function(plugin)
    vim.opt.rtp:append(plugin.dir .. "/editors/nvim")
    require("rastrum").setup({
      settings = { inlayHints = { barNumbers = "every", pitches = true } },
    })
  end,
}
```

Then `:TSInstall rastrum` (with nvim-treesitter) for tree-sitter
highlighting; without it, `syntax/rastrum.vim` highlights.

| Command | |
|---|---|
| `:RastrumPreview [layout]` | open the live preview in the browser; click a note to jump to it |
| `:RastrumExport [pdf\|svg\|png\|musicxml\|mxl\|mid\|parts] [layout]` | export (parts: every layout that `rastrum.toml` lists, or the full score and every part score; `layout`: one layout of `rastrum.toml`) |
| `:RastrumImport {file}` | read a MusicXML or MIDI file into a new score beside it |
| `:RastrumProfile` | time each phase of a compilation |
| `:RastrumFollow` | toggle the preview following the cursor |
| `:RastrumNew [template or players]` | a new score from a template, or for players in the shorthand of orchestras: `:RastrumNew 2.2.2.2 - 2.2.0.0 - timp - str` |

See the documentation's *Editors* chapter.
