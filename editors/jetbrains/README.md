# Rastrum in JetBrains IDEs

- **Highlighting**: *Settings → Editor → TextMate Bundles → +* and choose the `editors/vscode` folder (JetBrains IDEs read VS Code grammars).
- **Language server**: import `lsp4ij-template/` into the free LSP4IJ plugin (see its README). Diagnostics, completion, hovers, inlay hints, outline and go to definition then work in every JetBrains IDE, Community editions included.
- **Preview, export, profile**: add *External Tools* (*Settings → Tools → External Tools*) that run `rastrum preview $FilePath$ --open --jump "idea --line {line} {file}"`, `rastrum compile $FilePath$` (with `-f musicxml` or `-f mxl` for MusicXML, or `-f mid` for MIDI), `rastrum import $FilePath$` (reads a MusicXML or MIDI file into a new score), `rastrum build $FilePath$` and `rastrum profile $FilePath$`; put them on the toolbar with *Customize Toolbar*. The installer (`./install.sh`) adds these tools for you.

A native plugin with buttons in the editor is planned.
