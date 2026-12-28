#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "Live preview and incremental compilation")

Rastrum recompiles a score fast enough to show it as you type. `rastrum preview` serves a page in your browser that updates whenever you save, and
`rastrum watch` writes the PDF again on every change. Both keep one process
running, so each recompilation reuses everything the edit did not affect.

= `rastrum preview`
<rastrum-preview>
```sh
rastrum preview score.ras            # http://127.0.0.1:3737
rastrum preview score.ras --open     # and open it in the browser
rastrum preview --part horn1         # the horn 1 part score of the project
rastrum preview article.typ --root . # a Typst document that embeds scores
```

The page shows every page of the score. After an edit, only the pages that
changed are rendered again, and the browser fetches only those: a page swaps
in once it has loaded, so the view never flickers or jumps. If the score has
errors, they are shown above the last good version of the score (and printed in
the terminal, with the source line marked), and the score comes back as soon as
the errors are fixed. The header shows how long the last compilation took. The
`−` and `+` buttons zoom; the zoom is remembered.

A score with no music yet, such as a new, empty file, is not an error. The
preview shows a short guide with starting points to copy into the file: one
part, or any of the templates the editors offer (piano, choir, string quartet,
lead sheet and so on). The title appears as soon as you write one, and the
guide goes away with the first part. A part with empty brackets,
`#part(flute)[ ]`, already shows its staff.

Every option of `compile` works: `--part`, `--only`, `--movement`, `--paper`,
`--set` and the rest. `--port` picks the port (default 3737, `0` for any free
one). The server listens on `127.0.0.1` only, so it is not reachable from other
computers.

#strong[Click anything] in the preview to find it in the source: a note, rest or
chord, and also what is written beside the notes. A click on a dynamic,
hairpin, slur, tie, tuplet, staff or system text, tempo or rehearsal mark,
lyric syllable, chord symbol, line (`#line`, `#sul`, `#barre`, `#ottava`),
pedal mark, harp pedals or levers, drawbars, stop jamb, volta, tuning or capo label, cue label,
instrument change, clef, key signature, meter or barline goes to the command
or mark that writes it. What nothing writes leads to the closest thing that
does: a bar number to the first note of its bar, a part's name, its opening
clef and its opening tuning to its `#part(…)`. With
`--jump <command>`, the click runs the command with `{file}`, `{line}` and
`{column}` filled in, so your editor opens there:

```sh
rastrum preview score.ras --jump "code -g {file}:{line}:{column}"     # VS Code
rastrum preview score.ras --jump "zed {file}:{line}:{column}"         # Zed
```

Inside an editor, the language server runs the preview for you and goes
further: it compiles from the editor's unsaved text, the click moves the
editor's cursor, the preview highlights what is written at the cursor (a
note, a dynamic, a clef, …) as you move it, and, if you like, the editor follows the preview as you scroll it. See
#cross-link("/integration/editors.typ")[Editors].

Any editor works: the preview follows the files on disk, so it updates when
the editor saves. Editors that save automatically after a short delay (VS
Code's `files.autoSave: afterDelay`, for one) give a preview that follows your
typing.

= `rastrum watch`
<rastrum-watch>
```sh
rastrum watch score.ras              # score.pdf, rewritten on every change
rastrum watch score.ras -o score.svg
rastrum build --watch                # the full score and every part score
```

`rastrum watch` is `rastrum compile --watch`. `--watch` (`-w`) also works on
`build` and `parts`. A PDF viewer that reloads changed files (Skim, Okular,
Zathura, SumatraPDF, VS Code's PDF preview) then shows the result. Each run
prints how long it took:

```text
compiled in 41 ms
watching 3 files (Ctrl-C to stop)
```

Changes are noticed through the operating system's file notifications, so a
recompilation starts as soon as a file is saved. The files watched are exactly
the ones the last compilation read: the main file, every file it includes, and
for a `.typ` document every file Typst read.

= In Typst
<in-typst>
In a Typst document, previewed with `typst watch` or the
#link("https://github.com/Myriad-Dreamin/tinymist")[tinymist] editor extension, the
same caches live in the Rastrum plugin. Typst keeps the plugin loaded from one
compilation to the next, so an edit draws only the systems it changes, and a
comment or whitespace change engraves nothing.
Typst itself reuses every score whose source did not change. The plugin runs as
WebAssembly, which is several times slower than the `rastrum` command, so for a
large score `rastrum preview` updates faster.

= How it is incremental
<how-it-is-incremental>
Like Typst, Rastrum compiles in phases, and the results of each are
memoized with #link("https://github.com/typst/comemo")[comemo], the incremental
computation framework Typst is built on:

#table(
  columns: 3,
  table.header([Phase], [What it does], [Reused when]),
  [Parse],
  [the project's files become a syntax tree],
  [none of the files it read changed],
  [Evaluate],
  [the syntax tree, options and style become the score, one part at a time: staves, voices, events],
  [that part's music, the style, and the meters and barlines all parts share are unchanged],
  [Layout],
  [spacing and line breaking, one movement at a time],
  [that movement's music, style and page are unchanged],
  [Drawing],
  [the notation of one system at a time],
  [the music that system shows, its spacing, its measured texts, the style and the page are unchanged],
  [Export],
  [Typst places the systems on pages and writes the PDF, SVG or PNG],
  [each system that is unchanged is reused from the last compilation],
)

When a score has text whose width the engraver cannot tell by itself (see
#cross-link("/layout/text.typ", reference: <how-text-is-set>)[How text is set]), Typst measures
that text once the layout shows which texts there are. The score is not
evaluated or spaced again for it: only the systems with a text that turned out
larger or smaller than estimated are drawn again. The one exception is a text
that must fit in its bar, such as the warning before an instrument change,
which has its movement spaced again. The measurements are memoized too.

Four things make the reuse fine-grained:

- #strong[Parts are built separately.] Editing one part builds only that part
  again, along with the parts that show cues. An edit that moves the barlines
  or the end of the whole score builds the other parts again too, as does one to
  the first part's meters, which the others line up with. A comment above the
  parts builds nothing.
- #strong[Layout is keyed by content, not position.] The layout of a movement is
  reused when its music is the same, wherever in the files it was written. A
  comment, a blank line, or an edit to another movement moves the music in the
  source but does not change it, so the movement is not laid out again.
- #strong[Each system is drawn from its own slice of the score.] When the music of
  a movement does change, the whole movement is spaced and broken into systems
  again, which is quick. Each system is then drawn from a small score with only
  the bars it shows, and what reaches in from outside them: a slur that started
  earlier, the clef and key in force, the lanes that lines share. A system whose
  slice is the same as before is reused, whatever changed around it. An edit that
  moves the line breaks or the height of a shared lane draws the systems it moves.
- #strong[Each system is its own image.] The engraver draws every system as its own
  SVG, and the systems reach Typst as separate files. A system that is the same
  as last time is the same file, so Typst reuses its decoded image and its page
  layout. Only the pages whose systems changed or moved are laid out and rendered
  again, and the preview loads only those.

Results that go unused for ten compilations are dropped, so memory stays
bounded however long the preview runs. The systems of a movement count as used
only when that movement is laid out: after more than ten compilations that left
its music alone, the next edit to it draws all of its systems once more.

== What it costs
<what-it-costs>
For the full score of `examples/passacaglia` (16 players, 200 bars, 30 systems on
10 pages; see #cross-link("/guide/large-project.typ")[A large project]), on a
cloud machine:

#table(
  columns: 4,
  table.header([], [First compile], [After editing a note], [After adding a comment]),
  [`rastrum compile`, run again each time],
  [~350 ms],
  [~350 ms],
  [~350 ms],
  [`rastrum watch` (writes the PDF)],
  [~350 ms],
  [~100 ms],
  [~75 ms],
  [`rastrum preview`],
  [~310 ms],
  [~70 ms],
  [~40 ms],
)

Typical scores are much smaller and recompile in a few tens of milliseconds.

== Making large works fast
<making-large-works-fast>
- #strong[Split a work into movements.] Each movement is laid out on its own, so an
  edit spaces and draws only in the movement it is in (see
  #cross-link("/guide/movements.typ")[Movements] and
  #cross-link("/guide/multi-file.typ")[Multi-file projects]).
- #strong[Preview one part.] `rastrum preview --part violin1` engraves one staff
  instead of the whole score.
- #strong[Preview one movement.] `rastrum preview --movement 3`.

Within one movement, only the systems an edit changes are drawn again, but the
score is still parsed and the movement spaced as a whole, so a very long
movement takes longer than a short one.
