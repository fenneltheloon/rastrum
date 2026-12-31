// The reference: a page for each topic, laid out as Typst's own reference is.
// Every command, setting and element has an entry of its own, with a heading
// to link to, its type and default, its arguments and an example.
//
// What there is comes from the engraver's registries, through the Typst
// package, so the entries always match the code. Which page something is on is
// in `docs/reference/topics.toml`; something that is on no page, or on two,
// stops the build of the book.
//
// The lists of all commands, settings, elements, instruments and diagnostics
// mark their lines with `data-ref`. The search box reads them there
// (`rastrum.js`), so it finds each by name.

#import "/typst/rastrum/lib.typ" as rastrum
#import "@preview/shiroa:0.4.0": is-html-target, x-url-base
#import "rastrum.typ": _elem, _fmt-mm, _table, example, md

#let is-html = is-html-target()
#let topics = toml("/docs/reference/topics.toml")

// ---------------------------------------------------------------------------
// The registries, by name, and where each thing is.

#let _by(items, name) = items.map(i => (name(i), i)).to-dict()
#let _commands = _by(rastrum.commands(), c => c.names.first())
#let _groups = _by(rastrum.style-docs(), g => g.key)
#let _elements = _by(rastrum.elements(), e => e.name)
#let _codes = _by(rastrum.explain(), c => c.code)

/// Every topic, with the path of its page.
#let _topics = topics.category.map(c => c.topic.map(t => (commands: (), groups: (), elements: ()) + t + (path: "reference/" + c.key + "/" + t.key))).flatten()

/// The page of each command, group and element: `(commands: (beam: topic, …), …)`.
#let _places = {
  let out = (:)
  for (field, all) in (commands: _commands, groups: _groups, elements: _elements) {
    let where = (:)
    for t in _topics {
      for name in t.at(field) {
        assert(name in all, message: "docs/reference/topics.toml: there is no `" + name + "` among the " + field)
        assert(name not in where, message: "docs/reference/topics.toml: `" + name + "` is twice among the " + field)
        where.insert(name, t)
      }
    }
    for name in all.keys() {
      assert(name in where, message: "docs/reference/topics.toml: put `" + name + "` among the " + field + " of a topic")
    }
    out.insert(field, where)
  }
  out
}

// ---------------------------------------------------------------------------
// Pieces of a page.

#let _code(text, class: none) = if is-html { html.elem("code", attrs: if class != none { (class: class) } else { (:) }, text) } else { raw(text) }
#let _span(class, body) = _elem("span", attrs: (class: class), body)
#let _div(class, body, ..attrs) = _elem("div", attrs: (class: class) + attrs.named(), body)

/// The address of an entry (`_entry`) of a page of the book.
#let _href(path, id) = x-url-base + path + ".html" + if id != none { "#label-" + id }
#let _a(href, body, class: none) = _elem("a", attrs: (href: href) + if class != none { (class: class) }, body)

/// The anchor of a heading, as GitHub makes it.
#let _slug(text) = lower(text).replace(regex("[^a-z0-9 _-]"), "").replace(" ", "-")

/// The anchors of a command, a setting and an element.
#let _command-id(name) = "command-" + ("<": "crescendo", ">": "diminuendo", "!": "hairpin-end").at(name, default: name)
#let _setting-id(key) = key.replace(".", "-")
#let _element-id(name) = "element-" + name

/// How a type of the settings is called on the page.
#let _type(ty) = (
  f64: "number", u32: "integer", u64: "integer", bool: "bool", String: "string",
  "Vec<String>": "array of strings", "Vec<Vec<String>>": "array of arrays",
).at(ty.replace(" ", ""), default: ty)

/// A type or a value, in the colour of its kind.
#let _pill(text, kind: none) = {
  let kind = if kind != none { kind } else if text in ("bool", "number", "integer", "string") { text } else if text.starts-with("array") { "array" } else { "other" }
  _code(text, class: "ref-type ref-type-" + kind)
}

/// The first sentence of a description. (A stop inside code does not end it.)
#let _first-sentence(doc) = {
  let out = ""
  for part in doc.split(regex("\n\n")).first().split(". ") {
    out += if out == "" { part } else { ". " + part }
    if calc.even(out.matches("`").len()) and calc.even(out.matches("*").len()) and out.matches("(").len() == out.matches(")").len() { break }
  }
  out.trim(regex("[.:]"), at: end) + "."
}

/// An entry: a heading with what kind of thing it is beside it, then the rest.
#let _entry(id, level, title, facts, body) = _div("ref-entry", id: "label-" + id, {
  _div("ref-head", { heading(level: level, title); facts })
  body
})

/// A signature, a line for each argument: `(name, type, address)`.
#let _signature(before, args, after) = {
  if not is-html { return raw(before + args.map(a => a.first()).join(", ") + after, block: true) }
  let argument((name, ty, href)) = {
    let name = if href != none { _a(href, name) } else { name }
    if ty == none { name } else { name + ": " + _span("ref-values", ty) }
  }
  html.elem("pre", attrs: (class: "ref-signature"), {
    _span("ref-name", before)
    if args.len() > 0 { "\n" + args.map(a => "  " + argument(a) + ",\n").join() }
    _span("ref-name", after)
  })
}

// ---------------------------------------------------------------------------
// Commands.

/// What an example of a command needs around it to be a score.
#let _example-source(c) = {
  let given = topics.example.at(c.names.first(), default: (:))
  if "source" in given { return given.source.trim() }
  if c.scope == "structure" { return c.example }
  if c.scope == "top-level" { return c.example + "\n#part(flute)[ c1 ]" }
  let part = "#part(" + given.at("part", default: "flute") + ")["
  if c.example.len() < 60 and not c.example.contains("\n") { part + " " + c.example + " ]" } else {
    part + "\n" + c.example.split(" | ").map(l => "  " + l.replace("\n", "\n  ")).join(" |\n") + "\n]"
  }
}

#let _command-title(c) = if c.names.first() == "p" { "p, mp, mf, f, …" } else { c.names.first() }

/// The options every object of the notation takes.
#let _every-object = [Also the #_a(_href("guide/adjusting", none))[options of every object], such as #_code("color") and #_code("dx").]

#let _command(c, level) = {
  let id = _command-id(c.names.first())
  let aliases = c.names.slice(1).filter(n => n != "…")
  let facts = _span("ref-fact", c.place)
  _entry(id, level, _command-title(c), facts, {
    md(c.doc)
    let content = if c.body != "none" { "[" + c.body_label + "]" }
    // A command that is no function call has a signature written by hand.
    let call = "#" + c.names.first() + "("
    if c.params.len() == 0 or not c.signature.starts-with(call) { _signature(c.signature, (), "") } else {
      _signature(call, c.params.map(p => (
        p.name + if p.kind == "optional" { "?" },
        p.values.split(" | ").map(v => _pill(v)).join(" "),
        "#label-" + id + "-" + p.name,
      )) + if c.object { (("…", none, none),) } else { () }, ")" + content)
    }
    if aliases.len() > 0 { [Other names: #aliases.map(n => _code(if c.names.first() == "p" { n } else { "#" + n })).join([, ])#if "…" in c.names [, …].] }
    let given = topics.example.at(c.names.first(), default: (:))
    if c.example != "" { example(_example-source(c), render: given.at("render", default: true)) }
    for p in c.params {
      _div("ref-param", id: "label-" + id + "-" + p.name, {
        _div("ref-param-head", {
          _code(p.name, class: "ref-param-name")
          p.values.split(" | ").map(v => _pill(v)).join(" ")
          if p.kind != "named" { _span("ref-fact", if p.kind == "required" { "required" } else { "optional" }) + _span("ref-fact", "positional") }
        })
        md(p.doc)
      })
    }
    if c.body in ("text", "music") {
      _div("ref-param", {
        _div("ref-param-head", { _code(content, class: "ref-param-name"); _pill(c.body); _span("ref-fact", "in brackets") })
      })
    }
    if c.object { parbreak(); _every-object }
  })
}

// ---------------------------------------------------------------------------
// Settings.

#let _default(s) = if s.default == "" { [empty] } else if type(s.default) == str { _code(s.default) } else { _code(json.encode(s.default, pretty: false)) }
#let _name(g, s) = s.key.trim(g.key + ".", at: start)

#let _setting(g, s, level) = _entry(_setting-id(s.key), level, _name(g, s), {
  _pill(_type(s.ty))
  _span("ref-fact", s.category)
  _span("ref-default")[Default: #_default(s)]
}, md(s.doc))

/// The settings of a group under their headings, checked to be all there:
/// `((title: …, settings: …), …)`, or one without a title.
#let _sections(g) = {
  let sections = topics.sections.at(g.key, default: none)
  if sections == none { return ((title: none, settings: g.settings),) }
  let settings = _by(g.settings, s => _name(g, s))
  let named = sections.map(s => s.settings).flatten()
  assert(named.sorted() == settings.keys().sorted(), message: "docs/reference/topics.toml: `sections." + g.key + "` must name each of its settings once; it differs in " + repr(settings.keys().filter(k => k not in named) + named.filter(k => k not in settings)))
  sections.map(s => (title: s.title, settings: s.settings.map(k => settings.at(k))))
}

#let _group(g, title, sample) = {
  [#heading(level: 1, title)#label("settings-" + g.key)]
  md(g.doc)
  let sections = _sections(g)
  let signature(settings) = _signature("#set " + g.key + "(", settings.map(s => (_name(g, s), _pill(_type(s.ty)), "#label-" + _setting-id(s.key))), ")")
  if sections.len() == 1 { signature(sections.first().settings) }
  if g.key == "page" [
    It also takes Typst's #_code("paper"), #_code("flipped"), #_code("margin") and #_code("numbering"): see #_a(_href("layout/pages", none))[Pages and paper sizes].
  ]
  sample
  for section in sections {
    if section.title != none {
      heading(level: 2, section.title)
      signature(section.settings)
    }
    for s in section.settings { _setting(g, s, if section.title != none { 3 } else { 2 }) }
  }
}

// ---------------------------------------------------------------------------
// Elements.

/// A field's type: a name, or `(one-of: (…))`.
#let _field-type(kind) = if type(kind) == str { _pill(kind) } else { kind.values().first().map(v => _pill(v)).join(" ") }

#let _element(e, level) = _entry(_element-id(e.name), level, e.name, _span("ref-fact", "element"), {
  md(e.doc)
  _signature("#show " + e.name + ": set text(" + if e.defaults != "" { e.defaults } else { "…" } + ")", (), "")
  if e.defaults != "" [This is the rule it has from the start.]
  if e.settings.len() > 0 {
    parbreak()
    [Settings: #e.settings.map(((a, k)) => _a(_href(_places.groups.at(k.split(".").first()).path, _setting-id(k)), _code("#set " + e.name + "(" + a + ": …)"))).join([, ]).]
  }
  for f in e.fields {
    _div("ref-param", {
      _div("ref-param-head", { _code(f.name, class: "ref-param-name"); _field-type(f.kind); _span("ref-fact", "field") })
      md(f.doc)
      _elem("p", _code("#show " + e.name + ".where(" + f.name + ": " + f.example + "): …"))
    })
  }
})

// ---------------------------------------------------------------------------
// Whole pages.

/// Everything of a topic: its commands, the settings of its style groups and
/// its elements. `samples` are examples of the settings, by group.
#let topic-reference(key, samples: (:)) = {
  let t = _topics.find(t => t.path == "reference/" + key)
  assert(t != none, message: "docs/reference/topics.toml has no topic `" + key + "`")
  for k in samples.keys() { assert(k in t.groups, message: "`" + k + "` is no group of " + key) }
  if t.commands.len() > 0 {
    [= Commands]
    for c in t.commands { _command(_commands.at(c), 2) }
  }
  for k in t.groups {
    let g = _groups.at(k)
    _group(g, if t.groups.len() == 1 [Settings] else [Settings: #g.title], samples.at(k, default: none))
  }
  if t.elements.len() > 0 {
    [= Text elements]
    [What #_a(_href("layout/rules", none))[set and show rules] name to style the texts.]
    for e in t.elements { _element(_elements.at(e), 2) }
  }
}

/// A line of a list that the search reads: the kind of thing, its name, where
/// it is, and what it is.
#let _listed(kind, name, href, doc, shown: auto) = _elem("li", attrs: ("data-ref": kind, "data-name": name), {
  _a(href, _code(if shown == auto { name } else { shown }))
  if doc != none { _span("ref-doc", doc) }
})
#let _list(items, class: "ref-list") = if is-html { html.elem("ul", attrs: (class: class), items.join()) } else { items.map(list.item).join() }

/// The name of a topic, linked to its page.
#let _topic-link(t) = _a(_href(t.path, none), t.title)
/// Its commands and the groups of its settings.
#let _contents(t) = {
  let parts = (
    t.commands.map(c => _a(_href(t.path, _command-id(c)), _code("#" + c)))
      + t.groups.map(g => _a(_href(t.path, "settings-" + g), _code("#set " + g)))
  )
  if parts.len() == 0 { parts = t.elements.map(e => _a(_href(t.path, _element-id(e)), _code(e))) }
  parts.join(" ")
}

/// The page of a category: its topics and what each holds.
#let category-reference(key) = {
  let c = topics.category.find(c => c.key == key)
  for t in _topics.filter(t => t.path.starts-with("reference/" + key + "/")) {
    _div("ref-card", {
      _elem("p", strong(_topic-link(t)))
      _elem("p", t.doc)
      _elem("p", attrs: (class: "ref-contents"), _contents(t))
    })
  }
}

/// Every category with its topics, for the front of the reference.
#let topics-reference() = for c in topics.category {
  heading(level: 2, c.title)
  c.doc
  _list(_topics.filter(t => t.path.starts-with("reference/" + c.key + "/")).map(t => _elem("li", { _topic-link(t); _span("ref-doc", t.doc) })))
}

/// Every command, by topic, with what it does.
#let commands-list() = for c in topics.category {
  let ts = _topics.filter(t => t.path.starts-with("reference/" + c.key + "/") and t.commands.len() > 0)
  if ts.len() == 0 { continue }
  heading(level: 1, c.title)
  for t in ts {
    heading(level: 2, t.title)
    _list(t.commands.map(name => {
      let d = _commands.at(name)
      let words = d.names.filter(n => n != "…").join(" ")
      _listed("command", words, _href(t.path, _command-id(name)), md(_first-sentence(d.doc)), shown: if name in ("p", "<", ">", "!") { "-" + name } else { "#" + name })
    }))
  }
}

/// Every setting, by topic and group: the names alone.
#let settings-list() = for c in topics.category {
  let ts = _topics.filter(t => t.path.starts-with("reference/" + c.key + "/") and t.groups.len() > 0)
  if ts.len() == 0 { continue }
  heading(level: 1, c.title)
  for t in ts {
    for k in t.groups {
      let g = _groups.at(k)
      // (The anchor that the group had when this page was one table.)
      [#heading(level: 2, g.title)#label(_slug(g.title + " (" + k + ")"))]
      _elem("p", { _a(_href(t.path, "settings-" + k), _code("#set " + k + "(…)")) })
      if is-html {
        html.elem("ul", attrs: (class: "ref-names"), g.settings.map(s => html.elem("li", attrs: ("data-ref": "setting", "data-name": s.key, "data-doc": _first-sentence(s.doc).replace(regex("[`*]"), "")), _a(_href(t.path, _setting-id(s.key)), _code(_name(g, s))))).join())
      }
    }
  }
}

/// Every element, by topic, with what it is.
#let elements-list() = {
  for t in _topics.filter(t => t.elements.len() > 0) {
    heading(level: 2, t.title)
    _list(t.elements.map(name => _listed("element", name, _href(t.path, _element-id(name)), md(_first-sentence(_elements.at(name).doc)))))
  }
}

/// The style groups that have no text, and so are no elements of their own.
#let engraved-elements() = {
  let text-groups = _elements.values().map(e => e.group)
  _groups.keys().filter(g => g not in text-groups and g != "page").map(g => _a(_href(_places.groups.at(g).path, "settings-" + g), _code(g))).join([, ])
}

/// The header fields `#set info(…)` takes.
#let info-fields() = rastrum.info-fields().map(_code).join([, ])

/// A sentence with every setting of a style group, each linked to its entry in
/// the reference. For the guide.
#let settings-links(key) = {
  let g = _groups.at(key)
  let t = _places.groups.at(key)
  let links = g.settings.map(s => _a(_href(t.path, _setting-id(s.key)), _code(_name(g, s))))
  _div("ref-contents", [#_a(_href(t.path, "settings-" + key), _code("#set " + key + "(…)")) takes #links.join(" ")])
}

// ---------------------------------------------------------------------------
// Instruments, papers and diagnostics.

#let _families = (PluckedStrings: "Plucked strings", Rhythm: "Rhythm section", Strings: "Bowed strings")
#let _page-of(entries, key) = {
  let e = entries.find(e => e.key == key)
  assert(e != none, message: "docs/reference/topics.toml has no `" + key + "`")
  e
}

/// The instruments of one page (`"brass"`).
#let instruments-reference(key) = {
  let families = _page-of(topics.instruments, key).families
  for f in families {
    if families.len() > 1 { heading(level: 1, _families.at(f, default: f)) }
    for i in rastrum.instruments().filter(i => i.family == f) {
      let facts = (
        ([Clefs], i.clefs.map(_code).join([ + ]) + if i.other-clefs.len() > 0 [, also #i.other-clefs.map(_code).join([, ])]),
        ([Octave lines], if i.octave-lines != "" { i.octave-lines }),
        ([Transposition], if i.transposition != "—" { i.transposition }),
        ([Short name], if i.short != "" { i.short }),
        ([Other ids], if i.aliases.len() > 0 { i.aliases.map(_code).join([, ]) }),
      ).filter(((_, v)) => v != none)
      _entry("instrument-" + i.id, if families.len() > 1 { 2 } else { 1 }, i.name, _code(i.id, class: "ref-type ref-type-string"), {
        if is-html { html.elem("dl", attrs: (class: "ref-facts"), facts.map(((k, v)) => html.elem("dt", k) + html.elem("dd", v)).join()) } else { terms(..facts.map(((k, v)) => terms.item(k, v))) }
      })
    }
  }
}

/// Every instrument by family, linked to its entry.
#let instruments-list() = {
  let all = rastrum.instruments()
  let listed = topics.instruments.map(p => p.families).flatten()
  for i in all { assert(i.family in listed, message: "docs/reference/topics.toml: put the family " + i.family + " on a page of the instruments") }
  for p in topics.instruments {
    [#heading(level: 1, p.title)#label(_slug(p.title))]
    _list(class: "ref-names", all.filter(i => i.family in p.families).map(i => _listed("instrument", (i.id, i.name, ..i.aliases).join(" "), _href("reference/instruments/" + p.key, "instrument-" + i.id), none, shown: i.id)))
  }
}

/// The paper sizes `page.size` names.
#let papers-reference() = {
  let kinds = (
    ("ISO and JIS", regex("^(a[0-9]|iso-|jis-)")),
    ("North American and orchestral", regex("^(us-|concert$|part$)")),
    ("Tablets", regex("^(ipad|galaxy|surface|remarkable|kindle)")),
    ("Others", regex("")),
  )
  let kind(p) = kinds.find(((_, names)) => p.name.match(names) != none).first()
  let papers = rastrum.papers()
  for (title, _) in kinds {
    let rows = papers.filter(p => kind(p) == title)
    if rows.len() == 0 { continue }
    [#heading(level: 1, title)#label(_slug(title))]
    _table(3, ([Name], [Width], [Height]), rows.map(p => (_code(p.name), [#_fmt-mm(p.width) mm], [#_fmt-mm(p.height) mm])))
  }
}

#let _codes-of(p) = _codes.values().filter(c => c.code.match(regex("^" + p.codes)) != none)

/// The diagnostics of one page (`"syntax"`), each with its explanation; the
/// examples are engraved like any other.
#let diagnostics-reference(key) = {
  for c in _codes-of(_page-of(topics.diagnostics, key)) {
    [#heading(level: 1)[#c.code: #c.title]#label(lower(c.code))]
    md(c.explanation)
  }
}

/// Every diagnostic, linked to its explanation.
#let diagnostics-list() = {
  let count = topics.diagnostics.map(p => _codes-of(p).len()).sum()
  assert(count == _codes.len(), message: "docs/reference/topics.toml: each diagnostic needs one page")
  for p in topics.diagnostics {
    heading(level: 2, p.title)
    p.doc
    // (Each line has the anchor its explanation had on this page.)
    _list(_codes-of(p).map(c => _span("ref-anchor", _elem("span", attrs: (id: "label-" + lower(c.code)), [])) + _listed("diagnostic", c.code, _href("reference/diagnostics/" + p.key, lower(c.code)), c.title)))
  }
}
