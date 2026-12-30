# Rastrum for Notepad++

- **Highlighting and folding**: *Language → User Defined Language → Define your language… → Import…* and pick `rastrum.udl.xml`. Restart Notepad++; `.ras` files then open as Rastrum.
- **Language server**: Notepad++ has no built-in LSP client. With the [NppLspClient](https://github.com/Ekopalypse/NppLspClient) plugin, add to its configuration:

  ```toml
  [lspservers."rastrum"]
  mode = "io"
  executable = 'rastrum'
  args = 'lsp'
  auto_start_server = true
  ```

- **Preview and export**: *Run → Run…* with `rastrum preview "$(FULL_CURRENT_PATH)" --open --jump "notepad++ -n{line} -c{column} {file}"`, and `rastrum compile "$(FULL_CURRENT_PATH)"` (with `-f musicxml` for MusicXML or `-f mid` for MIDI), and `rastrum import "$(FULL_CURRENT_PATH)"` with a MusicXML file open; *Save* each to give it a menu entry and a shortcut.
