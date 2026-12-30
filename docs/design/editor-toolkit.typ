#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "The editor toolkit")

How the editor support is built, for contributors. What it does is in
#cross-link("/integration/editors.typ")[Other editors] and #cross-link("/integration/language-server.typ")[Language
server].

= One program
<one-program>
Like tinymist, which is one program serving Typst's language features and
preview, the language server is part of the `rastrum` command: `rastrum lsp`.
It needs the compiler (for diagnostics and analysis) and Typst (for the
preview and exports), which `rastrum` already has, and users install one
thing.

```text
            editor (VS Code, Neovim, Emacs, Zed, JetBrains, Helix, Notepad++)
              │  LSP over stdio                   ▲ window/showDocument
              ▼                                   │
 ┌──────────────── rastrum lsp ───────────────────┴──────────────┐
 │ open buffers (overlay) ─► rastrum-core: parse → evaluate      │
 │   │                         └─► analysis: diagnostics, events │
 │   │                       rastrum-ide: completion, hover,     │
 │   │                         hints, outline, navigation        │
 │   └─► preview thread: engrave → typeset (Typst) → pages       │
 │         + source map ──► preview server (HTTP, events) ◄──────┼── browser / web view
 └───────────────────────────────────────────────────────────────┘
```

= The pieces
<the-pieces>
#strong[`rastrum-core`] gained two things:

- `analysis::analyze` runs the parse and evaluate phases (no layout) and
  returns the diagnostics and, for every note, rest and spacer written in the
  source, its place, bar number, beat, pitches and duration. Inlay hints and
  hovers come from it. It costs what `rastrum check` costs.
- Each engraved system carries `links`: the box around every drawn event and
  the event it is, filled in with its source position after layout. Layout
  is cached by content, not position (an edit that moves music in the source
  reuses it), so the cached result stores the event's index, and its source
  position is looked up in the current score each time. The links are not
  serialized, so Typst and the plugin never see them.

#strong[`rastrum-ide`] is editor intelligence without a protocol: completion,
hover, inlay hints, outline, definitions and references, templates. It works
on text and byte offsets with a forgiving scanner of its own, so it works on
files with errors, while they are typed. Its data comes from the compiler's
own tables: the command table, the style settings, the rule elements and the
instruments, so completion offers exactly what the compiler accepts. The order is that of
`usage.rs` in `rastrum-core`: lists of the commands, elements, settings,
instruments and papers, those that scores use most first. The book's generated
references follow the same lists. Rastrum collects no statistics, so the lists
are a judgement. A new command or element needs a place in them, which a test checks.

#strong[`rastrum-editor`], the #cross-link("/integration/desktop-editor.typ")[desktop
editor], calls the same functions directly, without the protocol, and colours
the source with the Sublime grammar made from the TextMate one. A new command
or setting therefore reaches it with the other editors.

#strong[`rastrum-web`], the engine of the #cross-link("/integration/playground.typ")[web
playground], does the same in the browser, in workers beside the page. The list of completions that
both draw themselves (what fits, in which order, when it opens) is `rastrum_ide::list`.

#strong[`rastrum lsp`] (`crates/rastrum-cli/src/lsp.rs`) turns those into LSP
messages. Open buffers go into an overlay that the compiler reads before the
disk, so everything follows unsaved text. Checking waits for a pause in
typing (`debounce`), or for a save by hand (`updateOn`). The overlay remembers
the edits to each buffer, so that what was compiled a while ago (the preview's
source map, the notes behind the hints) finds its places in the text as it is
now. Each compilation first sets its thread's font configuration from the
project's `rastrum.toml`; font stores are kept for each configuration. The preview compiles on its own thread, so typing is
never blocked by Typst.

#strong[The source map] (`srcmap.rs`) finds each system's SVG image on the typeset
pages (by the hash of its content) and its box on the page. A point on a page
then leads to a system, a point in it, and the smallest box around the
point; a place in the source leads to what is written there and its box on
a page.

The engraver records a `SourceLink` for everything it draws that is written
somewhere: each note, rest and chord, and each dynamic, hairpin, slur, tie,
tuplet, text, mark, lyric, chord symbol, line, ottava, pedal mark, harp
pedals or levers, drawbars, stop jamb, volta, tuning and capo label, cue label, instrument change,
clef, key signature, meter, barline and bar number. A link names what it drew in the
laid-out score (`Drawn`: the 2nd dynamic of event 5 of voice 0 of staff 1,
the clef of staff 0 at beat 3, the score's 4th mark), not a source position:
layout is reused across edits that only move music in the source, so the
positions are filled in after layout from the current score
(`resolve_links`), where the model keeps each object's span (`Event` for
what is attached to a note, `Hairpin`, `Line` and the others for what spans
notes, `StaffSources` for clefs, keys, meters and barlines, `Score` for
marks). Spans hash as nothing, so recording them does not touch the layout
cache.

#strong[The preview server] (`preview.rs`) is shared by `rastrum preview` and
the language server. The page listens to server-sent events (new pages, the
box to highlight) and asks `/jump` where a click leads; the server hands the
answer to the language server (`window/showDocument`) or to `--jump`'s
command.

#strong[The grammars.] The TextMate grammar (`editors/vscode/syntaxes`) serves VS
Code and JetBrains IDEs; the tree-sitter grammar
(`editors/tree-sitter-rastrum`) serves Neovim, Zed, Helix and Emacs. Both are
lexical: the real checking is the language server's. The TextMate grammar
has a context for each kind of bracket, so that a letter `a` to `g` is a note
only in music: options in parentheses, text (`#tempo[Allegro]`,
`title: [Suite in D]`), lyrics, chord symbols and dynamics lines each have
patterns of their own. A new command goes in its lists: commands whose
brackets hold text, commands that take arguments, and commands that may be
written without `#`. Tests in `crates/rastrum-cli/src/highlighting.rs` check
that every command and drum name is highlighted, and that in every example of
this book the notes highlighted are the notes the compiler reads. The Sublime
syntax in the Typst package is generated from it: after a change, run
`RASTRUM_UPDATE_DOCS=1 cargo test -p rastrum-cli`. Another test checks that the
tree-sitter highlights and the Notepad++ language name every command in the
command table, and that the copies of the queries match.

= What is next
<what-is-next>
Tracked as issues: semantic tokens from the parser (so highlighting knows
variables from commands), formatting, rename, signature help, preview of
Typst documents that embed scores, a native JetBrains plugin with toolbar
buttons, publishing the VS Code extension and the tree-sitter grammar, and
#cross-link("/design/playback.typ")[playback].
