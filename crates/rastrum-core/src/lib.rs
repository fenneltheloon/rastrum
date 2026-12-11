//! Rastrum: a music markup language and engraving engine.
//!
//! The pipeline is `parse` → `model::build` (semantic score) → `layout::engrave`
//! (spacing, line breaking, drawing) → [`Output`] (one SVG per system plus text
//! overlays that the host, usually Typst, places using its own fonts).

pub mod ast;
pub mod glyphs;
pub mod instruments;
pub mod layout;
pub mod model;
pub mod parser;
pub mod pitch;
pub mod render;

use serde::{Deserialize, Serialize};

pub use render::{Output, SystemOut, TextItem};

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
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}

impl Diagnostic {
    fn at(src: &str, span: ast::Span, severity: Severity, msg: impl Into<String>) -> Diagnostic {
        let start = span.start.min(src.len());
        let before = &src[..start];
        let line = before.matches('\n').count() + 1;
        let column = before.rfind('\n').map_or(start, |i| start - i - 1) + 1;
        Diagnostic { severity, message: msg.into(), start, end: span.end.min(src.len()), line, column }
    }
    pub fn error(src: &str, span: ast::Span, msg: impl Into<String>) -> Diagnostic {
        Self::at(src, span, Severity::Error, msg)
    }
    pub fn warning(src: &str, span: ast::Span, msg: impl Into<String>) -> Diagnostic {
        Self::at(src, span, Severity::Warning, msg)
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
        write!(f, "{}:{}: {kind}: {}", self.line, self.column, self.message)
    }
}

/// Engraving options. All lengths are in staff spaces unless stated otherwise.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Options {
    /// Width available for each system, in staff spaces.
    pub width: f64,
    /// Override the score's `transpose` setting: "written" or "concert".
    pub transpose: Option<String>,
    /// Render only these parts (by index or instrument id / name), e.g. for part extraction.
    pub parts: Option<Vec<String>>,
    /// Horizontal spacing multiplier (1.0 = default; larger is looser).
    pub spacing: f64,
    /// Minimum gap between staves (in staff spaces between outer lines).
    pub staff_gap: f64,
    /// Show instrument names at the start of systems.
    pub instrument_names: bool,
    /// Show measure numbers at the start of each system.
    pub measure_numbers: bool,
    /// Embed text as `<text>` elements in the SVG (for standalone SVG use).
    pub embed_text: bool,
    /// Do not stretch the final system to the full width.
    pub ragged_last: Option<bool>,
    /// Do not justify any system.
    pub ragged: bool,
    /// Treat consecutive full-measure rests in all staves as one multi-measure rest.
    pub condense_rests: Option<bool>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            width: 100.0,
            transpose: None,
            parts: None,
            spacing: 1.0,
            staff_gap: 6.0,
            instrument_names: true,
            measure_numbers: true,
            embed_text: false,
            ragged_last: None,
            ragged: false,
            condense_rests: None,
        }
    }
}

/// Parse and engrave a Rastrum document.
///
/// Returns the output (possibly with warnings in `output.diagnostics`) or the
/// list of diagnostics if any error prevented engraving.
pub fn engrave(src: &str, opts: &Options) -> Result<Output, Vec<Diagnostic>> {
    let (doc, mut diags) = parser::parse(src);
    if diags.iter().any(|d| d.is_error()) {
        return Err(diags);
    }
    let score = model::build(src, &doc, opts, &mut diags);
    if diags.iter().any(|d| d.is_error()) {
        return Err(diags);
    }
    let mut out = layout::engrave(&score, opts);
    out.diagnostics = diags;
    Ok(out)
}

/// Parse and check a document without engraving it.
pub fn check(src: &str) -> Vec<Diagnostic> {
    let (doc, mut diags) = parser::parse(src);
    if diags.iter().any(|d| d.is_error()) {
        return diags;
    }
    let _ = model::build(src, &doc, &Options::default(), &mut diags);
    diags
}
