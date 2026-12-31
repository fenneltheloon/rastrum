#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(title: "The web playground")

#link("https://sketch.rastrum-engraver.org")[sketch.rastrum-engraver.org] is the
#cross-link("/integration/desktop-editor.typ")[desktop editor], reduced to one score in a web page:
the source on the left and the engraved score on the right, redrawn as you type.
There is nothing to install.

#image("/docs/images/playground.png", alt: "The playground: the source of a minuet on the left, and the engraved score on the right")

= What it does
<what-it-does>
- The #strong[whole score] is engraved, by the same engraver as everywhere else,
  or one of its parts: choose it from the menu above the pages.
- #strong[Templates] show in place of the score while there is no music: a single staff, piano, choir,
  lead sheet, band, orchestra and more. Clear the source to see them. Choosing one copies it into the
  source, and #kbd[Tab] goes through what to fill in, such as the title.
- #strong[Completion], with what scores use most at the top, opens as you type `#`, `@` or an argument, and with
  #kbd[Ctrl+Space]. Rest the mouse on a command or a note for its documentation.
- #strong[Problems] are underlined, and listed with their fixes by the button at
  the bottom left. #kbd[F8] goes to the next one, and #kbd[Ctrl+.] fixes the one at the cursor.
- #emph[Export] downloads what is on show as PDF or PNG. Several pages of PNG
  come in one zip file.

#image("/docs/images/playground-templates.png", alt: "The playground with an empty source: cards for the templates in place of the score")

On macOS, use #kbd[⌘] for #kbd[Ctrl], except in #kbd[Ctrl+Space]. #kbd[Tab] indents;
to leave the text with the keyboard, press #kbd[Esc] and then #kbd[Tab].

= What stays with you
<what-stays-with-you>
The engraver runs in your browser. Your score is never sent anywhere, and
it is not stored: there are no saved files, and the only cookies are those
#cross-link("/design/website.typ", reference: <website-privacy>)[Cloudflare sets to tell people from bots]. So #strong[a score is
gone when you close the page]. Export it, or copy its text into a `.ras` file.

The last button in the header switches between the system's theme, the light one and the dark
one. A choice of light or dark is the only thing kept, in your own browser, until you close the tab.

= What it leaves out
<what-it-leaves-out>
- Files: there is no `#include`, no project, and no images or data read by
  #cross-link("/guide/typst-blocks.typ")[Typst code].
- Fonts: it has Bravura, Noto Serif, Noto Sans and Noto Music, not those on your computer.
- Typst code that engraves another score with the Rastrum package.
- Importing, and exporting as SVG, MusicXML or MIDI: the desktop editor and the
  command line have them.
- Going between the score and its source with a click.
- Several previews, and preferences.

= Links to a score
<links-to-a-score>
A page can link to the playground with a score in it. The source goes after
`#code=`, as base64url of its UTF-8 text:

```js
const bytes = new TextEncoder().encode('#part(flute)[ c4 d e f ]');
const code = btoa(String.fromCharCode(...bytes)).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');
const link = `https://sketch.rastrum-engraver.org/#code=${code}`;
```

Browsers do not send that part of an address to the server.

= How it is built
<how-it-is-built>
`crates/rastrum-web` is the desktop editor's engine compiled to WebAssembly:
`rastrum-cli` as a library, with Typst in it, and `rastrum-ide`. The page in
`website/sketch` is plain HTML, CSS and JavaScript, without a framework or a
bundler. It runs the engine twice, each in a worker of its own: one engraves, and the
other colours, completes and checks the text, so that typing never waits. If the
engine crashes, its worker starts a new one.

```sh
rustup target add wasm32-unknown-unknown
scripts/build-sketch.sh                              # into target/website/sketch
node website/sketch/test/engine.mjs                  # engraves and exports the examples with it
python3 -m http.server -d target/website/sketch      # http://localhost:8000
```

The build needs `clang`, and compresses the engine with `brotli` if that is installed: from 36 MB to
12 MB. Any web server can serve the folder; it has to send
`rastrum.wasm` as `application/wasm`. The engine is large, so have the server send
the compressed copy beside it, `rastrum.wasm.br`. How it is published is in #cross-link("/design/website.typ")[The website].

A new command or setting reaches the playground with the other editors: its
colours come from the Sublime syntax in the Typst package, and its completions and documentation
from the compiler's tables.
