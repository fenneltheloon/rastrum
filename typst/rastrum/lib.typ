// Rastrum — music engraving for Typst.
//
// Quick start:
//
//   #import "@local/rastrum:0.1.0": score
//   #score(```rastrum
//     key g major
//     time 3/4
//     part violin { d4 g,8 a b c | d4 g, g | }
//   ```)
//
// The engraver runs as a WebAssembly plugin and returns one SVG per system.
// Text (lyrics, chord symbols, names, tempo marks…) is typeset by Typst with
// your document's fonts, so `set text(...)` rules apply to it.

// The plugin is loaded on first use (Typst caches it), so modules that only
// need `render-systems` work without the WebAssembly file.
#let _plugin() = plugin("rastrum.wasm")

/// Default text styling per role. Each value is a dictionary of `text()`
/// arguments; sizes are given by the engraver in staff spaces.
#let default-styles = (
  lyric: (:),
  chord: (weight: "regular"),
  name: (:),
  tempo: (:),
  expression: (:),
  measure-number: (:),
  rehearsal: (:),
  ottava: (:),
  volta: (:),
)

#let _to-string(source) = {
  if type(source) == str { source }
  else if type(source) == content and source.has("text") { source.text }
  else if type(source) == bytes { str(source) }
  else { panic("rastrum: expected a string or raw block, got " + str(type(source))) }
}

/// Run the engraver and return its raw output as a dictionary:
/// `(width, systems: ((width, height, svg, texts, staves, measures), ..), header, parts, diagnostics)`.
/// Useful for building custom layouts on top of the engraver.
#let engrave(
  source,
  width: 100.0,
  transpose: none,
  parts: none,
  spacing: 1.0,
  staff-gap: 6.0,
  instrument-names: true,
  measure-numbers: true,
  ragged-last: none,
  condense-rests: none,
) = {
  let opts = (
    width: width,
    spacing: spacing,
    staff-gap: staff-gap,
    instrument-names: instrument-names,
    measure-numbers: measure-numbers,
  )
  if transpose != none { opts.insert("transpose", transpose) }
  if parts != none { opts.insert("parts", parts.map(str)) }
  if ragged-last != none { opts.insert("ragged-last", ragged-last) }
  if condense-rests != none { opts.insert("condense-rests", condense-rests) }
  json(_plugin().render(bytes(_to-string(source)), bytes(json.encode(opts))))
}

#let _text-item(t, sp, styles, font) = {
  let style = if t.style == "italic" or t.style == "bold-italic" { "italic" } else { "normal" }
  let weight = if t.style == "bold" or t.style == "bold-italic" { "bold" } else { "regular" }
  let extra = styles.at(t.role, default: (:))
  let args = (size: t.size * sp, style: style, weight: weight, top-edge: "baseline", bottom-edge: "baseline")
  if font != auto { args.insert("font", font) }
  for (k, v) in extra { args.insert(k, v) }
  let body = text(..args, t.text)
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

/// Render one engraved system as a block.
#let render-system(sys, staff-space: 1.75mm, styles: default-styles, font: auto) = {
  let sp = staff-space
  box(width: sys.width * sp, height: sys.height * sp, {
    place(top + left, image(bytes(sys.svg), format: "svg", width: sys.width * sp, height: sys.height * sp))
    for t in sys.texts { _text-item(t, sp, styles, font) }
  })
}

/// Render the systems of an engraving (as returned by `engrave`).
#let render-systems(data, staff-space: 1.75mm, system-gap: 1.2em, styles: default-styles, font: auto) = {
  for (i, sys) in data.systems.enumerate() {
    block(breakable: false, above: if i == 0 { 0pt } else { system-gap }, below: 0pt,
      render-system(sys, staff-space: staff-space, styles: styles, font: font))
  }
}

/// Typeset a title block from the score's header fields.
#let title-block(header) = {
  let get(k) = header.at(k, default: none)
  align(center, {
    if get("dedication") != none { text(size: 0.9em, style: "italic", get("dedication")); v(0.3em) }
    if get("title") != none { text(size: 2em, weight: "bold", get("title")) }
    if get("subtitle") != none { v(0.1em); text(size: 1.25em, get("subtitle")) }
  })
  let left-col = (get("lyricist"), get("poet"), get("instrument")).filter(x => x != none)
  let right-col = (get("composer"), get("arranger"), get("opus")).filter(x => x != none)
  if left-col.len() + right-col.len() > 0 {
    v(0.4em)
    grid(columns: (1fr, 1fr),
      align(left, left-col.map(x => text(style: "italic", x)).join(linebreak())),
      align(right, right-col.join(linebreak())),
    )
  }
  v(0.8em)
}

/// Engrave and place a score in the document, filling the available width.
///
/// - source: Rastrum source (string, raw block, or `read("file.ras")`).
/// - staff-space: distance between staff lines (rastral size). 1.75mm ≈ a 7mm staff.
/// - width: total width of systems; `auto` uses the available width.
/// - header: also typeset title/composer from the source's header fields.
#let score(
  source,
  staff-space: 1.75mm,
  width: auto,
  header: false,
  system-gap: 1.2em,
  styles: default-styles,
  font: auto,
  ..options,
) = {
  let src = _to-string(source)
  let draw(w) = {
    let data = engrave(src, width: w / staff-space, ..options)
    if header { title-block(data.header) }
    render-systems(data, staff-space: staff-space, system-gap: system-gap, styles: styles, font: font)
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
  let font = text.font
  let size = text.size
  let render(it) = {
    set text(font: font, size: size)
    score(it.text, ..args)
  }
  show raw.where(lang: "rastrum"): render
  show raw.where(lang: "ras"): render
  body
}

/// A complete standalone score document: page setup, title block, systems.
#let score-document(
  source,
  paper: "a4",
  margin: (x: 15mm, top: 15mm, bottom: 18mm),
  staff-space: auto,
  font: ("Libertinus Serif", "New Computer Modern"),
  page-numbers: true,
  ..options,
) = {
  let src = _to-string(source)
  let probe = engrave(src, width: 60.0, ..options)
  let data-header = probe.header
  if staff-space == auto {
    let n = if probe.systems.len() > 0 { probe.systems.first().staves.len() } else { 1 }
    staff-space = if n <= 4 { 1.75mm } else if n <= 8 { 1.5mm } else if n <= 14 { 1.25mm } else { 1.1mm }
  }
  set document(title: data-header.at("title", default: none))
  set page(
    paper: paper,
    margin: margin,
    numbering: if page-numbers { "1" } else { none },
    number-align: center,
    footer: context {
      let n = counter(page).get().first()
      if n == 1 {
        align(center, text(size: 8pt, data-header.at("copyright", default: "")))
      } else if page-numbers {
        align(center, text(size: 9pt, str(n)))
      }
    },
  )
  set text(font: font, size: 10pt)
  title-block(data-header)
  score(src, staff-space: staff-space, ..options)
}

/// Typeset precomputed engraving data (e.g. produced by the `rastrum` CLI) as a
/// standalone document.
#let engraved-document(
  data,
  paper: "a4",
  flipped: false,
  margin: (x: 15mm, top: 15mm, bottom: 18mm),
  staff-space: 1.75mm,
  font: ("Libertinus Serif", "New Computer Modern"),
  page-numbers: true,
  system-gap: 1.2em,
) = {
  set document(title: data.header.at("title", default: none))
  set page(
    paper: paper,
    flipped: flipped,
    margin: margin,
    footer: context {
      let n = counter(page).get().first()
      if n == 1 {
        align(center, text(size: 8pt, data.header.at("copyright", default: "")))
      } else if page-numbers {
        align(center, text(size: 9pt, str(n)))
      }
    },
  )
  set text(font: font, size: 10pt)
  title-block(data.header)
  render-systems(data, staff-space: staff-space, system-gap: system-gap)
}
