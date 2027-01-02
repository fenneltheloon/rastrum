// Rastrum's helpers for the book: engraved examples, and text from the
// engraver's own registries. The reference pages have theirs in
// `reference.typ`.
//
// Examples go through the Typst package in this repository
// (`typst/rastrum`), the same engraver and title block as `rastrum compile`,
// so their fonts, title blocks and layout are the real output.
//
// - A ```` ```rastrum ```` block is engraved under its source (see
//   `rastrum-examples`, which the page template applies).
// - `#example(..options, ```rastrum … ```)` does the same with options:
//   `fail: true` (the example is meant to produce errors; they are shown
//   instead of music), `hide-source: true`, `render: false`, `width: 170mm`
//   (line width of a snippet, default 150mm), `file: "parts/horn.ras"` (the
//   block defines a file that later examples on the page can `#include`; it
//   is shown, not engraved), `part: "horn"` (engrave the part score of the
//   part labelled `horn`), `template: "parts"`, `layout: (…)` (a layout, as a
//   table of `rastrum.toml`), and `page: true` (show whole
//   pages on the score's paper, as `rastrum compile` writes them) or
//   `page: false` (a snippet: the music cropped, as `rastrum compile --paper
//   auto`). Without `page:`, an example with a `#set page(…)` rule is shown
//   on its pages and every other example as a snippet. `pages: (1, 5)` shows
//   only those pages of a long score, and `files: (path: text)` passes files
//   for `#include` that the page does not define itself.

#import "/typst/rastrum/lib.typ" as rastrum
#import "@preview/cmarker:0.1.10"
#import "@preview/shiroa:0.4.0": cross-link, is-html-target

#let is-html = is-html-target()

/// An HTML element in HTML output, the body alone elsewhere.
#let _elem(tag, attrs: (:), body) = if is-html { html.elem(tag, attrs: attrs, body) } else { body }

/// A laid-out frame: inline SVG in HTML output.
#let _frame(body) = if is-html { html.frame(body) } else { body }

/// Files defined by `file:` examples on this page, for later `#include`s.
#let _files = state("rastrum-docs-files", (:))

/// Settings in an example that only show on a whole page: it is then drawn
/// on its paper rather than as a snippet.
#let _page-settings = ("page.size", "page.orientation", "page.width", "page.height", "page.margin", "page.page-numbers", "#set page")

/// The source of an example, as a code block. Shown as `ras`, so the show
/// rule for ```` ```rastrum ```` blocks leaves it alone.
#let _source(src) = raw(src, lang: "ras", block: true)

#let _fmt-mm(v) = {
  let r = calc.round(v * 10) / 10
  if calc.fract(r) == 0 { str(int(r)) } else { str(r) }
}

/// The pages of an engraving, each laid out as `rastrum compile` lays out
/// its pages (`engraved-document` in the package): a title page when the
/// style asks for one, the title block, the systems flowing from page to
/// page with the movements' page breaks, running headers, page numbers and
/// the copyright line. Returns an array of page contents, each the size of
/// the paper (or of the music, with `page.size: auto`). Call in `context`.
#let engraved-pages(data, scope: (:)) = {
  let st = data.style
  let p = st.page
  let args = rastrum._page-args(data)
  let (mt, mb, ml, mr) = (args.margin.top, args.margin.bottom, args.margin.left, args.margin.right)
  let gutter = data.page.at("gutter_mm", default: 0) * 1mm
  let binding = p.at("binding", default: "none")
  let sp = rastrum.staff-space-of(data)
  let part = st.at("layout", default: (:)).at("template", default: "score") == "parts"
  let border = p.at("part-name-border", default: true)
  let rules = rastrum._scope-rules(data, 0)
  // What the score's blocks of Typst define, and what they show.
  let own = scope
  let scope = rastrum.typst-scope(data, scope: own)
  let texted = data + (texts: rastrum._typst-blocks(data, own, none, paged: false))
  let tb = if p.at("title-block") { rastrum.title-block(data.header, style: st, rules: rules, scope: scope, part-name: part, border: border, fit: rastrum._title-fit(texted, scope: scope)) } else { none }
  let cw = if args.width == auto {
    let title = if tb != none { measure(text(font: rastrum._fonts(st, "body"), size: 10pt, tb)).width } else { 0pt }
    calc.max(rastrum._page-fit(texted, page-breaks: false, scope: scope).min, title)
  } else { args.width - ml - mr - if binding != "none" { gutter } else { 0pt } }
  let ch = if args.height == auto { float.inf * 1pt } else { args.height - mt - mb }
  let numbers = p.at("page-numbers")
  let pos = p.at("number-position", default: "auto")
  let top-numbers = numbers and (pos == "top" or (pos == "auto" and part))
  let bottom-numbers = numbers and not top-numbers
  let rh = p.at("running-header", default: "auto")
  let running = rh == "on" or (rh == "auto" and part)
  let field(k) = { let v = data.header.at(k, default: none); if v == none or v == "" { none } else { rastrum._field(v, scope: scope) } }
  let hs = st.text.at("header-size", default: 11) * 1pt
  let font = rastrum._fonts(st, "body")

  // The systems of each page: a page takes systems while they fit, at least
  // one, and a movement that starts on a new page breaks it.
  let n = data.systems.len()
  let mvs = data.at("movements", default: ())
  let slice(a, b) = {
    let last = b >= n
    data + (
      systems: data.systems.slice(a, b),
      movements: mvs.filter(m => last or m.first_system != b).map(m => m + (first_system: m.first_system - a)),
      // (Those of a movement go with it.)
      typst: data.at("typst", default: ()).filter(t => "defs" in t or "movement" in t or (t.at("place", default: none) == "start" and a == 0) or last),
    )
  }
  let body(a, b, first) = block(width: cw, {
    set text(font: font, size: 10pt)
    // (The book's theme centres frames; a short last system starts at the left.)
    set align(left)
    if first and tb != none { tb }
    rastrum.render-systems(slice(a, b), scope: own, divider-outset: calc.min(ml, mr) / 2)
  })
  let fits(a, b, first) = measure(body(a, b, first)).height <= ch
  let breaks-before(i) = mvs.any(m => m.first_system == i and m.start in ("page", "odd-page"))
  // Pages whose systems move apart to fill them come from the package.
  let filled = ch != float.inf * 1pt and rastrum._plans-pages(data) and st.layout.template != "blank"
  let pages = if filled {
    rastrum.render-systems(data, page-breaks: true, split: true, scope: own, divider-outset: calc.min(ml, mr) / 2, title: tb)
      .enumerate()
      .map(((k, music)) => block(width: cw, height: ch, { set align(left); if k == 0 { tb }; music }))
  } else { () }
  let a = 0
  while not filled and (a < n or pages.len() == 0) {
    let first = pages.len() == 0
    let b = calc.min(a + 1, n)
    while b < n and not breaks-before(b) and fits(a, b + 1, first) { b += 1 }
    // A system that ends inside a bar stays on the page of the next.
    while b < n and b - 1 > a and data.systems.at(b - 1).at("keep_with_next", default: false) { b -= 1 }
    pages.push(body(a, b, first))
    a = b
  }

  // How the pages face, as `engraved-document` works it out.
  let count = pages.len()
  let side = p.at("first-side", default: "auto")
  let side = if side == "auto" { if count >= 2 and calc.even(count) { "left" } else { "right" } } else { side }
  let tp = p.at("title-page", default: "auto")
  let title = tp == "on" or (tp == "auto" and binding != "none" and side == "left")
  let lead = if binding == "none" { if title { 1 } else { 0 } } else if side == "left" { 1 } else if title { 2 } else { 0 }
  let m = (first: lead + 1, last: lead + count, side: side, binding: binding, title: title, lead: lead)

  let sheet(num, content, header: none, footer: none) = {
    set text(font: font, size: 10pt)
    let s = rastrum._side(num, m)
    let (l, r) = if binding == "none" { (ml, mr) } else if s == "right" { (ml + gutter, mr) } else { (mr, ml + gutter) }
    let page = block(width: cw, height: if ch == float.inf * 1pt { auto } else { ch }, content)
    let framed = box(inset: (top: mt, bottom: mb, left: l, right: r), fill: white, page)
    if header == none and footer == none { return framed }
    box(fill: white, {
      framed
      if header != none { place(top + left, dx: l, box(width: cw, height: mt * 0.7, align(bottom, header))) }
      if footer != none { place(bottom + left, dx: l, box(width: cw, height: mb * 0.7, align(top, footer))) }
    })
  }
  let out = ()
  if lead >= 1 {
    out.push(sheet(1, if title { rastrum.title-page(data.header, style: st, rules: rules, scope: scope, border: border) }))
  }
  if lead >= 2 { out.push(sheet(2, none)) }
  for (k, music) in pages.enumerate() {
    let num = lead + k + 1
    let s = rastrum._side(num, m)
    let header = if num > m.first {
      let no = if top-numbers { text(size: hs, rastrum.styled("page-number", str(num), rules, scope: scope)) } else { [] }
      let words = (field("instrument"), field("title")).filter(x => x != none)
      let middle = if running and words.len() > 0 { text(size: hs * 0.8, rastrum.styled("running-header", words.join([ – ]), rules, scope: scope)) } else { [] }
      set text(top-edge: "cap-height", bottom-edge: "baseline")
      grid(columns: (1fr, auto, 1fr), align(left, if s == "left" { no }), align(center, middle), align(right, if s == "right" { no }))
    }
    let footer = if num == m.first {
      let c = data.header.at("copyright", default: "")
      if c != "" and c != none { align(center, text(size: 8pt, rastrum.styled("copyright", rastrum._field(c, scope: scope), rules, scope: scope))) }
    } else if bottom-numbers {
      align(center, text(size: 9pt, rastrum.styled("page-number", str(num), rules, scope: scope)))
    }
    out.push(sheet(num, music, header: header, footer: footer))
  }
  if binding == "booklet" {
    for i in range(calc.rem(4 - calc.rem(out.len(), 4), 4)) { out.push(sheet(out.len() + 1, none)) }
  }
  out
}

/// The diagnostics of an example, as the command line draws them.
#let _diagnostics(text) = {
  if is-html { html.elem("pre", attrs: (class: "rastrum-diagnostics"), text) } else { block(fill: rgb("#fff4f4"), inset: 8pt, raw(text, block: true)) }
}

/// An engraved example: its source, then the music (or, with `fail: true`,
/// its errors). See the top of this file for the options.
#let example(
  source,
  fail: false,
  hide-source: false,
  render: true,
  width: 150mm,
  file: none,
  part: none,
  template: none,
  layout: none,
  page: auto,
  pages: auto,
  files: (:),
) = context {
  let src = if type(source) == content and source.has("text") { source.text } else { str(source) }
  let files = _files.get() + files
  if file != none {
    _files.update(f => f + ((file): src))
    _elem("div", attrs: (class: "rastrum-file"), raw(file))
    _source(src)
    return
  }
  if not hide-source { _source(src) }
  if not render { return }
  let page = if page == auto { _page-settings.any(k => src.contains(k)) } else { page }
  // A snippet is `rastrum compile --paper auto` that breaks at the width of
  // the book; a page example is plain `rastrum compile`, on the score's own paper.
  let style = if page { (:) } else { ("page.size": "auto", "page.auto-width": rastrum._mm(width)) }
  let opts = (style: style, part: part, template: template, layout: layout, files: files, document-fonts: false)
  // Straight to the plugin: a file the page does not define is an error the
  // example shows, as the command line shows it.
  let o = (style: style, name: "score.ras", typst: rastrum._typst-host())
  if part != none { o.insert("part", part) }
  if template != none { o.insert("template", template) }
  if layout != none { o.insert("layout", layout) }
  let report = json(rastrum._plugin().diagnose(bytes(src), bytes(json.encode(o)), bytes(json.encode(files))))
  if fail {
    assert(not report.ok, message: "example marked `fail: true` engraved without errors:\n" + src)
    _diagnostics(report.text)
    return
  }
  assert(report.ok, message: "example failed to engrave:\n" + src + "\n" + report.text)
  let data = rastrum.engrave-measured(src, ..opts)
  let sheets = engraved-pages(data)
  if page {
    let shown = if pages == auto { sheets } else { pages.map(n => sheets.at(n - 1)) }
    _elem("div", attrs: (class: "rastrum-pages"), shown.map(s => _elem("figure", attrs: (class: "rastrum-page"), _frame(s))).join())
    let size = data.style.page.size
    let (w, h) = (data.page.width_mm, data.page.height_mm)
    let dims = if w != none and h != none { _fmt-mm(w) + " × " + _fmt-mm(h) + " mm" } else if w != none { _fmt-mm(w) + " mm wide" } else { "fitted to the music" }
    let named = if size == "" or size.contains(" ") { [] } else { [#raw(size) · ] }
    let count = sheets.len()
    _elem("div", attrs: (class: "rastrum-paper"), [#named#dims · #if pages != auto and pages.len() < count [page#if pages.len() > 1 [s] #pages.map(str).join(", ", last: " and ") of #count] else [#count page#if count != 1 [s]]])
  } else {
    _elem("div", attrs: (class: "rastrum-output"), sheets.map(_frame).join())
  }
  if report.text != "" { _diagnostics(report.text) }
}

/// Engrave every ```` ```rastrum ```` block under its source, and remember
/// the files `file:` examples define. Applied by the page template.
#let rastrum-examples(body) = {
  show raw.where(lang: "rastrum", block: true): it => example(it.text)
  // The theme gives a heading the id `label-<its text>`; a link from another
  // page (`cross-link(…, reference: <rests>)`) goes to `#label-rests`.
  show heading: it => if is-html and it.has("label") {
    html.elem("span", attrs: (id: "label-" + str(it.label)))
    it
  } else { it }
  // A new page starts without files.
  _files.update((:))
  body
}

// ---------------------------------------------------------------------------
// Text and tables from the engraver's registries.

/// Markdown from the engraver's registries (descriptions, explanations), as
/// Typst. Links to `.md` pages become links between the book's pages.
#let md(text) = {
  // A link to another page (`../layout/pages.md#margins`) becomes a link
  // between the book's pages.
  let page-link(dest, body) = {
    let m = dest.match(regex("^(?:\.\./)?([a-z-]+/)?([a-z0-9-]+)\.md(?:#([a-z0-9-]+))?$"))
    if m == none { return link(dest, body) }
    let (dir, name, frag) = m.captures
    cross-link("/" + (if dir == none { "" } else { dir }) + name + ".typ", reference: if frag != none { label(frag) }, body)
  }
  cmarker.render(
    text,
    h1-level: 3,
    scope: (
      // Fenced examples keep their options: ```rastrum,fail is an example
      // that shows its errors.
      raw: (..args) => {
        let a = args.named()
        let lang = a.at("lang", default: none)
        if a.at("block", default: false) and lang != none and lang.starts-with("rastrum") {
          let opts = lang.split(",").slice(1)
          let part = opts.find(o => o.starts-with("part="))
          example(args.pos().first(), fail: "fail" in opts, part: if part != none { part.slice(5) })
        } else if is-html and not a.at("block", default: false) {
          // As plain HTML: the references have thousands of these, and the
          // theme's own inline code is drawn twice, once for each theme.
          html.elem("code", args.pos().first())
        } else {
          raw(..args)
        }
      },
      link: page-link,
    ),
  )
}

/// A table with a header row.
#let _table(columns, header, rows) = table(
  columns: columns,
  table.header(..header.map(h => strong(h))),
  ..rows.flatten(),
)

/// The built-in tuning presets, by instrument: all, or those of bowed
/// (`true`) or fretted (`false`) instruments.
#let tunings-reference(bowed: auto) = _table(3, ([Instruments], [Preset], [Strings, lowest first]), rastrum.tunings().filter(t => bowed == auto or t.bowed == bowed).map(t => (
  t.instruments.map(raw).join([, ]), raw(t.name), t.strings,
)))

/// The command line's help, as `rastrum --help` prints it (`command`: one
/// subcommand's). Kept in `docs/integration/cli-help/` by the CLI's
/// tests (`RASTRUM_UPDATE_DOCS=1 cargo test -p rastrum-cli`).
#let cli-help(command: none) = raw(read("/docs/integration/cli-help/" + if command == none { "rastrum" } else { command } + ".txt"), block: true, lang: "text")

/// The engraver's version.
#let version() = rastrum.version()

// ---------------------------------------------------------------------------
// Markup the Markdown pages had as HTML.

/// A key on the keyboard.
#let kbd(body) = _elem("kbd", body)

/// The logo, or another file of `assets/logo`, once: the drawing itself is in
/// the page, and each color is a `light-dark()` pair, so it follows the page's
/// theme. The colors come from
/// the light and the dark file, which differ in nothing else.
#let logo(
  name: "rastrum-logo-plan",
  alt: "The Rastrum logo: rows of code run into a five-nibbed staff pen and come out as engraved music, and together they draw the r of the name",
  width: 540pt,
) = {
  let prefix = name + "-"
  let file(theme) = "/assets/logo/" + name + theme + ".svg"
  if not is-html { return image(file(""), alt: alt, width: if width < 400pt { width } else { 100% }) }
  let draw(light, dark) = {
    if type(light) == str { return if light.trim() != "" { light } }
    if light.tag == "title" { return }
    let attrs = (:)
    let style = ()
    for (name, value) in light.attrs {
      // Names of the drawing's own parts, kept apart from the page's.
      let value = if name == "id" { prefix + value } else { value.replace("url(#", "url(#" + prefix) }
      attrs.insert(name, value)
      if dark.attrs.at(name) != light.attrs.at(name) { style.push(name + ": light-dark(" + value + ", " + dark.attrs.at(name) + ")") }
    }
    if light.tag == "svg" {
      attrs += (xmlns: "http://www.w3.org/2000/svg", "aria-label": alt)
      style += ("display: block", "width: 100%", "max-width: " + str(width / 0.75pt) + "px", "height: auto", "margin: 1rem 0")
    }
    if style.len() > 0 { attrs.insert("style", style.join("; ")) }
    html.elem(light.tag, attrs: attrs, light.children.zip(dark.children, exact: true).map(((l, d)) => draw(l, d)).join())
  }
  draw(xml(file("")).first(), xml(file("-dark")).first())
}

/// A section that opens on a click, under its summary.
#let details(summary: none, body) = if is-html {
  html.elem("details", html.elem("summary", summary) + body)
} else {
  block(strong(summary) + body)
}

/// A quoted block (`> …` in Markdown).
#let blockquote(body) = quote(block: true, body)
