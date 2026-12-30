#import "/docs/book.typ": book-page
#import "/docs/templates/rastrum.typ": *

#show: book-page.with(
  title: "The logo",
  description: "The Rastrum logo, its files and its accent color.",
)

A rastrum is the five-nibbed pen that rules a staff. In the logo rows of
code run into it, and come out as a staff. Together they draw the r of the
name: the pen is the stem, and the staff is the arm. The word and the music go
from a measured layout on the left to finished print on the right.

#logo()

The files are in #link("https://github.com/fenneltheloon/rastrum/tree/main/assets/logo")[`assets/logo`], all of them SVG.

#table(
  columns: 2,
  table.header([Files], [Use]),
  [`rastrum-logo-plan`], [The full wordmark, from layout to finished print. At least 420 pixels wide.],
  [`rastrum-logo`], [The same wordmark in solid ink, for medium sizes.],
  [`rastrum-long-plan`], [The r alone, with a longer staff. At least 420 pixels wide.],
  [`rastrum-long`], [The same r in solid ink, for medium sizes.],
  [`rastrum-logo-compact`], [One line, for headers and small sizes.],
  [`rastrum-mark`], [The tool alone.],
  [`rastrum-icon`], [The app icon.],
)

A name that ends in `-dark` is for dark backgrounds, `-mono` takes a single
color, and `-paper` brings its own background. The others are transparent.

= The long r
<the-long-r>
Without the word, the staff has room for the first line of "Simple Gifts". The
logo has its first three notes.

#logo(
  name: "rastrum-long-plan",
  alt: "The long r: rows of code run into a five-nibbed staff pen and come out as a staff with the first line of Simple Gifts",
)

= Accent color
<accent-color>
The code lines and the guides take one accent color. By default it is layout
blue, the color of pencil marks that do not print: `#2A74AD` on light
backgrounds, and `#7DB9E0` on dark ones and in the icon. It is the `color`
attribute of the root `<svg>` element, so that is the only value to change. In
a web page that inlines the SVG, CSS can set it:

```css
svg.rastrum-logo { color: #b0352b; }
```

The desktop editor puts its
#cross-link("/integration/desktop-editor.typ", reference: <preferences>)[accent color]
there, in `crates/rastrum-editor/src/logo.rs`. Its icons are drawn from
`rastrum-icon.svg` by `crates/rastrum-editor/packaging/icon.py`: run that again
when the icon changes.

An `<img>` keeps the color written in the file. In the `-mono` files, `color`
sets the whole logo. Ink, brass and wood stay the same with any accent.

= The book's colors
<the-books-colors>
This site takes its colors from the logo: ink on near-white paper, layout blue
for links and the current page, brass for the rule under the header, and
rosewood for text in code. They are set in `docs/templates/rastrum.css`, and in
the code themes next to it, `rastrum-light.tmTheme` and
`rastrum-dark.tmTheme`. The desktop editor reads the same two files for the
colors of its code.

= The desktop editor's backgrounds
<the-editors-backgrounds>
The desktop editor has one background throughout, and takes it from the logo:
`#F8F7F4`, the paper of the `-paper` files, in the light theme, and `#1D1E21`,
the background of `rastrum-icon`, in the dark one. They are set in
`crates/rastrum-editor/src/theme.rs`. A test there compares them with the SVG
files, so if the logo's background changes, change them too.
