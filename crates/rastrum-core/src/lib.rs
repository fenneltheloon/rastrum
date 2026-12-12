//! Rastrum: a music markup language and engraving engine.
//!
//! The pipeline is `parse` → `model::build` (semantic score) → `layout::engrave`
//! (spacing, line breaking, drawing) → [`Output`] (one SVG per system plus text
//! overlays that the host, usually Typst, places using its own fonts).
//!
//! Projects can span several files (`include "path"`); pass a loader to
//! [`engrave_project`]. All engraving settings live in [`style::Style`], which
//! the score's `style { … }` blocks and [`Options::style`] override.

mod accidentals;
pub mod ast;
pub mod commands;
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

use serde::{Deserialize, Serialize};

pub use render::{Output, PageOut, SystemOut, TextItem};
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
    /// Render only these parts (by index or instrument id / name), e.g. for part extraction.
    pub parts: Option<Vec<String>>,
    /// Embed text as `<text>` elements in the SVG (for standalone SVG use).
    pub embed_text: bool,
    /// Style overrides, applied over the score's own `style { … }` blocks.
    /// Nested (`{"beams": {"thickness": 0.6}}`) or dotted (`{"beams.thickness": 0.6}`).
    pub style: serde_json::Value,
}

impl Default for Options {
    fn default() -> Self {
        Options { width: None, line_width_mm: None, transpose: None, parts: None, embed_text: false, style: serde_json::Value::Null }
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
    let style = resolve_style(&doc, &sources, opts, &mut diags);
    let score = model::build(&sources, &doc, opts, &style, &mut diags);
    if diags.iter().any(|d| d.is_error()) {
        return Err(diags);
    }
    let page = page_for(&style, opts, score.staves.len());
    let mut out = layout::engrave(&score, &style, &page, opts);
    out.diagnostics = diags;
    Ok(out)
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
    let (doc, mut diags, sources) = parser::parse_project(src, loader);
    if diags.iter().any(|d| d.is_error()) {
        return diags;
    }
    let opts = Options::default();
    let style = resolve_style(&doc, &sources, &opts, &mut diags);
    let _ = model::build(&sources, &doc, &opts, &style, &mut diags);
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
