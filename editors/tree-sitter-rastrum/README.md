# tree-sitter-rastrum

A [tree-sitter](https://tree-sitter.github.io) grammar for Rastrum (`.ras`)
files, used for highlighting, folding, indentation and text objects in
Neovim, Zed, Helix and Emacs (`treesit`).

The grammar is forgiving: it describes the shape of a file (commands, their
arguments and bodies, notes, chords, rests, barlines, strings, comments)
rather than every rule the compiler checks, so half-typed files still
highlight. The compiler and the language server (`rastrum lsp`) report the
real errors.

```sh
npm install               # the tree-sitter CLI
npx tree-sitter generate  # after editing grammar.js (src/ is committed)
npx tree-sitter test      # test/corpus
npx tree-sitter parse ../../examples/minuet.ras
```

`queries/highlights.scm` lists the commands that may be written bare
(`c4 fermata`); a test in `crates/rastrum-ide` checks that it names every
command in the compiler's command table. Copies of the queries live in
`editors/nvim/queries/rastrum` and `editors/zed/languages/rastrum`; the same
test checks they match.
