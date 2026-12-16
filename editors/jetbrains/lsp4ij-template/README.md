# Rastrum language server for JetBrains IDEs (LSP4IJ)

1. Install `rastrum` on your `PATH`.
2. Install the free [LSP4IJ](https://plugins.jetbrains.com/plugin/23257-lsp4ij) plugin.
3. *Languages & Frameworks → Language Servers → +*, Template: *Import from custom template…*, and pick this folder.
4. For highlighting, add the TextMate bundle: *Editor → TextMate Bundles → +*, and pick `editors/vscode` of the Rastrum repository.

The preview opens in your browser (`preview.openBrowser` in the initialization options). Run the commands from
the *Language Servers* console, or as external tools: `rastrum preview $FilePath$ --open --jump "idea --line {line} {file}"`.
