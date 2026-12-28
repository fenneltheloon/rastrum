//! Diagnostics in the style of the Rust compiler: every error and warning has
//! a code (`E0006`), a message, a primary span with an optional label,
//! secondary labels on related spans, `note:` and `help:` lines, and suggested
//! fixes that show the corrected source.
//!
//! [`Diagnostic::render`] draws one as rustc does:
//!
//! ```text
//! error[E0006]: unknown command `#stacato`
//!  --> score.ras:1:19
//!   |
//! 1 | #part(violin)[ c4 #stacato d e f ]
//!   |                   ^^^^^^^^ not a command or variable
//!   |
//! help: a command with a similar name exists
//!   |
//! 1 | #part(violin)[ c4 #staccato d e f ]
//!   |                   ~~~~~~~~~
//! ```
//!
//! The codes, with a longer explanation and examples of each, are in
//! [`crate::codes`]; `rastrum explain E0006` prints one.

use serde::Serialize;

use crate::ast::{Span, Written};
use crate::source::Sources;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    /// Worth knowing, but nothing is wrong with the score.
    Info,
}

/// A secondary span with a message ("the part was opened here").
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Label {
    pub file: String,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
    pub message: String,
    /// The global span, for [`Diagnostic::relocated`].
    #[serde(skip)]
    pub at: Written,
}

/// A suggested fix: replace `start..end` of `file` with `replacement`.
/// Editors can offer it as a quick fix.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Suggestion {
    pub message: String,
    pub replacement: String,
    pub file: String,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
    /// The words around the fix as they read with it (`c4 #p`).
    pub preview: String,
    /// The global span, for [`Diagnostic::relocated`].
    #[serde(skip)]
    pub at: Written,
}

#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    /// The diagnostic's code, such as `E0006`; `rastrum explain <code>`
    /// describes it. Empty for diagnostics without one.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub code: &'static str,
    pub message: String,
    /// File the problem is in, relative to the main file ("" = the main file).
    pub file: String,
    /// Byte range within that file.
    pub start: usize,
    pub end: usize,
    /// Line and column (in characters) of `start`, from 1. A line of 0 means
    /// the problem has no place in the source (an unknown `--part` label).
    pub line: usize,
    pub column: usize,
    /// Text shown under the primary span.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Related places in the source.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Label>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub help: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<Suggestion>,
    /// The global span, for [`Diagnostic::relocated`].
    #[serde(skip)]
    pub at: Written,
}

impl Diagnostic {
    fn at(sources: &Sources, span: Span, severity: Severity, msg: impl Into<String>) -> Diagnostic {
        let mut d = Diagnostic::unlocated(severity, msg);
        // The default span marks things that have no place in the source.
        if span != Span::default() {
            let (file, line, column, start, end) = sources.locate(span.start, span.end);
            (d.file, d.line, d.column, d.start, d.end) = (file, line, column, start, end);
            d.at = Written(span);
        }
        d
    }
    /// The diagnostic with its places looked up again: `sources` may be a
    /// later version of the project, in which the same spans have moved.
    pub fn relocated(&self, sources: &Sources) -> Diagnostic {
        let mut d = self.clone();
        if d.is_located() {
            (d.file, d.line, d.column, d.start, d.end) = sources.locate(d.at.0.start, d.at.0.end);
        }
        for l in &mut d.labels {
            (l.file, l.line, l.column, l.start, l.end) = sources.locate(l.at.0.start, l.at.0.end);
        }
        for s in &mut d.suggestions {
            (s.file, s.line, s.column, s.start, s.end) = sources.locate(s.at.0.start, s.at.0.end);
            s.preview = suggested(sources, &s.file, s.start, s.end, &s.replacement);
        }
        d
    }
    /// A diagnostic with no place in the source.
    pub fn unlocated(severity: Severity, msg: impl Into<String>) -> Diagnostic {
        Diagnostic {
            severity,
            code: "",
            message: msg.into(),
            file: String::new(),
            start: 0,
            end: 0,
            line: 0,
            column: 0,
            label: String::new(),
            labels: vec![],
            notes: vec![],
            help: vec![],
            suggestions: vec![],
            at: Written::default(),
        }
    }
    pub fn error(sources: &Sources, span: Span, msg: impl Into<String>) -> Diagnostic {
        Self::at(sources, span, Severity::Error, msg)
    }
    pub fn warning(sources: &Sources, span: Span, msg: impl Into<String>) -> Diagnostic {
        Self::at(sources, span, Severity::Warning, msg)
    }
    pub fn info(sources: &Sources, span: Span, msg: impl Into<String>) -> Diagnostic {
        Self::at(sources, span, Severity::Info, msg)
    }
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
    pub fn is_located(&self) -> bool {
        self.line > 0
    }

    // ── builders: each returns `&mut Self` so they chain on a pushed diagnostic ──

    pub fn code(&mut self, code: &'static str) -> &mut Self {
        debug_assert!(crate::codes::explain(code).is_some(), "unregistered diagnostic code {code}");
        self.code = code;
        self
    }
    /// The text under the primary span.
    pub fn label(&mut self, msg: impl Into<String>) -> &mut Self {
        self.label = msg.into();
        self
    }
    /// Mark a related span.
    pub fn secondary(&mut self, sources: &Sources, span: Span, msg: impl Into<String>) -> &mut Self {
        if span != Span::default() {
            let (file, line, column, start, end) = sources.locate(span.start, span.end);
            self.labels.push(Label { file, start, end, line, column, message: msg.into(), at: Written(span) });
        }
        self
    }
    pub fn note(&mut self, msg: impl Into<String>) -> &mut Self {
        self.notes.push(msg.into());
        self
    }
    pub fn help(&mut self, msg: impl Into<String>) -> &mut Self {
        self.help.push(msg.into());
        self
    }
    /// Suggest replacing `span` with `replacement`.
    pub fn suggest(&mut self, sources: &Sources, span: Span, replacement: impl Into<String>, msg: impl Into<String>) -> &mut Self {
        let (file, line, column, start, end) = sources.locate(span.start, span.end);
        let replacement = replacement.into();
        let preview = suggested(sources, &file, start, end, &replacement);
        self.suggestions.push(Suggestion { message: msg.into(), replacement, file, start, end, line, column, preview, at: Written(span) });
        self
    }

    /// The message with its label, notes, help and suggestions, as one line
    /// of text (for tests and plain listings).
    pub fn full_text(&self) -> String {
        let mut s = self.message.clone();
        if !self.label.is_empty() {
            s.push_str(&format!(" ({})", self.label));
        }
        for l in &self.labels {
            s.push_str(&format!("; {}", l.message));
        }
        for n in &self.notes {
            s.push_str(&format!("; note: {n}"));
        }
        for h in &self.help {
            s.push_str(&format!("; help: {h}"));
        }
        for g in &self.suggestions {
            s.push_str(&format!("; help: {}: `{}`", g.message, g.preview));
        }
        s
    }

    /// Draw the diagnostic as rustc does. `name` gives the name to show for a
    /// file (`""` is the main file) and `text` its contents, if available.
    pub fn render(&self, files: &dyn Files, color: bool) -> String {
        Renderer { files, c: Colors::new(color) }.render(self)
    }
}

/// A suggestion's [`preview`](Suggestion::preview).
fn suggested(sources: &Sources, file: &str, start: usize, end: usize, replacement: &str) -> String {
    sources.text_of(file).map_or_else(|| replacement.to_string(), |t| preview(t, start, end, replacement))
}

impl std::fmt::Display for Diagnostic {
    /// One line: `file:line:column: error[E0006]: message`.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let kind = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        };
        if self.is_located() {
            if !self.file.is_empty() {
                write!(f, "{}:", self.file)?;
            }
            write!(f, "{}:{}: ", self.line, self.column)?;
        }
        if self.code.is_empty() {
            write!(f, "{kind}: {}", self.message)
        } else {
            write!(f, "{kind}[{}]: {}", self.code, self.message)
        }
    }
}

/// Adds to a diagnostic that has been pushed: the spans it is given are
/// global ([`Span`]) and located through `sources`.
pub struct Builder<'a> {
    d: &'a mut Diagnostic,
    sources: &'a Sources,
}

impl<'a> Builder<'a> {
    /// Push `d` onto `diags` and return a builder for it.
    pub fn push(diags: &'a mut Vec<Diagnostic>, sources: &'a Sources, d: Diagnostic) -> Builder<'a> {
        diags.push(d);
        Builder { d: diags.last_mut().unwrap(), sources }
    }
    pub fn code(self, code: &'static str) -> Self {
        self.d.code(code);
        self
    }
    pub fn label(self, msg: impl Into<String>) -> Self {
        self.d.label(msg);
        self
    }
    pub fn secondary(self, span: Span, msg: impl Into<String>) -> Self {
        self.d.secondary(self.sources, span, msg);
        self
    }
    pub fn note(self, msg: impl Into<String>) -> Self {
        self.d.note(msg);
        self
    }
    pub fn help(self, msg: impl Into<String>) -> Self {
        self.d.help(msg);
        self
    }
    pub fn suggest(self, span: Span, replacement: impl Into<String>, msg: impl Into<String>) -> Self {
        self.d.suggest(self.sources, span, replacement, msg);
        self
    }
}

/// The source files a renderer reads.
pub trait Files {
    /// The name to show for a file (`""` is the main file).
    fn name(&self, file: &str) -> String;
    /// The file's text.
    fn text(&self, file: &str) -> Option<String>;
    /// The included files (not the main file), where known.
    fn included(&self) -> Vec<String> {
        vec![]
    }
}

/// Files of a parsed project, with the main file shown as `main_name`.
pub struct SourceFiles<'a> {
    pub sources: &'a Sources,
    pub main_name: &'a str,
}

impl Files for SourceFiles<'_> {
    fn name(&self, file: &str) -> String {
        if file.is_empty() {
            self.main_name.to_string()
        } else {
            file.to_string()
        }
    }
    fn text(&self, file: &str) -> Option<String> {
        self.sources.text_of(file).map(str::to_string)
    }
}

/// Files given as a main text and a map of included files.
pub struct MapFiles<'a> {
    pub main_name: &'a str,
    pub main: &'a str,
    pub files: &'a std::collections::HashMap<String, String>,
}

impl Files for MapFiles<'_> {
    fn name(&self, file: &str) -> String {
        if file.is_empty() {
            self.main_name.to_string()
        } else {
            file.to_string()
        }
    }
    fn text(&self, file: &str) -> Option<String> {
        if file.is_empty() {
            Some(self.main.to_string())
        } else {
            self.files.get(file).cloned()
        }
    }
}

/// Render every diagnostic, then a summary line as cargo does
/// (`error: could not engrave `score.ras` due to 2 errors; 1 warning emitted`).
pub fn render_all(diags: &[Diagnostic], files: &dyn Files, color: bool) -> String {
    let mut out = String::new();
    // In source order: the main file first, then each included file.
    let mut sorted: Vec<&Diagnostic> = diags.iter().collect();
    sorted.sort_by(|a, b| (!a.file.is_empty(), &a.file, a.start).cmp(&(!b.file.is_empty(), &b.file, b.start)));
    for d in sorted {
        out.push_str(&d.render(files, color));
        out.push('\n');
    }
    let errors = diags.iter().filter(|d| d.is_error()).count();
    let warnings = diags.iter().filter(|d| d.severity == Severity::Warning).count();
    let c = Colors::new(color);
    let plural = |n: usize, w: &str| if n == 1 { format!("1 {w}") } else { format!("{n} {w}s") };
    if errors > 0 {
        let mut s = format!("could not engrave `{}` due to {}", files.name(""), if errors == 1 { "the previous error".to_string() } else { format!("{errors} previous errors") });
        if warnings > 0 {
            s.push_str(&format!("; {} emitted", plural(warnings, "warning")));
        }
        out.push_str(&format!("{}{}\n", c.paint(c.error, "error"), c.paint(c.bold, &format!(": {s}"))));
    } else if warnings > 0 {
        out.push_str(&format!("{}{}\n", c.paint(c.warning, "warning"), c.paint(c.bold, &format!(": `{}` generated {}", files.name(""), plural(warnings, "warning")))));
    }
    out
}

struct Colors {
    on: bool,
    error: &'static str,
    warning: &'static str,
    info: &'static str,
    blue: &'static str,
    bold: &'static str,
    green: &'static str,
}

impl Colors {
    fn new(on: bool) -> Colors {
        Colors { on, error: "\x1b[1;31m", warning: "\x1b[1;33m", info: "\x1b[1;36m", blue: "\x1b[1;34m", bold: "\x1b[1m", green: "\x1b[1;32m" }
    }
    fn paint(&self, code: &str, s: &str) -> String {
        if self.on && !s.is_empty() {
            format!("{code}{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
}

struct Renderer<'a> {
    files: &'a dyn Files,
    c: Colors,
}

/// A mark under a line: columns `from..to` (in characters), primary or not.
struct Mark {
    from: usize,
    to: usize,
    primary: bool,
    message: String,
}

impl Renderer<'_> {
    fn render(&self, d: &Diagnostic) -> String {
        let c = &self.c;
        let (kind, color) = match d.severity {
            Severity::Error => ("error", c.error),
            Severity::Warning => ("warning", c.warning),
            Severity::Info => ("info", c.info),
        };
        let head = if d.code.is_empty() { kind.to_string() } else { format!("{kind}[{}]", d.code) };
        let mut out = format!("{}{}\n", c.paint(color, &head), c.paint(c.bold, &format!(": {}", d.message)));

        // Every line number shown decides the gutter width.
        let mut max_line = if d.is_located() { d.line } else { 0 };
        for l in &d.labels {
            max_line = max_line.max(l.line);
        }
        for s in &d.suggestions {
            max_line = max_line.max(s.line + s.replacement.matches('\n').count());
        }
        let w = max_line.to_string().len().max(1);
        let gutter = |s: &str| c.paint(c.blue, &format!("{:>w$} |", s));
        let empty = format!("{}\n", gutter(""));

        // Group the primary span and the labels by file, main file first.
        let mut files: Vec<String> = vec![];
        if d.is_located() {
            files.push(d.file.clone());
        }
        for l in &d.labels {
            if !files.contains(&l.file) {
                files.push(l.file.clone());
            }
        }
        let mut snippet = false;
        for (fi, file) in files.iter().enumerate() {
            let text = self.files.text(file);
            let (line, col) = if fi == 0 && d.is_located() {
                (d.line, d.column)
            } else {
                let l = d.labels.iter().find(|l| &l.file == file).unwrap();
                (l.line, l.column)
            };
            let arrow = if fi == 0 { "-->" } else { ":::" };
            out.push_str(&format!("{}{} {}:{line}:{col}\n", " ".repeat(w), c.paint(c.blue, arrow), self.files.name(file)));
            let Some(text) = text else { continue };
            snippet = true;
            let mut spans: Vec<(usize, usize, bool, &str)> = vec![];
            if fi == 0 && d.is_located() {
                spans.push((d.start, d.end, true, &d.label));
            }
            for l in d.labels.iter().filter(|l| &l.file == file) {
                spans.push((l.start, l.end, false, &l.message));
            }
            out.push_str(&empty);
            out.push_str(&self.snippet(&text, &spans, w, color));
        }
        let notes = d.notes.iter().map(|n| ("note", n)).chain(d.help.iter().map(|h| ("help", h)));
        let mut first = true;
        for (k, msg) in notes {
            if first && snippet {
                out.push_str(&empty);
            }
            first = false;
            let pad = " ".repeat(w + 3 + k.len() + 2);
            let msg = msg.replace('\n', &format!("\n{pad}"));
            out.push_str(&format!("{} {}: {msg}\n", c.paint(c.blue, &format!("{:>w$} =", "")), c.paint(c.bold, k)));
        }
        for s in &d.suggestions {
            out.push_str(&self.suggestion(s, w));
        }
        out
    }

    /// The lines of `text` that the spans touch, with their marks.
    fn snippet(&self, text: &str, spans: &[(usize, usize, bool, &str)], w: usize, color: &str) -> String {
        let c = &self.c;
        let lines: Vec<&str> = text.split('\n').collect();
        let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
        let line_of = |off: usize| starts.partition_point(|&s| s <= off).saturating_sub(1);
        let mut by_line: std::collections::BTreeMap<usize, Vec<Mark>> = Default::default();
        for &(s, e, primary, msg) in spans {
            let s = s.min(text.len());
            let li = line_of(s);
            let line = lines[li];
            let ls = starts[li];
            // A span over several lines is marked to the end of its first line.
            let e = e.clamp(s, ls + line.len());
            let from = chars(&detab(&line[..floor(line, s - ls)]));
            let to = (from + chars(&detab(&line[floor(line, s - ls)..floor(line, e - ls)]))).max(from + 1);
            by_line.entry(li).or_default().push(Mark { from, to, primary, message: msg.to_string() });
        }
        let gutter = |s: &str| c.paint(c.blue, &format!("{:>w$} |", s));
        let mut out = String::new();
        let mut prev: Option<usize> = None;
        for (li, mut marks) in by_line {
            if let Some(p) = prev {
                if li == p + 2 {
                    out.push_str(&format!("{} {}\n", gutter(&(p + 2).to_string()), detab(lines[p + 1])));
                } else if li > p + 2 {
                    out.push_str(&format!("{}\n", c.paint(c.blue, "...")));
                }
            }
            prev = Some(li);
            out.push_str(&format!("{} {}\n", gutter(&(li + 1).to_string()), detab(lines[li])));
            marks.sort_by_key(|m| (m.from, !m.primary));
            let width = marks.iter().map(|m| m.to).max().unwrap_or(0);
            let mut row: Vec<(char, bool)> = vec![(' ', false); width];
            for m in &marks {
                for cell in &mut row[m.from..m.to] {
                    *cell = (if m.primary { '^' } else { '-' }, m.primary);
                }
            }
            let paint_row = |row: &[(char, bool)]| -> String { row.iter().map(|&(ch, p)| if ch == ' ' { " ".to_string() } else { c.paint(if p { color } else { c.blue }, &ch.to_string()) }).collect() };
            let col = |m: &Mark| m.from;
            // The rightmost labelled mark's message goes on the marker row;
            // the others hang below on connectors, as rustc draws them.
            let labelled: Vec<&Mark> = marks.iter().filter(|m| !m.message.is_empty()).collect();
            let inline = labelled.iter().copied().max_by_key(|m| m.from).filter(|m| marks.iter().all(|o| o.from <= m.from || std::ptr::eq(o, *m)));
            let mut line = paint_row(&row);
            if let Some(m) = inline {
                line.push(' ');
                line.push_str(&c.paint(if m.primary { color } else { c.blue }, &m.message));
            }
            out.push_str(&format!("{} {}\n", gutter(""), line.trim_end()));
            let hanging: Vec<&Mark> = labelled.into_iter().filter(|m| inline.map_or(true, |i| !std::ptr::eq(*m, i))).collect();
            for (k, m) in hanging.iter().enumerate().rev() {
                let mut bar = vec![(' ', false); col(m) + 1];
                for o in &hanging[..=k] {
                    bar[col(o)] = ('|', o.primary);
                }
                out.push_str(&format!("{} {}\n", gutter(""), paint_row(&bar).trim_end()));
                let mut bar = vec![(' ', false); col(m)];
                for o in &hanging[..k] {
                    bar[col(o)] = ('|', o.primary);
                }
                out.push_str(&format!("{} {}{}\n", gutter(""), paint_row(&bar), c.paint(if m.primary { color } else { c.blue }, &m.message)));
            }
        }
        out
    }

    /// `help: message` and the line as it would read with the fix.
    fn suggestion(&self, s: &Suggestion, w: usize) -> String {
        let c = &self.c;
        let mut out = format!("{}: {}\n", c.paint(c.bold, "help"), s.message);
        let gutter = |n: &str| c.paint(c.blue, &format!("{:>w$} |", n));
        let Some(text) = self.files.text(&s.file) else {
            out.push_str(&format!("{} {}\n", gutter(""), s.replacement));
            return out;
        };
        let start = floor(&text, s.start.min(text.len()));
        let end = floor(&text, s.end.clamp(start, text.len()));
        let ls = text[..start].rfind('\n').map_or(0, |i| i + 1);
        let le = text[end..].find('\n').map_or(text.len(), |i| end + i);
        let before = &text[ls..start];
        let after = &text[end..le];
        let fixed = format!("{before}{}{after}", s.replacement);
        out.push_str(&format!("{}\n", gutter("")));
        if s.replacement.is_empty() {
            // A deletion: show the line as it is, with the removed part marked.
            out.push_str(&format!("{} {}\n", gutter(&s.line.to_string()), detab(&text[ls..le])));
            let from = detab(before).chars().count();
            let n = detab(&text[start..end]).chars().count().max(1);
            out.push_str(&format!("{} {}{}\n", gutter(""), " ".repeat(from), c.paint(c.error, &"-".repeat(n))));
            return out;
        }
        let mark = if start == end { '+' } else { '~' };
        for (i, l) in fixed.split('\n').enumerate() {
            let n = s.line + i;
            out.push_str(&format!("{} {}\n", gutter(&n.to_string()), detab(l)));
            // Mark the replaced text on each line it covers.
            let (from, to) = if fixed.matches('\n').count() == 0 {
                let from = detab(before).chars().count();
                (from, from + detab(&s.replacement).chars().count())
            } else if i == 0 {
                let from = detab(before).chars().count();
                (from, detab(l).chars().count())
            } else if i == fixed.matches('\n').count() {
                (0, detab(l).chars().count() - detab(after).chars().count())
            } else {
                (0, detab(l).chars().count())
            };
            if to > from {
                out.push_str(&format!("{} {}{}\n", gutter(""), " ".repeat(from), c.paint(c.green, &mark.to_string().repeat(to - from))));
            }
        }
        out
    }
}

/// The words around `start..end` of `text` once it reads `replacement`.
fn preview(text: &str, start: usize, end: usize, replacement: &str) -> String {
    let start = floor(text, start);
    let end = floor(text, end.max(start));
    let before = &text[..start];
    let after = &text[end..];
    let from = before.rfind(char::is_whitespace).map_or(0, |i| i + before[i..].chars().next().unwrap().len_utf8());
    let to = after.find(char::is_whitespace).unwrap_or(after.len());
    format!("{}{replacement}{}", &before[from..], &after[..to])
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn floor(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn detab(s: &str) -> String {
    s.trim_end_matches('\r').replace('\t', "    ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(src: &str) -> Sources {
        Sources::single(src)
    }

    fn render(src: &str, d: &Diagnostic) -> String {
        let s = files(src);
        d.render(&SourceFiles { sources: &s, main_name: "score.ras" }, false)
    }

    #[test]
    fn primary_label_and_help() {
        let src = "#part(violin)[ c4 #stacato d e f ]";
        let s = files(src);
        let mut d = Diagnostic::error(&s, s.span(0, 18, 26), "unknown command `#stacato`");
        d.code("E0006").label("not a command or variable").help("define variables with `#let name = [ … ]`");
        let out = render(src, &d);
        assert_eq!(
            out,
            "error[E0006]: unknown command `#stacato`\n --> score.ras:1:19\n  |\n1 | #part(violin)[ c4 #stacato d e f ]\n  |                   ^^^^^^^^ not a command or variable\n  |\n  = help: define variables with `#let name = [ … ]`\n"
        );
    }

    #[test]
    fn secondary_labels_hang_below() {
        let src = "#part(violin)[ c4 d e f\n";
        let s = files(src);
        let mut d = Diagnostic::error(&s, s.span(0, 23, 24), "unclosed part");
        d.secondary(&s, s.span(0, 13, 14), "the part opens here");
        let out = render(src, &d);
        assert!(out.contains("1 | #part(violin)[ c4 d e f\n  |              -         ^\n  |              |\n  |              the part opens here\n"), "{out}");
    }

    #[test]
    fn suggestion_shows_fixed_line() {
        let src = "#part(violin)[ c4\\p d ]";
        let s = files(src);
        let mut d = Diagnostic::error(&s, s.span(0, 17, 18), "commands are not written with `\\`");
        d.suggest(&s, s.span(0, 17, 18), "-", "attach the dynamic with `-`");
        let out = render(src, &d);
        assert!(out.ends_with("help: attach the dynamic with `-`\n  |\n1 | #part(violin)[ c4-p d ]\n  |                  ~\n"), "{out}");
        let mut d = Diagnostic::error(&s, s.span(0, 17, 17), "x");
        d.suggest(&s, s.span(0, 17, 17), " ", "add a space");
        assert!(render(src, &d).contains("1 | #part(violin)[ c4 \\p d ]\n  |                  +\n"));
    }

    #[test]
    fn lines_far_apart_are_elided() {
        let src = "a\nb\nc\nd\ne\n";
        let s = files(src);
        let mut d = Diagnostic::warning(&s, s.span(0, 8, 9), "w");
        d.secondary(&s, s.span(0, 0, 1), "here");
        let out = render(src, &d);
        assert!(out.contains("1 | a\n  | - here\n...\n5 | e\n  | ^\n"), "{out}");
    }

    #[test]
    fn unlocated_has_no_snippet() {
        let d = Diagnostic::unlocated(Severity::Error, "no part is labelled `@oboe`");
        assert_eq!(render("", &d), "error: no part is labelled `@oboe`\n");
    }
}
