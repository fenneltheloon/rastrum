//! Rastrum: a music markup language and engraving engine.
//!
//! The pipeline is `parse` → `model::build` (semantic score) → `layout::engrave`
//! (spacing, line breaking, drawing) → [`Output`] (one SVG per system plus text
//! overlays that the host, usually Typst, places using its own fonts).
//!
//! Projects can span several files (`#include "path"`); pass a loader to
//! [`engrave_project`]. All engraving settings live in [`style::Style`], which
//! the score's `#style[ … ]` blocks and [`Options::style`] override.

mod accidentals;
pub mod ast;
pub mod commands;
pub mod fretted;
pub mod glyphs;
pub mod instruments;
pub mod layout;
pub mod model;
pub mod parser;
pub mod pitch;
pub mod render;
pub mod source;
pub mod style;

mod condense;
mod cues;
pub mod work;

use serde::{Deserialize, Serialize};

pub use render::{MovementOut, Output, PageOut, SystemOut, TextItem};
pub use source::{Loader, Sources};
pub use style::Style;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    /// File the problem is in, relative to the main file ("" = the main file).
    pub file: String,
    /// Byte range within that file.
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}

impl Diagnostic {
    fn at(sources: &Sources, span: ast::Span, severity: Severity, msg: impl Into<String>) -> Diagnostic {
        let (file, line, column, start, end) = sources.locate(span.start, span.end);
        Diagnostic { severity, message: msg.into(), file, start, end, line, column }
    }
    pub fn error(sources: &Sources, span: ast::Span, msg: impl Into<String>) -> Diagnostic {
        Self::at(sources, span, Severity::Error, msg)
    }
    pub fn warning(sources: &Sources, span: ast::Span, msg: impl Into<String>) -> Diagnostic {
        Self::at(sources, span, Severity::Warning, msg)
    }
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let kind = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        if self.file.is_empty() {
            write!(f, "{}:{}: {kind}: {}", self.line, self.column, self.message)
        } else {
            write!(f, "{}:{}:{}: {kind}: {}", self.file, self.line, self.column, self.message)
        }
    }
}

/// Engraving options from the host. Everything about how the music looks is
/// in `style`; these are the things only the host knows.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Options {
    /// Width available for each system, in staff spaces. `None`: derive it from
    /// the style's page size, margins and staff space.
    pub width: Option<f64>,
    /// Width available for each system in millimetres (used when `width` is
    /// not given). Hosts that know their text width but let the style choose
    /// the staff size pass this.
    pub line_width_mm: Option<f64>,
    /// Override the score's `transpose` setting: "written" or "concert".
    pub transpose: Option<String>,
    /// Render only these parts (by label, index, instrument id or name), as a
    /// smaller full score.
    pub parts: Option<Vec<String>>,
    /// Engrave the part score of the part with this label: the score's
    /// `#parts[ … ]` settings apply, and its cues are drawn.
    pub part: Option<String>,
    /// Embed text as `<text>` elements in the SVG (for standalone SVG use).
    pub embed_text: bool,
    /// Style overrides, applied over the score's own `#style[ … ]` blocks.
    /// Nested (`{"beams": {"thickness": 0.6}}`) or dotted (`{"beams.thickness": 0.6}`).
    pub style: serde_json::Value,
    /// In a work with movements, engrave only these, by handle (`adagio`) or
    /// number from 1 (`"2"`).
    pub movements: Option<Vec<String>>,
    /// Set by the engraver for each movement: the number of its first bar,
    /// less one, when bar numbers run on through the work.
    #[serde(skip)]
    pub first_bar: i32,
    /// Set by the engraver: automatic rehearsal marks already used.
    #[serde(skip)]
    pub first_mark: usize,
    /// Set by the engraver: parts that are tacet in this movement and are
    /// shown on its first system only.
    #[serde(skip)]
    pub tacet_staves: Vec<String>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            width: None,
            line_width_mm: None,
            transpose: None,
            parts: None,
            part: None,
            embed_text: false,
            style: serde_json::Value::Null,
            movements: None,
            first_bar: 0,
            first_mark: 0,
            tacet_staves: vec![],
        }
    }
}

/// Parse and engrave a self-contained Rastrum document (no includes).
///
/// Returns the output (possibly with warnings in `output.diagnostics`) or the
/// list of diagnostics if any error prevented engraving.
pub fn engrave(src: &str, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    engrave_project(src, &source::no_loader, opts)
}

/// Parse and engrave a project whose main file may include others.
/// `loader` receives paths relative to the main file's folder.
pub fn engrave_project(src: &str, loader: Loader, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    let (doc, mut diags, sources) = parser::parse_project(src, loader);
    if diags.iter().any(|d| d.is_error()) {
        return Err(diags);
    }
    if !doc.movements.is_empty() {
        return work::engrave(&doc, &sources, opts, diags);
    }
    check_outputs(&doc, &sources, &mut diags);
    let Some((doc, opts)) = for_output(&doc, &sources, opts, &mut diags) else {
        return Err(diags);
    };
    let opts = &opts;
    let style = resolve_style(&doc, &sources, opts, &mut diags);
    let score = model::build(&sources, &doc, opts, &style, &mut diags);
    if diags.iter().any(|d| d.is_error()) {
        return Err(diags);
    }
    let page = page_for(&style, opts, score.staves.len());
    let mut out = layout::engrave(&score, &style, &page, opts);
    out.labels = doc.parts.iter().map(|p| p.handle.clone()).collect();
    out.part_scores = part_scores(&doc);
    out.diagnostics = diags;
    Ok(out)
}

/// Labels of the parts of a project that get a part score, without engraving.
pub fn part_score_labels(src: &str, loader: Loader) -> Result<Vec<String>, Vec<Diagnostic>> {
    let (doc, mut diags, sources) = parser::parse_project(src, loader);
    check_outputs(&doc, &sources, &mut diags);
    if diags.iter().any(|d| d.is_error()) {
        return Err(diags);
    }
    Ok(part_scores(&doc))
}

/// The part scores of several players, `#parts(flutes, of: (@flute1, @flute2))`:
/// each one's label, players and name, in the order written.
pub(crate) fn part_score_groups(doc: &ast::Document) -> Vec<(&str, Vec<&str>, Option<&str>)> {
    doc.outputs
        .iter()
        .filter_map(|b| match &b.target {
            ast::OutputTarget::Group { label, of, name, .. } => Some((label.as_str(), of.iter().map(|(h, _)| h.as_str()).collect(), name.as_deref())),
            _ => None,
        })
        .collect()
}

/// The players in the part score labelled `label`: the players of a group,
/// or the player of that label.
pub(crate) fn part_score_players(doc: &ast::Document, label: &str) -> Vec<String> {
    match part_score_groups(doc).into_iter().find(|g| g.0 == label) {
        Some((_, of, _)) => of.into_iter().map(String::from).collect(),
        None => vec![label.to_string()],
    }
}

/// Labels of the part scores: one per player, unless `#parts(@a, @b)[ … ]`
/// blocks name some, and one per part score of several players. A player in
/// such a part score gets no part score of their own unless a `#parts(@…)`
/// block names them.
pub fn part_scores(doc: &ast::Document) -> Vec<String> {
    let mut only: Option<Vec<String>> = None;
    let mut named: Vec<String> = vec![];
    for b in doc.outputs.iter().chain(doc.movements.iter().flat_map(|m| &m.doc.outputs)) {
        match &b.target {
            ast::OutputTarget::Parts { only: Some(list) } => {
                let o = only.get_or_insert_with(Vec::new);
                for (h, _) in list {
                    if !o.contains(h) {
                        o.push(h.clone());
                    }
                    named.push(h.clone());
                }
            }
            ast::OutputTarget::Part(h, _) => named.push(h.clone()),
            _ => {}
        }
    }
    let groups = part_score_groups(doc);
    let all: Vec<String> = if doc.movements.is_empty() { doc.parts.iter().map(|p| p.handle.clone()).collect() } else { work::roster(doc).into_iter().map(|p| p.handle).collect() };
    let mut out = vec![];
    for h in all {
        // A part score of several players goes where its first player is.
        for (label, of, _) in &groups {
            if of.first() == Some(&h.as_str()) && !out.iter().any(|x: &String| x == label) {
                out.push(label.to_string());
            }
        }
        let grouped = groups.iter().any(|g| g.1.contains(&h.as_str()));
        if (!grouped || named.contains(&h)) && only.as_ref().map_or(true, |o| o.contains(&h)) {
            out.push(h);
        }
    }
    out
}

/// Titles of the movements of a work, in order (empty for a work without
/// `#movement` blocks), without engraving.
pub fn movement_titles(src: &str, loader: Loader) -> Result<Vec<Option<String>>, Vec<Diagnostic>> {
    let (doc, diags, _) = parser::parse_project(src, loader);
    if diags.iter().any(|d| d.is_error()) {
        return Err(diags);
    }
    Ok(work::titles(&doc))
}

/// Every part label used by `#parts(…)` blocks must name a part.
pub(crate) fn check_outputs(doc: &ast::Document, sources: &Sources, diags: &mut Vec<Diagnostic>) {
    let handles: Vec<String> = if doc.movements.is_empty() { doc.parts.iter().map(|p| p.handle.clone()).collect() } else { work::roster(doc).into_iter().map(|p| p.handle).collect() };
    // Part scores of several players: new labels, made of players.
    let mut labels = handles.clone();
    for b in &doc.outputs {
        if let ast::OutputTarget::Group { label, span, of, .. } = &b.target {
            if labels.contains(label) {
                let what = if handles.contains(label) { "a part" } else { "another part score" };
                diags.push(Diagnostic::error(sources, *span, format!("`{label}` is already the label of {what}: give this part score a label of its own")));
            } else {
                labels.push(label.clone());
            }
            for (i, (h, sp)) in of.iter().enumerate() {
                if !handles.contains(h) {
                    diags.push(Diagnostic::error(sources, *sp, format!("no part is labelled `@{h}`; the parts are: {}", handles.join(", "))));
                } else if of[..i].iter().any(|(x, _)| x == h) {
                    diags.push(Diagnostic::error(sources, *sp, format!("`@{h}` is listed twice")));
                }
            }
        }
    }
    check_output_blocks(doc.outputs.iter().chain(doc.movements.iter().flat_map(|m| &m.doc.outputs)), &labels, sources, diags);
}

/// Every part label in these `#parts(…)` blocks must be one of `handles`.
pub(crate) fn check_output_blocks<'a>(outputs: impl Iterator<Item = &'a ast::OutputBlock>, handles: &[String], sources: &Sources, diags: &mut Vec<Diagnostic>) {
    for b in outputs {
        let list: Vec<(String, ast::Span)> = match &b.target {
            ast::OutputTarget::Part(h, sp) => vec![(h.clone(), *sp)],
            ast::OutputTarget::Parts { only: Some(l) } => l.clone(),
            _ => vec![],
        };
        for (h, sp) in list {
            if !handles.contains(&h) {
                diags.push(Diagnostic::error(sources, sp, format!("no part is labelled `@{h}`; the parts are: {}", handles.join(", "))));
            }
        }
    }
}

/// The document and options for one output: the full score, or with
/// `opts.part` set, that part's part score. Applies the matching `score` /
/// `parts` blocks over the main file's header, top-level commands and style.
pub(crate) fn for_output(doc: &ast::Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Option<(ast::Document, Options)> {
    let mut d = doc.clone();
    let mut o = opts.clone();
    let apply = |d: &mut ast::Document, b: &ast::OutputBlock| {
        for (k, v) in &b.header {
            match d.header.iter_mut().find(|(hk, _)| hk == k) {
                Some(slot) => slot.1 = v.clone(),
                None => d.header.push((k.clone(), v.clone())),
            }
        }
        d.globals.extend(b.globals.iter().cloned());
        d.style.extend(b.style.iter().cloned());
    };
    match &opts.part {
        None => {
            for b in doc.outputs.iter().filter(|b| b.target == ast::OutputTarget::Score) {
                apply(&mut d, b);
            }
        }
        Some(h) => {
            let players = part_score_players(doc, h);
            let group = part_score_groups(doc).into_iter().find(|g| g.0 == h).map(|g| g.2.map(String::from));
            if group.is_none() && !doc.parts.iter().any(|p| &p.handle == h) {
                let mut all: Vec<&str> = doc.parts.iter().map(|p| p.handle.as_str()).collect();
                all.extend(part_score_groups(doc).into_iter().map(|g| g.0));
                diags.push(Diagnostic::error(sources, ast::Span::default(), format!("no part is labelled `@{h}`; the parts are: {}", all.join(", "))));
                return None;
            }
            // A part score of several players shows its name in the title block.
            if let Some(Some(name)) = &group {
                if !d.header.iter().any(|(k, _)| k == "instrument") {
                    d.header.push(("instrument".into(), name.clone()));
                }
            }
            // Part scores are never condensed and combine empty bars into multi-bar rests.
            for (k, v) in [("condense.enabled", serde_json::Value::Bool(false)), ("rests.multi-rests", serde_json::Value::String("on".into()))] {
                d.style.push(ast::StyleEntry { key: k.into(), value: v, span: ast::Span::default() });
            }
            for b in &doc.outputs {
                if let ast::OutputTarget::Parts { only } = &b.target {
                    if only.as_ref().map_or(true, |l| l.iter().any(|(x, _)| x == h)) {
                        apply(&mut d, b);
                    }
                }
            }
            for b in &doc.outputs {
                if matches!(&b.target, ast::OutputTarget::Part(x, _) | ast::OutputTarget::Group { label: x, .. } if x == h) {
                    apply(&mut d, b);
                }
            }
            o.parts = Some(players);
        }
    }
    Some((d, o))
}

/// Resolve the effective style: defaults, then the score's `style` blocks,
/// then the host's overrides. Problems become warnings.
pub fn resolve_style(doc: &ast::Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Style {
    let mut layer = serde_json::Map::new();
    for e in &doc.style {
        layer.insert(e.key.clone(), e.value.clone());
    }
    let layer = serde_json::Value::Object(layer);
    let (style, mut problems) = Style::resolve(&[&layer, &opts.style]);
    if style::paper_size_mm(&style.page.size).is_none() {
        let names: Vec<&str> = style::PAPERS.iter().map(|p| p.0).collect();
        problems.push(format!("unknown paper size `{}` for `page.size`; using a4 (use a name such as {}, `auto`, or `210mm x 297mm`)", style.page.size, names[..6].join(", ")));
    }
    for p in problems {
        // Point at the offending entry when it came from the source.
        let span = doc
            .style
            .iter()
            .find(|e| p.contains(&format!("`{}`", e.key)))
            .map(|e| e.span)
            .unwrap_or_default();
        diags.push(Diagnostic::warning(sources, span, p));
    }
    style
}

/// Work out the page geometry and the system width in staff spaces.
pub fn page_for(style: &Style, opts: &Options, staves: usize) -> PageOut {
    let sp = style.staff_space_mm().unwrap_or_else(|| style::auto_staff_space(staves));
    let (w, h) = style.page_size_mm();
    let (mt, mr, mb, ml) = style.margins_mm();
    let fit_width = w.is_none() && opts.line_width_mm.is_none() && opts.width.is_none();
    let line_mm = match (opts.line_width_mm, w) {
        (Some(l), _) => l,
        (None, Some(w)) => w - ml - mr,
        (None, None) => style::parse_length_mm(&style.page.auto_width).unwrap_or(f64::INFINITY),
    };
    let width = opts.width.unwrap_or(if line_mm.is_finite() { line_mm / sp } else { 1.0e5 });
    PageOut {
        width_mm: w,
        height_mm: h,
        margin_top_mm: mt,
        margin_right_mm: mr,
        margin_bottom_mm: mb,
        margin_left_mm: ml,
        staff_space_mm: sp,
        line_width: width,
        fit_width,
    }
}

/// Parse and check a document without engraving it.
pub fn check(src: &str) -> Vec<Diagnostic> {
    check_project(src, &source::no_loader)
}

/// Parse and check a project without engraving it.
pub fn check_project(src: &str, loader: Loader) -> Vec<Diagnostic> {
    check_project_with(src, loader, &Options::default())
}

/// Parse and check a project with these options.
pub fn check_project_with(src: &str, loader: Loader, opts: &Options) -> Vec<Diagnostic> {
    let (doc, mut diags, sources) = parser::parse_project(src, loader);
    if diags.iter().any(|d| d.is_error()) {
        return diags;
    }
    if !doc.movements.is_empty() {
        work::check(&doc, &sources, opts, &mut diags);
        return diags;
    }
    check_outputs(&doc, &sources, &mut diags);
    let style = resolve_style(&doc, &sources, opts, &mut diags);
    let _ = model::build(&sources, &doc, opts, &style, &mut diags);
    diags
}

/// Included files that `files` does not contain yet (paths relative to the
/// main file's folder). Hosts that cannot hand the engraver a loader (Typst)
/// call this repeatedly, reading each missing file, until it returns nothing.
pub fn missing_includes(src: &str, files: &std::collections::HashMap<String, String>) -> Vec<String> {
    let missing = std::cell::RefCell::new(Vec::<String>::new());
    let loader = |p: &str| -> Result<String, String> {
        match files.get(p) {
            Some(t) => Ok(t.clone()),
            None => {
                missing.borrow_mut().push(p.to_string());
                Err("not loaded".into())
            }
        }
    };
    let _ = parser::parse_project(src, &loader);
    let mut m = missing.into_inner();
    m.dedup();
    m
}

/// Where an included file belongs in a project: the movement and part it is
/// inside, if any. A file that holds a whole `#movement[ … ]` block belongs to
/// that movement. `None` if the main file does not include it.
pub fn file_owner(src: &str, loader: Loader, file: &str) -> Option<ast::FileOwner> {
    let (doc, _, sources) = parser::parse_project(src, loader);
    let mut owner = doc.file_owners.iter().find(|o| o.file == file)?.clone();
    if owner.movement.is_none() {
        owner.movement = doc.movements.iter().position(|m| sources.file_of(m.span.start).name == file);
    }
    Some(owner)
}

/// Every file a project includes, relative to the main file's folder.
pub fn project_files(src: &str, loader: Loader) -> Vec<String> {
    let (_, _, sources) = parser::parse_project(src, loader);
    sources.files.iter().skip(1).map(|f| f.name.clone()).collect()
}
