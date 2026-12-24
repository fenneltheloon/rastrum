// Box-and-arrow diagrams, drawn with Typst's own shapes: dark on white in
// both themes, like the engraved examples.

#import "/docs/templates/rastrum.typ": is-html

#let _fills = (plain: white, engine: rgb("#cfe0ff"), typst: rgb("#d3f0e0"), note: none)
#let _ink = rgb("#1d2430")

#let _sign(n) = if n > 0 { 1 } else if n < 0 { -1 } else { 0 }

/// An arrow between two points on one row or in one column, with a label
/// beside it (vertical) or above it (horizontal).
#let _arrow(from, to, label) = {
  let (x0, y0) = from
  let (x1, y1) = to
  let (dx, dy) = (_sign(x1 - x0), _sign(y1 - y0))
  let (bx, by) = (x1 - 6 * dx, y1 - 6 * dy)
  place(line(start: (x0 * 1pt, y0 * 1pt), end: (bx * 1pt, by * 1pt), stroke: 0.9pt + _ink))
  place(polygon(
    fill: _ink,
    (x1 * 1pt, y1 * 1pt),
    ((bx + 3 * dy) * 1pt, (by + 3 * dx) * 1pt),
    ((bx - 3 * dy) * 1pt, (by - 3 * dx) * 1pt),
  ))
  if label != none {
    if dx == 0 { place(dx: (x0 + 5) * 1pt, dy: ((y0 + y1) / 2 - 6) * 1pt, text(8.5pt, label)) } else {
      place(dx: calc.min(x0, x1) * 1pt, dy: (y0 - 12) * 1pt, box(width: calc.abs(x1 - x0) * 1pt, align(center, text(8.5pt, label))))
    }
  }
}

/// A diagram, `width` by `height` points.
///
/// - alt (str): What it shows, for screen readers.
/// - groups (array): `(x, y, width, height, title)`, drawn behind the boxes.
/// - boxes (array): `(x, y, width, height, kind, title, detail)`, where
///   `kind` is `"plain"`, `"engine"`, `"typst"` or `"note"` (no box).
/// - arrows (array): `((x, y), (x, y), label)`; `label` may be `none`.
#let diagram(alt: "", width: 540, height: 300, groups: (), boxes: (), arrows: ()) = {
  let drawing = block(width: width * 1pt + 24pt, height: height * 1pt + 24pt, inset: 12pt, fill: white, breakable: false, {
    set text(font: "Noto Sans", size: 9.5pt, fill: _ink, hyphenate: false)
    set par(justify: false, leading: 0.45em, spacing: 0.5em)
    show raw: set text(font: "DejaVu Sans Mono", size: 8.5pt, fill: _ink)
    for (x, y, w, h, title) in groups {
      place(dx: x * 1pt, dy: y * 1pt, rect(width: w * 1pt, height: h * 1pt, radius: 6pt, fill: rgb("#f3f5f9"), stroke: 0.6pt + rgb("#aab3c2")))
      place(dx: x * 1pt, dy: (y + 7) * 1pt, box(width: w * 1pt, align(center, strong(title))))
    }
    for (x, y, w, h, kind, title, detail) in boxes {
      place(dx: x * 1pt, dy: y * 1pt, rect(width: w * 1pt, height: h * 1pt, radius: 4pt, inset: 4pt, fill: _fills.at(kind), stroke: if kind != "note" { 0.9pt + _ink }, align(center + horizon, {
        title
        linebreak()
        text(8.5pt, detail)
      })))
    }
    for (from, to, label) in arrows { _arrow(from, to, label) }
  })
  if is-html {
    html.elem("div", attrs: (class: "rastrum-output rastrum-diagram", role: "img", "aria-label": alt), html.frame(drawing))
  } else { drawing }
}
