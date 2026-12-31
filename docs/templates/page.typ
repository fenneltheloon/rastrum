// The template of every page of the book: shiroa's Starlight theme for the
// web (`--mode static-html`), with Rastrum's engraved examples.
//
// Started from `shiroa init`'s template.

#import "@preview/shiroa:0.4.0": get-page-width, is-html-target, is-pdf-target, is-web-target, plain-text, templates
#import templates: *
#import "/docs/templates/rastrum.typ": rastrum-examples

#let is-html-target = is-html-target()
#let is-pdf-target = is-pdf-target()
#let is-web-target = is-web-target()
#let sys-is-html-target = ("html" in dictionary(std))
#let page-width = get-page-width()

// Colours, from the theme of `shiroa init`.
#let themes = theme-box-styles-from(toml("theme-style.toml"), read: it => read(it))
#let (default-theme: (style: theme-style, is-dark: is-dark-theme, is-light: is-light-theme, main-color: main-color, dash-color: dash-color, code-extra-colors: code-extra-colors)) = themes
#let theme-box = theme-box.with(themes: themes)

#let main-font = ("Noto Serif", "Libertinus Serif")
#let code-font = ("DejaVu Sans Mono",)
#let main-size = if is-web-target { 16pt } else { 10.5pt }
#let heading-sizes = if is-web-target { (2, 1.5, 1.17, 1, 0.83).map(it => it * main-size) } else { (26pt, 22pt, 14pt, 12pt, main-size) }
#let list-indent = 0.5em

// Engraved examples: the pages `rastrum compile` writes, always black on
// white, even in the dark theme. A snippet (`--paper auto`) is its own small
// page, margins included; a whole-page example is drawn as sheets of paper.
// Click a sheet to see it full width.
#let extra-css = read("rastrum.css")
#let extra-js = read("rastrum.js")

/// The icon of the site, as on the website's other pages. It is written into
/// each page, so the book has it wherever it is put, also without a network.
#let favicon() = {
  let svg = read("/assets/logo/rastrum-icon.svg").trim()
  for (char, code) in (("%", "%25"), ("#", "%23"), ("\"", "%22"), ("<", "%3C"), (">", "%3E"), (" ", "%20")) { svg = svg.replace(char, code) }
  html.elem("link", attrs: (rel: "icon", type: "image/svg+xml", href: "data:image/svg+xml," + svg))
}

/// The rest of the website, and GitHub. A phone has no room for the first two.
#let social-links(github: none, discord: none) = {
  let text-link(label) = html.elem("span", attrs: (class: "site-link", "aria-hidden": "true"), label)
  ((href: "https://rastrum-engraver.org", label: "Website", icon: text-link("Website")),)
  ((href: "https://sketch.rastrum-engraver.org", label: "Playground", icon: text-link("Playground")),)
  if github not in (none, "") { ((href: github, label: "GitHub", icon: "github"),) }
}

/// The show rule every page uses: `#show: book-page.with(title: "…")`.
///
/// - title (str): The title of the page.
/// - description (auto, str): The description of the page, from its text
///   when `auto`.
#let project(title: "Rastrum", description: auto, authors: (), kind: "page", plain-body) = {
  set document(author: authors, title: title) if not is-pdf-target
  set page(numbering: none, number-align: center, width: page-width) if not (sys-is-html-target or is-html-target)
  set page(margin: (top: 20pt, left: 20pt, bottom: 0.5em, rest: 0pt), height: auto) if is-web-target and not is-html-target

  let common = (web-theme: "starlight")
  show: {
    import "@preview/shiroa-starlight:0.4.0": starlight
    starlight.with(
      include "/docs/book.typ",
      title: title,
      description: description,
      plain-body: plain-body,
      extra-assets: (favicon(), raw(extra-js, lang: "js")),
      social-links: social-links,
    )
  }

  set text(font: main-font, size: main-size, fill: main-color, lang: "en")
  show: markup-rules.with(..common, themes: themes, heading-sizes: heading-sizes, list-indent: list-indent, main-size: main-size)
  show: equation-rules.with(..common, theme-box: theme-box)
  show: code-block-rules.with(..common, themes: themes, code-font: code-font)
  show: rastrum-examples
  // Rastrum's own grammar, generated from the editors' (see the package).
  set raw(syntaxes: read("/typst/rastrum/rastrum.sublime-syntax", encoding: none))
  set par(justify: true)

  // The book's own styles are in the page itself, not among the theme's
  // assets, so a page never shows without them.
  if is-html-target { html.elem("style", extra-css) }
  plain-body
}

#let part-style = heading
