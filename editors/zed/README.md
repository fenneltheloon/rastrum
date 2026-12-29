# Rastrum for Zed

Tree-sitter highlighting, folding and the outline for `.ras` files, and the
Rastrum language server (`rastrum lsp`): diagnostics, completion, hovers,
inlay hints, go to definition.

Install `rastrum` on your `PATH`, then in Zed: *Extensions → Install Dev
Extension* and pick this folder.

Settings (in `settings.json`):

```json
{
  "lsp": {
    "rastrum": {
      "initialization_options": {
        "inlayHints": { "barNumbers": "every", "pitches": true },
        "preview": { "openBrowser": true },
        "updateOn": "type"
      }
    }
  },
  "inlay_hints": { "enabled": true }
}
```

`"updateOn": "save"` checks and updates the preview only when you save.

Zed has no buttons for extensions, so the preview and exports (PDF, SVG,
PNG, MusicXML, MIDI) and importing the MusicXML file you have open are tasks:
copy `tasks.json` from this folder into `.zed/tasks.json` of your project
(or your user tasks) and run them with *task: spawn*. `rastrum preview
--jump "zed {file}:{line}:{column}"` opens the note you click in Zed.
