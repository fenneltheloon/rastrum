// Rastrum — music engraving for Typst.
//
// Quick start:
//
//   #import "@local/rastrum:0.1.0": score
//   #score(```rastrum
//     #key(G)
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
/// expression (staff text), system-text, measure-number, rehearsal, tuplet, ottava, volta, label, tab (fret numbers), tuning (tuning and capo labels), fingering, pluck (right-hand fingers), string-number, position, barre, sul, line (text on lines), hand (r.h. / l.h.), harp-pedals (harp pedal changes), registration, manual and stops (organ marks), drawbars (drawbar registration numbers).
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
  fingering: (:),
  pluck: (:),
  string-number: (:),
  position: (:),
  barre: (:),
  sul: (:),
  line: (:),
  hand: (:),
  harp-pedals: (:),
  registration: (:),
  manual: (:),
  stops: (:),
  drawbars: (:),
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
/// `(width, systems: ((width, height, svg, texts, staves, measures, dynamics, glyphs), ..),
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
///   "lead-sheet" with the lead-sheet template (concert pitch, four bars a
///   system, no instrument names); "blank" with empty staves filling the page; "score" with the score template. `none`
///   (the default): the score's own `#set layout(template: …)`, else "score".
/// - movements: in a work with movements, engrave only these, by handle
///   (`"adagio"`) or number from 1: `movements: ("adagio", 3)`.
/// - loader / files: for scores that `include` other files.
/// - name: the file name errors show for the score (`"song.ras"`); errors
///   are drawn as rustc draws them, with the line of the score and help.
/// - music-font: a SMuFL music font to draw the music in, as the font file's
///   bytes: `read("fonts/Leland.otf", encoding: none)`. `none`: Bravura. (A
///   score that names another font with `#set music(font: …)` gets a W0013
///   warning without it: see `music-font-request`.)
/// - music-font-metadata: the font's SMuFL metadata
///   (`read("fonts/leland_metadata.json")`), or `none`.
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
  music-font: none,
  music-font-metadata: none,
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
  if music-font != none and type(music-font) != bytes {
    panic("rastrum: `music-font` is the font file's bytes: `music-font: read(\"Leland.otf\", encoding: none)`")
  }
  let as-bytes(x) = if x == none { bytes(()) } else if type(x) == bytes { x } else { bytes(x) }
  json(_plugin().render(bytes(src), bytes(json.encode(opts)), bytes(json.encode(files)), as-bytes(music-font), as-bytes(music-font-metadata)))
}

/// The music font a score names with `#set music(font: …, metadata: …)`:
/// `(font: "fonts/Leland.otf", metadata: "")`, empty strings for Bravura.
/// Typst plugins cannot read files, so read the font yourself and pass it as
/// `music-font:`.
#let music-font-request(source, style: (:), loader: none, files: (:)) = {
  let src = _to-string(source)
  let files = load-includes(src, loader: loader, files: files)
  json(_plugin().music_font(bytes(src), bytes(json.encode((style: style))), bytes(json.encode(files))))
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

/// Every element that set and show rules name, with its text roles, style
/// group, settings and default rules.
#let elements() = json(_plugin().elements())

/// Every built-in instrument.
#let instruments() = json(_plugin().instruments())

/// The font list for a text role, from the engraved style (with fallbacks).
/// Noto Music comes last, for the music symbols of Unicode (♩ ♪ ♭ ♮ ♯, 𝄞, …)
/// that the text fonts lack.
/// Role `display` is the title, subtitle and movement headings: `text.display-font`,
/// or the text font when that is empty.
#let _fonts(st, role) = {
  let t = if st == none { (:) } else { st.at("text", default: (:)) }
  let base = t.at("font", default: "Noto Serif")
  let special = if role == "lyric" { t.at("lyric-font", default: "") } else if role == "chord" { t.at("chord-font", default: "") } else if role == "tab" { t.at("tab-font", default: "Noto Sans") } else if role == "display" { t.at("display-font", default: "") } else { "" }
  let first = if special != "" { special } else { base }
  if role == "tab" {
    (first, "Noto Sans", base, "Noto Serif", "Noto Music")
  } else {
    (first, base, "Noto Serif", "Noto Sans", "Noto Music")
  }
}

/// Music symbols in text at a size that matches the text. Noto Music draws
/// the note signs ♩ ♪ ♫ ♬ at little more than x-height, and its accidentals
/// a little short of cap height; the Musical Symbols block (𝄞, 𝅘𝅥, …) is
/// drawn on a staff one em high, the convention chord-symbol glyphs follow
/// too. So: the note signs at the size of 𝅘𝅥 (a quarter note about an em tall,
/// like a metronome mark's), and every accidental with a flat as tall as a
/// chord symbol's (its top just over cap height).
#let _music-symbols(body) = {
  // One rule for both: a second regex show rule does not reach text that
  // the first has already split.
  show regex("[\u{2669}-\u{266F}\u{1D12A}-\u{1D133}]"): it => text(size: if it.text.match(regex("[\u{2669}-\u{266C}]")) != none { 1.8em } else { 1.2em }, it)
  body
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

// ── chord symbols ──
// A chord symbol's text is markup that calls these helpers (the engraver
// writes it). Lengths are in em of the chord symbol's size.

/// A music font glyph from the system's `glyphs`, at the size of the text
/// around it: a SMuFL font's em is four staff spaces.
#let _cs-glyph(g) = context {
  let u = text.size / 4
  h(g.left * u)
  box(width: g.ink * u, height: 0pt, place(top + left, dy: -g.ascent * u,
    image(bytes(g.svg), format: "svg", width: g.ink * u, height: (g.ascent + g.descent) * u)))
  h((g.width - g.left - g.ink) * u)
}

/// `body` at `scale`, its baseline raised by `dy` (negative: lowered).
#let _cs-raise(dy, scale, body) = context {
  let size = text.size
  box(baseline: -dy * size, text(size: scale * size, body))
}

/// Lines stacked from the top down at `scale`, `gap` apart, the lowest
/// baseline at `bottom`; aligned `left` or `center`.
#let _cs-stack(bottom, gap, scale, x-align, ..lines) = context {
  let size = text.size
  let ls = lines.pos().map(l => text(size: scale * size, l))
  let w = calc.max(..ls.map(l => measure(l).width))
  box(baseline: -bottom * size, stack(dir: ttb, spacing: gap * size, ..ls.map(l => box(width: w, align(x-align, l)))))
}

/// A parenthesis or slash stretched from `bottom` to `top`.
#let _cs-tall(c, bottom, top) = context {
  let size = text.size
  let g = text(top-edge: "bounds", bottom-edge: "bounds", c)
  let h0 = measure(g).height
  let target = (top - bottom) * size
  let f = if h0 > 0pt { target / h0 } else { 1 }
  box(baseline: -bottom * size, scale(y: f * 100%, reflow: true, g))
}

/// One part over the other, centred, with a rule of thickness `rule`
/// (none for 0), the lower part's baseline at `base`.
#let _cs-frac(rule, gap, base, upper, lower) = context {
  let size = text.size
  let w = calc.max(measure(upper).width, measure(lower).width)
  let parts = (box(width: w, align(center, upper)),)
  if rule > 0 { parts.push(line(length: w + 0.1 * size, stroke: rule * size + text.fill)) }
  parts.push(box(width: w, align(center, lower)))
  box(baseline: -base * size, stack(dir: ttb, spacing: gap * size, ..parts))
}

/// The names chord symbol markup uses, with the system's `glyphs`.
#let _chord-scope(glyphs) = (
  "cs-glyph": name => _cs-glyph(glyphs.at(name)),
  "cs-raise": _cs-raise,
  "cs-stack": _cs-stack,
  "cs-tall": _cs-tall,
  "cs-frac": _cs-frac,
)

/// Typst code for the rules a text of `role` is under: `set text(…)` for
/// each set rule on it, and each show rule on it or on text in general.
#let _rule-lines(rules, role) = {
  let lines = ()
  for r in rules {
    if r.kind == "set" {
      if "*" in r.roles or role in r.roles { lines.push("set text(" + r.body + ")") }
    } else if r.roles.len() == 0 {
      lines.push(if r.selector == "" { "show: " + r.body } else { "show " + r.selector + ": " + r.body })
    } else if role in r.roles {
      lines.push("show <rastrum-" + role + ">: " + r.body)
    }
  }
  lines
}

/// A function that shows a text of `role` under `rules` (the score's set and
/// show rules, see `scopes` in the engraving). The text is a box labelled
/// `<rastrum-ROLE>`, which the element's show rules select. Typst caches the
/// function, so it is evaluated once per scope and role.
#let _rule-fn(rules, role, scope: (:)) = {
  let lines = _rule-lines(rules, role)
  if lines.len() == 0 { return body => body }
  eval("(__body) => {\n" + lines.join("\n") + "\n[#box(__body)<rastrum-" + role + ">]\n}", scope: scope)
}

/// Show `body` as text of `role` under `rules`.
#let styled(role, body, rules, scope: (:)) = _rule-fn(rules, role, scope: scope)(body)

/// The rules of scope `i` in an engraving (none for older engravings).
#let _scope-rules(data, i) = {
  let scopes = data.at("scopes", default: ())
  if i < scopes.len() { scopes.at(i) } else { () }
}

/// Place `body` with its baseline at `y` (and its start, middle or end at
/// `x`), whatever show rules made of it: its height above the baseline is
/// measured next to a strut that hangs below it.
#let _place-baseline(x, y, anchor, body) = context {
  let deep = 1000pt
  let strut = box(width: 0pt, height: deep, baseline: deep)
  let line(b) = align(left, text(top-edge: "baseline", bottom-edge: "baseline", b))
  let above = measure(line([#body#strut])).height - deep
  let w = measure(body).width
  let dx = if anchor == "start" { x } else if anchor == "middle" { x - w / 2 } else { x - w }
  place(top + left, dx: dx, dy: y - above, line(body))
}

/// `body` in the frame `enc` (an engraving's `enclosure`): a box, or an
/// ellipse centred on the text. The stroke takes the text's colour.
#let _enclose(body, enc, sp) = context {
  let p = enc.pad.map(v => v * sp)
  let paint = text.fill
  let inset = (left: p.at(0), top: p.at(1), right: p.at(2), bottom: p.at(3))
  if enc.shape == "circle" {
    let w = measure(body).width
    box(inset: inset, {
      place(top + left, dx: w / 2 - enc.rx * sp, dy: -p.at(1), ellipse(width: 2 * enc.rx * sp, height: 2 * enc.ry * sp, stroke: enc.stroke * sp + paint))
      body
    })
  } else {
    box(inset: inset, stroke: enc.stroke * sp + paint, body)
  }
}

#let _text-item(t, sp, styles, font, st, rule-fn, dynamics: (:), glyphs: (:)) = {
  let style = if t.style == "italic" or t.style == "bold-italic" { "italic" } else { "normal" }
  let weight = if t.style == "bold" or t.style == "bold-italic" { "bold" } else { "regular" }
  let extra = styles.at(t.role, default: (:))
  let args = (size: t.size * sp, style: style, weight: weight, top-edge: "cap-height", bottom-edge: "baseline")
  args.insert("font", if font != auto { font } else { _fonts(st, t.role) })
  for (k, v) in extra { args.insert(k, v) }
  // Staff and system text is Typst markup, with its own `text()` arguments,
  // which win over set rules as explicit arguments do in Typst.
  let markup = t.at("markup", default: false)
  let own = t.at("args", default: "")
  let own-args = if own != "" { eval("(" + own + ",)") } else { (:) }
  let scope = (:)
  for (name, g) in dynamics { scope.insert(name, _inline-dynamic(g, sp)) }
  if t.role == "chord" { scope += _chord-scope(glyphs) }
  let inner = _music-symbols(text(..own-args, if markup { eval(t.text, mode: "markup", scope: scope) } else { t.text }))
  // A frame round the text (rehearsal marks, bar numbers) is part of it, so
  // that the element's show rules reach it.
  let enc = t.at("enclosure", default: none)
  if enc != none { inner = _enclose(inner, enc, sp) }
  // Defaults first; then the score's rules, innermost last.
  let body = text(..args, rule-fn(t.role)(inner))
  // The frame sits round the text, so the text itself stays where the
  // engraver put it.
  let shift = if enc == none { 0pt } else if t.anchor == "start" { -enc.pad.at(0) * sp } else if t.anchor == "end" { enc.pad.at(2) * sp } else { 0pt }
  _place-baseline(t.x * sp + shift, t.y * sp, t.anchor, body)
}

/// Render one engraved system as a block. `style` is the engraving's `style`
/// entry (used for fonts); `scopes` its `scopes` (the set and show rules);
/// `scope` holds Typst names the rules may use.
#let render-system(sys, staff-space: 1.75mm, styles: default-styles, font: auto, style: none, scopes: (), scope: (:)) = {
  let sp = staff-space
  let fns = (:)
  box(width: sys.width * sp, height: sys.height * sp, {
    place(top + left, image(bytes(sys.svg), format: "svg", width: sys.width * sp, height: sys.height * sp))
    for t in sys.texts {
      let i = t.at("scope", default: 0)
      let rules = if i < scopes.len() { scopes.at(i) } else { () }
      _text-item(t, sp, styles, font, style, role => _rule-fn(rules, role, scope: scope), dynamics: sys.at("dynamics", default: (:)), glyphs: sys.at("glyphs", default: (:)))
    }
  })
}

/// The staff space an engraving was made for.
#let staff-space-of(data) = data.page.staff_space_mm * 1mm

/// A header field's value as content: Typst markup.
#let _field(v, scope: (:)) = if type(v) == str { eval(v, mode: "markup", scope: scope) } else { v }

/// The heading of a movement: number and name, its own header fields, and
/// for a tacet movement the word *tacet*. `rules`: the movement's set and
/// show rules.
#let movement-heading(m, style: none, font: auto, rules: (), scope: (:)) = {
  let f = if font != auto { font } else { _fonts(style, "title") }
  set text(font: f)
  show: _music-symbols
  let al = if m.heading_align == "center" { center } else { left }
  let size = m.heading_size * 1pt
  let hd = m.header
  let display = if font != auto { font } else { _fonts(style, "display") }
  let show-as(role, body, size) = text(size: size, font: if role in ("movement-heading", "subtitle") { display } else { f }, styled(role, body, rules, scope: scope))
  let field(k) = _field(hd.at(k), scope: scope)
  block(above: 0pt, below: 0.8em, {
    if m.tacet {
      align(al, [#show-as("movement-heading", m.heading, size) #h(0.6em) #show-as("tacet", m.tacet_text, size * 0.9)])
    } else if m.heading != "" {
      align(al, show-as("movement-heading", m.heading, size))
    }
    if "subtitle" in hd { align(al, show-as("subtitle", field("subtitle"), size * 0.8)) }
    let l = ("poet", "lyricist").filter(k => k in hd).map(k => show-as(k, field(k), size * 0.7))
    let r = ("composer", "arranger").filter(k => k in hd).map(k => show-as(k, field(k), size * 0.7))
    if l.len() + r.len() > 0 {
      grid(columns: (1fr, 1fr), align(left, l.join(linebreak())), align(right, r.join(linebreak())))
    }
    if m.tacet_list != none { align(al, show-as("tacet", m.tacet_list, size * 0.7)) }
  })
}

/// Render the systems of an engraving (as returned by `engrave`).
/// `staff-space` and `system-gap` default to the engraving's style.
///
/// In a work with movements, each movement starts with its heading
/// (`headings: false` leaves them out) and, with `page-breaks: true`, on a new
/// page where its `movements.start` setting says so.
#let render-systems(data, staff-space: auto, system-gap: auto, styles: default-styles, font: auto, page-breaks: false, headings: true, scope: (:)) = {
  let scopes = data.at("scopes", default: ())
  let sp = if staff-space == auto { staff-space-of(data) } else { staff-space }
  let gap = if system-gap == auto { data.style.page.at("system-gap") * sp } else { system-gap }
  let mvs = data.at("movements", default: ())
  let n = data.systems.len()
  let lay = data.style.at("layout", default: (:))
  if lay.at("template", default: "score") == "blank" and n >= 2 {
    // (A third system, if any, only carries the end barline: it is not shown.)
    // Empty staves: the first system, then the second repeated to fill
    // `blank-pages` pages, or `blank-systems` systems in all.
    let first = data.systems.at(0)
    let next = data.systems.at(1)
    let show-sys(sys, above) = block(breakable: false, above: above, below: 0pt,
      render-system(sys, staff-space: sp, styles: styles, font: font, style: data.style, scopes: scopes, scope: scope))
    show-sys(first, 0pt)
    let fixed = lay.at("blank-systems", default: "auto")
    context {
      let h = next.height * sp + gap
      let count = if fixed != "auto" { int(fixed) - 1 } else if page.height == auto {
        7
      } else {
        let mt = data.page.margin_top_mm * 1mm
        let mb = data.page.margin_bottom_mm * 1mm
        let here-y = here().position().y
        let on-this = calc.max(0, calc.floor((page.height - mb - here-y) / h))
        let per-page = calc.max(1, calc.floor((page.height - mt - mb + gap) / h))
        on-this + (calc.max(1, lay.at("blank-pages", default: 1)) - 1) * per-page
      }
      for _ in range(calc.max(0, count)) { show-sys(next, gap) }
    }
    return
  }
  for i in range(n + 1) {
    let starting = mvs.filter(m => m.first_system == i)
    let lead = none
    for m in starting {
      if page-breaks and m.start == "page" { pagebreak(weak: true) }
      else if page-breaks and m.start == "odd-page" { pagebreak(weak: true, to: "odd") }
      else if m.start != "none" { v(m.gap * sp, weak: true) }
      if m.systems == 0 {
        if headings { movement-heading(m, style: data.style, font: font, rules: _scope-rules(data, m.at("scope", default: 0)), scope: scope) }
      } else {
        lead = m
      }
    }
    if i < n {
      let sys = data.systems.at(i)
      block(breakable: false, above: if i == 0 or lead != none { 0pt } else { gap }, below: 0pt, {
        if lead != none and headings { movement-heading(lead, style: data.style, font: font, rules: _scope-rules(data, lead.at("scope", default: 0)), scope: scope) }
        render-system(sys, staff-space: sp, styles: styles, font: font, style: data.style, scopes: scopes, scope: scope)
      })
      for m in mvs.filter(m => m.systems > 0 and m.first_system + m.systems - 1 == i and m.attacca != none) {
        block(width: sys.width * sp, above: 0.4em, below: 0pt, align(right, text(size: 10pt, styled("tacet", m.attacca, _scope-rules(data, m.at("scope", default: 0)), scope: scope))))
      }
    }
  }
}

/// Typeset a title block from the score's header fields. Sizes come from the
/// style (`text.title-size`, `text.subtitle-size`, `text.header-size`, in pt).
/// Each field is Typst markup, shown under `rules` (the score's set and show
/// rules: `#show title: set text(…)`, `#show composer: …`).
#let title-block(header, style: none, font: auto, rules: (), scope: (:)) = {
  let ts = if style == none { (:) } else { style.text }
  let size(k, d) = ts.at(k, default: d) * 1pt
  let f = if font != auto { font } else { _fonts(style, "title") }
  set text(font: f)
  show: _music-symbols
  let get(k) = { let v = header.at(k, default: none); if v == none or v == "" { none } else { _field(v, scope: scope) } }
  let display = if font != auto { font } else { _fonts(style, "display") }
  let show-as(role, size) = text(size: size, font: if role in ("title", "subtitle") { display } else { f }, styled(role, get(role), rules, scope: scope))
  if header.keys().filter(k => k in ("title", "subtitle", "composer", "lyricist", "poet", "arranger", "opus", "dedication", "instrument")).len() == 0 { return }
  // Lines are measured from cap height to baseline, so each gap is the
  // visible space between two lines, with no paragraph spacing added.
  let items = ()
  if get("dedication") != none {
    items.push(show-as("dedication", size("header-size", 11) * 0.85))
  }
  if get("title") != none {
    if items.len() > 0 { items.push(size("title-size", 22) * 0.55) }
    items.push(show-as("title", size("title-size", 22)))
  }
  if get("subtitle") != none {
    if items.len() > 0 { items.push(size("subtitle-size", 14) * 0.85) }
    items.push(show-as("subtitle", size("subtitle-size", 14)))
  }
  if items.len() > 0 {
    set text(top-edge: "cap-height", bottom-edge: "baseline")
    align(center, stack(dir: ttb, ..items))
  }
  let hs = size("header-size", 11)
  let left-col = ("lyricist", "poet").filter(k => get(k) != none).map(k => show-as(k, hs))
  if get("instrument") != none { left-col.push(text(size: hs, style: "italic", get("instrument"))) }
  let right-col = ("composer", "arranger", "opus").filter(k => get(k) != none).map(k => show-as(k, hs))
  if left-col.len() + right-col.len() > 0 {
    v(0.4em)
    grid(columns: (1fr, 1fr),
      align(left, left-col.join(linebreak())),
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
/// - scope: Typst names (your own functions) that the score's show rules
///   and markup may use: `scope: (frame: frame)`.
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
  scope: (:),
  ..options,
) = {
  let src = _to-string(source)
  let files = load-includes(src, loader: loader, files: files)
  let st = style
  if staff-space != auto { st.insert("page.staff-space", _mm(staff-space)) }
  let draw(w) = {
    let data = engrave(src, line-width: w, style: st, files: files, ..options)
    if header { title-block(data.header, style: data.style, font: font, rules: _scope-rules(data, 0), scope: scope) }
    // A single movement shows its heading only with `header: true`.
    let headings = header or data.at("movements", default: ()).len() > 1
    render-systems(data, system-gap: system-gap, styles: styles, font: font, headings: headings, scope: scope)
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
  scope: (:),
) = {
  let st = data.style
  let numbers = st.page.at("page-numbers")
  let rules = _scope-rules(data, 0)
  let title = data.header.at("title", default: none)
  set document(title: if title == none { none } else { _field(title, scope: scope) })
  set page(
    .._page-args(data),
    footer: context {
      let n = counter(page).get().first()
      if n == 1 {
        align(center, text(size: 8pt, styled("copyright", _field(data.header.at("copyright", default: ""), scope: scope), rules, scope: scope)))
      } else if numbers {
        align(center, text(size: 9pt, str(n)))
      }
    },
  )
  set text(font: if font != auto { font } else { _fonts(st, "body") }, size: 10pt)
  if st.page.at("title-block") { title-block(data.header, style: st, font: font, rules: rules, scope: scope) }
  render-systems(data, system-gap: system-gap, styles: styles, font: font, page-breaks: true, scope: scope)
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
  scope: (:),
  ..options,
) = {
  let st = style
  if paper != none { st.insert("page.size", paper) }
  if landscape == true { st.insert("page.orientation", "landscape") }
  let data = engrave(source, style: st, loader: loader, files: files, ..options)
  engraved-document(data, font: font, scope: scope)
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
  scope: (:),
  ..options,
) = {
  let src = _to-string(source)
  let files = load-includes(src, loader: loader, files: files)
  let labels = if parts == auto { part-labels(src, files: files) } else { parts }
  let st = style
  if paper != none { st.insert("page.size", paper) }
  for label in labels {
    counter(page).update(1)
    engraved-document(engrave(src, part: label, style: st, files: files, ..options), font: font, scope: scope)
  }
}
