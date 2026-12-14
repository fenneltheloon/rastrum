// Rastrum — music engraving for Typst.
//
// Quick start:
//
//   #import "@local/rastrum:0.1.0": score
//   #score(```rastrum
//     #key(g, major)
//     #time(3/4)
//     #part(violin)[ d4 g,8 a b c | d4 g, g | ]
//   ```)
//
// The engraver runs as a WebAssembly plugin and returns one SVG per system.
// Text (lyrics, chord symbols, names, tempo marks…) is typeset by Typst, so
// fonts come from the score's style (`text.font`, Noto Serif by default) or
// from the `font:` argument.
//
// Every engraving setting can be changed with `style:` — a dictionary with
// dotted keys (`("beams.thickness": 0.6)`) or nested groups
// (`(beams: (thickness: 0.6))`). See the style reference in the documentation.

// The plugin is loaded on first use (Typst caches it), so modules that only
// need `render-systems` work without the WebAssembly file.
#let _plugin() = plugin("rastrum.wasm")

/// Extra `text()` arguments per text role. Roles: lyric, chord, name, tempo,
/// expression (staff text), system-text, measure-number, rehearsal, tuplet, ottava, volta, label, tab (fret numbers), tuning (tuning and capo labels).
#let default-styles = (
  lyric: (:),
  chord: (weight: "regular"),
  name: (:),
  tempo: (:),
  expression: (:),
  system-text: (:),
  measure-number: (:),
  rehearsal: (:),
  ottava: (:),
  volta: (:),
  label: (:),
  tab: (:),
  tuning: (:),
)

#let _to-string(source) = {
  if type(source) == str { source }
  else if type(source) == content and source.has("text") { source.text }
  else if type(source) == bytes { str(source) }
  else { panic("rastrum: expected a string or raw block, got " + str(type(source))) }
}

#let _mm(len) = if type(len) == length { str(len / 1mm) + "mm" } else { str(len) }

/// Gather every file the score includes. Typst plugins cannot read files, so
/// `loader` (usually `path => read(path)`, written in *your* file so paths
/// resolve next to it) is called for each missing include until none remain.
#let load-includes(source, loader: none, files: (:)) = {
  let src = _to-string(source)
  let files = files
  for _ in range(64) {
    let missing = json(_plugin().missing(bytes(src), bytes(json.encode(files))))
    if missing.len() == 0 { break }
    if loader == none {
      panic("rastrum: this score includes " + missing.map(m => "\"" + m + "\"").join(", ") + "; pass `loader: path => read(path)`")
    }
    for p in missing { files.insert(p, loader(p)) }
  }
  files
}

/// Run the engraver and return its raw output as a dictionary:
/// `(width, systems: ((width, height, svg, texts, staves, measures, dynamics), ..),
///   header, parts, page, style, diagnostics)`.
///
/// - width: system width in staff spaces (overrides everything else).
/// - line-width: system width as a length; the staff size comes from the style.
/// - style: style overrides (dotted keys or nested dictionaries).
/// - transpose: "written" or "concert".
/// - parts: only engrave these parts, as a smaller full score (labels, indices or names).
/// - part: engrave the part score of the part with this label (`"violin1"`):
///   the score's `#parts[ … ]` settings apply and its cues are drawn.
/// - template: "parts" engraves the whole source with the part-score template,
///   as for a file that holds or includes the parts several players share;
///   "score" (the default) with the score template.
/// - movements: in a work with movements, engrave only these, by handle
///   (`"adagio"`) or number from 1: `movements: ("adagio", 3)`.
/// - loader / files: for scores that `include` other files.
/// - name: the file name errors show for the score (`"song.ras"`); errors
///   are drawn as rustc draws them, with the line of the score and help.
#let engrave(
  source,
  width: none,
  line-width: none,
  style: (:),
  transpose: none,
  parts: none,
  part: none,
  template: none,
  movements: none,
  loader: none,
  files: (:),
  name: none,
) = {
  let src = _to-string(source)
  let files = load-includes(src, loader: loader, files: files)
  let opts = (style: style)
  if name != none { opts.insert("name", str(name)) }
  if width != none { opts.insert("width", float(width)) }
  if line-width != none { opts.insert("line-width-mm", line-width / 1mm) }
  if transpose != none { opts.insert("transpose", transpose) }
  if parts != none { opts.insert("parts", parts.map(str)) }
  if part != none { opts.insert("part", str(part)) }
  if template != none { opts.insert("template", str(template)) }
  if movements != none { opts.insert("movements", movements.map(str)) }
  json(_plugin().render(bytes(src), bytes(json.encode(opts)), bytes(json.encode(files))))
}

/// Diagnostics (errors and warnings) for a score, without engraving it.
#let check(source, loader: none, files: (:)) = {
  let src = _to-string(source)
  let files = load-includes(src, loader: loader, files: files)
  json(_plugin().check(bytes(src), bytes(json.encode(files))))
}

/// Labels of the parts that get a part score, in score order: every part, or
/// those named by the score's `#parts(@a, @b)[…]` blocks.
#let part-labels(source, loader: none, files: (:)) = {
  let src = _to-string(source)
  let files = load-includes(src, loader: loader, files: files)
  json(_plugin().part_scores(bytes(src), bytes(json.encode(files))))
}

/// Titles of the movements of a work, in order (`none` for a movement without
/// a name). Empty for a work without `movement` blocks.
#let movement-titles(source, loader: none, files: (:)) = {
  let src = _to-string(source)
  let files = load-includes(src, loader: loader, files: files)
  json(_plugin().movement_titles(bytes(src), bytes(json.encode(files))))
}

/// The explanation of a diagnostic code (`"E0006"`): `(code, title,
/// explanation)`; with no code, every code.
#let explain(code: "") = json(_plugin().explain(bytes(code)))

/// Every style setting with its type, default and description.
#let style-docs() = json(_plugin().style_docs())

/// Every music command with its arguments, category and description.
#let commands() = json(_plugin().commands())

/// Every built-in instrument.
#let instruments() = json(_plugin().instruments())

/// The font list for a text role, from the engraved style (with fallbacks).
#let _fonts(st, role) = {
  let t = if st == none { (:) } else { st.at("text", default: (:)) }
  let base = t.at("font", default: "Noto Serif")
  let special = if role == "lyric" { t.at("lyric-font", default: "") } else if role == "chord" { t.at("chord-font", default: "") } else if role == "tab" { t.at("tab-font", default: "Noto Sans") } else { "" }
  let first = if special != "" { special } else { base }
  if role == "tab" {
    (first, "Noto Sans", "DejaVu Sans", base, "Noto Serif", "Libertinus Serif")
  } else {
    (first, base, "Noto Serif", "Libertinus Serif", "New Computer Modern")
  }
}

/// A dynamic for markup text (`#p`), from the system's `dynamics`, at the
/// score's staff space so it matches the dynamics on the staves.
#let _inline-dynamic(g, sp) = {
  // The ink may hang past the origin and the advance (the tail of a `p`):
  // place it there and keep the advance for the text after it.
  h(g.left * sp)
  // A zero-height box on the baseline, so the glyph does not change the
  // line's height (text items are placed by their baseline).
  box(width: g.ink * sp, height: 0pt, place(top + left, dy: -g.ascent * sp,
    image(bytes(g.svg), format: "svg", width: g.ink * sp, height: (g.ascent + g.descent) * sp)))
  h((g.width - g.left - g.ink) * sp)
}

#let _text-item(t, sp, styles, font, st, dynamics: (:)) = {
  let style = if t.style == "italic" or t.style == "bold-italic" { "italic" } else { "normal" }
  let weight = if t.style == "bold" or t.style == "bold-italic" { "bold" } else { "regular" }
  let extra = styles.at(t.role, default: (:))
  let args = (size: t.size * sp, style: style, weight: weight, top-edge: "baseline", bottom-edge: "baseline")
  args.insert("font", if font != auto { font } else { _fonts(st, t.role) })
  for (k, v) in extra { args.insert(k, v) }
  // Staff and system text is Typst markup, with its own `text()` arguments.
  let markup = t.at("markup", default: false)
  let own = t.at("args", default: "")
  if own != "" { for (k, v) in eval("(" + own + ",)") { args.insert(k, v) } }
  let scope = (:)
  for (name, g) in dynamics { scope.insert(name, _inline-dynamic(g, sp)) }
  let body = text(..args, if markup { eval(t.text, mode: "markup", scope: scope) } else { t.text })
  if t.anchor == "start" {
    place(top + left, dx: t.x * sp, dy: t.y * sp, body)
  } else {
    context {
      let w = measure(body).width
      let dx = if t.anchor == "middle" { t.x * sp - w / 2 } else { t.x * sp - w }
      place(top + left, dx: dx, dy: t.y * sp, body)
    }
  }
}

/// Render one engraved system as a block. `style` is the engraving's `style`
/// entry (used for fonts).
#let render-system(sys, staff-space: 1.75mm, styles: default-styles, font: auto, style: none) = {
  let sp = staff-space
  box(width: sys.width * sp, height: sys.height * sp, {
    place(top + left, image(bytes(sys.svg), format: "svg", width: sys.width * sp, height: sys.height * sp))
    for t in sys.texts { _text-item(t, sp, styles, font, style, dynamics: sys.at("dynamics", default: (:))) }
  })
}

/// The staff space an engraving was made for.
#let staff-space-of(data) = data.page.staff_space_mm * 1mm

/// The heading of a movement: number and name, its own header fields, and
/// for a tacet movement the word *tacet*.
#let movement-heading(m, style: none, font: auto) = {
  let f = if font != auto { font } else { _fonts(style, "title") }
  set text(font: f)
  let al = if m.heading_align == "center" { center } else { left }
  let size = m.heading_size * 1pt
  let hd = m.header
  block(above: 0pt, below: 0.8em, {
    if m.tacet {
      align(al, [#text(size: size, weight: "bold", m.heading) #h(0.6em) #text(size: size * 0.9, style: "italic", m.tacet_text)])
    } else if m.heading != "" {
      align(al, text(size: size, weight: "bold", m.heading))
    }
    if "subtitle" in hd { align(al, text(size: size * 0.8, hd.subtitle)) }
    let l = ("poet", "lyricist").filter(k => k in hd).map(k => text(style: "italic", size: size * 0.7, hd.at(k)))
    let r = ("composer", "arranger").filter(k => k in hd).map(k => text(size: size * 0.7, hd.at(k)))
    if l.len() + r.len() > 0 {
      grid(columns: (1fr, 1fr), align(left, l.join(linebreak())), align(right, r.join(linebreak())))
    }
    if m.tacet_list != none { align(al, text(size: size * 0.7, style: "italic", m.tacet_list)) }
  })
}

/// Render the systems of an engraving (as returned by `engrave`).
/// `staff-space` and `system-gap` default to the engraving's style.
///
/// In a work with movements, each movement starts with its heading
/// (`headings: false` leaves them out) and, with `page-breaks: true`, on a new
/// page where its `movements.start` setting says so.
#let render-systems(data, staff-space: auto, system-gap: auto, styles: default-styles, font: auto, page-breaks: false, headings: true) = {
  let sp = if staff-space == auto { staff-space-of(data) } else { staff-space }
  let gap = if system-gap == auto { data.style.page.at("system-gap") * sp } else { system-gap }
  let mvs = data.at("movements", default: ())
  let n = data.systems.len()
  for i in range(n + 1) {
    let starting = mvs.filter(m => m.first_system == i)
    let lead = none
    for m in starting {
      if page-breaks and m.start == "page" { pagebreak(weak: true) }
      else if page-breaks and m.start == "odd-page" { pagebreak(weak: true, to: "odd") }
      else if m.start != "none" { v(m.gap * sp, weak: true) }
      if m.systems == 0 {
        if headings { movement-heading(m, style: data.style, font: font) }
      } else {
        lead = m
      }
    }
    if i < n {
      let sys = data.systems.at(i)
      block(breakable: false, above: if i == 0 or lead != none { 0pt } else { gap }, below: 0pt, {
        if lead != none and headings { movement-heading(lead, style: data.style, font: font) }
        render-system(sys, staff-space: sp, styles: styles, font: font, style: data.style)
      })
      for m in mvs.filter(m => m.systems > 0 and m.first_system + m.systems - 1 == i and m.attacca != none) {
        block(width: sys.width * sp, above: 0.4em, below: 0pt, align(right, text(style: "italic", size: 10pt, m.attacca)))
      }
    }
  }
}

/// Typeset a title block from the score's header fields. Sizes come from the
/// style (`text.title-size`, `text.subtitle-size`, `text.header-size`, in pt).
#let title-block(header, style: none, font: auto) = {
  let ts = if style == none { (:) } else { style.text }
  let size(k, d) = ts.at(k, default: d) * 1pt
  let f = if font != auto { font } else { _fonts(style, "title") }
  set text(font: f)
  let get(k) = header.at(k, default: none)
  if header.keys().filter(k => k in ("title", "subtitle", "composer", "lyricist", "poet", "arranger", "opus", "dedication", "instrument")).len() == 0 { return }
  // Lines are measured from cap height to baseline, so each gap is the
  // visible space between two lines, with no paragraph spacing added.
  let items = ()
  if get("dedication") != none {
    items.push(text(size: size("header-size", 11) * 0.85, style: "italic", get("dedication")))
  }
  if get("title") != none {
    if items.len() > 0 { items.push(size("title-size", 22) * 0.55) }
    items.push(text(size: size("title-size", 22), weight: "bold", get("title")))
  }
  if get("subtitle") != none {
    if items.len() > 0 { items.push(size("subtitle-size", 14) * 0.85) }
    items.push(text(size: size("subtitle-size", 14), get("subtitle")))
  }
  if items.len() > 0 {
    set text(top-edge: "cap-height", bottom-edge: "baseline")
    align(center, stack(dir: ttb, ..items))
  }
  let left-col = (get("lyricist"), get("poet"), get("instrument")).filter(x => x != none)
  let right-col = (get("composer"), get("arranger"), get("opus")).filter(x => x != none)
  if left-col.len() + right-col.len() > 0 {
    v(0.4em)
    set text(size: size("header-size", 11))
    grid(columns: (1fr, 1fr),
      align(left, left-col.map(x => text(style: "italic", x)).join(linebreak())),
      align(right, right-col.join(linebreak())),
    )
  }
  v(1.2em)
}

/// Engrave and place a score in the document, filling the available width.
///
/// - source: Rastrum source (string, raw block, or `read("file.ras")`).
/// - staff-space: distance between staff lines (rastral size); `auto` follows
///   the style (`page.staff-space`, by default chosen from the staff count).
/// - width: total width of systems; `auto` uses the available width.
/// - header: also typeset title/composer from the source's header fields.
/// - style: style overrides, e.g. `("bar-numbers.show": "all")`.
/// - loader: `path => read(path)` for scores that include other files.
#let score(
  source,
  staff-space: auto,
  width: auto,
  header: false,
  system-gap: auto,
  style: (:),
  styles: default-styles,
  font: auto,
  loader: none,
  files: (:),
  ..options,
) = {
  let src = _to-string(source)
  let files = load-includes(src, loader: loader, files: files)
  let st = style
  if staff-space != auto { st.insert("page.staff-space", _mm(staff-space)) }
  let draw(w) = {
    let data = engrave(src, line-width: w, style: st, files: files, ..options)
    if header { title-block(data.header, style: data.style, font: font) }
    // A single movement shows its heading only with `header: true`.
    let headings = header or data.at("movements", default: ()).len() > 1
    render-systems(data, system-gap: system-gap, styles: styles, font: font, headings: headings)
  }
  if width != auto {
    draw(width)
  } else {
    layout(size => {
      let w = if size.width == float.inf * 1pt { 160mm } else { size.width }
      draw(w)
    })
  }
}

/// Render ```rastrum raw blocks as scores. Use with `#show: rastrum-blocks`.
#let rastrum-blocks(body, ..args) = context {
  // Raw blocks switch to a monospace font at a smaller size; scores should use
  // the surrounding document's text style instead.
  let size = text.size
  let render(it) = {
    set text(size: size)
    score(it.text, ..args)
  }
  show raw.where(lang: "rastrum"): render
  show raw.where(lang: "ras"): render
  body
}

/// A paper name as Typst knows it.
#let _paper-name(p) = {
  let aliases = (letter: "us-letter", legal: "us-legal", tabloid: "us-tabloid", executive: "us-executive", b4: "iso-b4", b5: "iso-b5", a4: "a4", a3: "a3", a5: "a5")
  aliases.at(lower(p), default: lower(p))
}

/// Page setup for an engraving: paper size, margins and orientation from
/// `data.page` (which the style's `page.*` settings produce).
#let _page-args(data) = {
  let p = data.page
  (
    width: if p.width_mm == none { auto } else { p.width_mm * 1mm },
    height: if p.height_mm == none { auto } else { p.height_mm * 1mm },
    margin: (top: p.margin_top_mm * 1mm, bottom: p.margin_bottom_mm * 1mm, left: p.margin_left_mm * 1mm, right: p.margin_right_mm * 1mm),
  )
}

/// Typeset precomputed engraving data (from `engrave` or the `rastrum` CLI)
/// as a standalone document. The page comes from the engraving's style.
#let engraved-document(
  data,
  font: auto,
  styles: default-styles,
  system-gap: auto,
) = {
  let st = data.style
  let numbers = st.page.at("page-numbers")
  set document(title: data.header.at("title", default: none))
  set page(
    .._page-args(data),
    footer: context {
      let n = counter(page).get().first()
      if n == 1 {
        align(center, text(size: 8pt, data.header.at("copyright", default: "")))
      } else if numbers {
        align(center, text(size: 9pt, str(n)))
      }
    },
  )
  set text(font: if font != auto { font } else { _fonts(st, "body") }, size: 10pt)
  if st.page.at("title-block") { title-block(data.header, style: st, font: font) }
  render-systems(data, system-gap: system-gap, styles: styles, font: font, page-breaks: true)
}

/// A complete standalone score document: page setup, title block, systems.
/// Paper, margins and staff size follow the style (`page.size`: `"a4"` by
/// default, any paper name, `"auto"` to fit the music, or `"230mm x 305mm"`).
#let score-document(
  source,
  paper: none,
  landscape: none,
  style: (:),
  font: auto,
  loader: none,
  files: (:),
  ..options,
) = {
  let st = style
  if paper != none { st.insert("page.size", paper) }
  if landscape == true { st.insert("page.orientation", "landscape") }
  let data = engrave(source, style: st, loader: loader, files: files, ..options)
  engraved-document(data, font: font)
}

/// Every part score of a project in one document, each starting on a new page
/// with its own page setup, title block and page numbers.
///
/// - parts: the labels to typeset; `auto` for every part that gets a part score.
#let part-scores(
  source,
  parts: auto,
  paper: none,
  style: (:),
  font: auto,
  loader: none,
  files: (:),
  ..options,
) = {
  let src = _to-string(source)
  let files = load-includes(src, loader: loader, files: files)
  let labels = if parts == auto { part-labels(src, files: files) } else { parts }
  let st = style
  if paper != none { st.insert("page.size", paper) }
  for label in labels {
    counter(page).update(1)
    engraved-document(engrave(src, part: label, style: st, files: files, ..options), font: font)
  }
}
