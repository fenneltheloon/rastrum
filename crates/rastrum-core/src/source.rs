//! Source files of a project and the mapping from global byte offsets (used in
//! every [`Span`](crate::ast::Span)) back to a file, line and column.
//!
//! A project is a main file plus any files it pulls in with `#include "path"`.
//! Each file gets a disjoint range of offsets, so spans stay plain integers
//! while diagnostics can still name the file they come from.

use crate::ast::Span;
use crate::diagnostic::Diagnostic;

/// Loads an included file. The path is relative to the main file's folder
/// (already joined with the including file's folder and normalized).
pub type Loader<'a> = &'a dyn Fn(&str) -> Result<String, String>;

/// A loader that refuses every include (used when no file access exists).
pub fn no_loader(path: &str) -> Result<String, String> {
    Err(format!("cannot include `{path}`: no file loader is available here (in Typst, pass `loader: p => read(p)`)"))
}

#[derive(Clone, Debug)]
pub struct SourceFile {
    /// Path relative to the main file's folder; empty for the main file.
    pub name: String,
    pub text: String,
    /// Global offset of the file's first byte.
    pub base: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Sources {
    pub files: Vec<SourceFile>,
    /// The Typst code written in the sources, in the order it was read.
    pub typst: Vec<TypstSource>,
}

/// Typst code written in a score: markup in brackets (`#markup[…]`,
/// `title: […]`), a `text()` argument (`fill: red`) or a show rule's
/// transform. Typst evaluates it when the score is typeset, so its mistakes
/// are found by evaluating `before` + `code` + `after`.
#[derive(Clone, Debug, PartialEq)]
pub struct TypstSource {
    pub kind: TypstKind,
    /// Where `code` is written.
    pub span: Span,
    pub before: String,
    pub code: String,
    pub after: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypstKind {
    /// Markup in text in the music, where dynamics are defined (`#p`).
    Text,
    /// Markup in a header field.
    Header,
    /// An argument of Typst's `text()`.
    Argument,
    /// A show rule's selector and transform.
    Rule,
}

impl TypstSource {
    /// The code as Typst is given it to check.
    pub fn program(&self) -> String {
        format!("{}{}{}", self.before, self.code, self.after)
    }

    /// The place in the sources of the bytes `range` of [`program`]: the
    /// whole of the code when the range is outside it, or when the code is
    /// not in the source letter for letter.
    ///
    /// [`program`]: TypstSource::program
    pub fn span_of(&self, range: std::ops::Range<usize>) -> Span {
        let (at, len) = (self.before.len(), self.code.len());
        if range.start < at || range.start >= at + len || self.span.end - self.span.start != len {
            return self.span;
        }
        let start = self.span.start + range.start - at;
        Span { start, end: (self.span.start + range.end.min(at + len) - at).max(start + 1) }
    }

    /// A Typst error at the bytes `range` of [`program`], reported where the
    /// code is written (E0204).
    ///
    /// [`program`]: TypstSource::program
    pub fn error(&self, sources: &Sources, range: std::ops::Range<usize>, message: String, hints: Vec<String>) -> Diagnostic {
        let (label, note) = match self.kind {
            TypstKind::Text => ("in this Typst markup", "staff and system text in brackets is Typst markup"),
            TypstKind::Header => ("in this Typst markup", "a header field in brackets is Typst markup"),
            TypstKind::Argument => ("in this Typst value", "this is an argument of Typst's `text()`"),
            TypstKind::Rule => ("in this Typst code", "show rules on text are Typst code, which Typst evaluates on the text they select"),
        };
        let mut d = Diagnostic::error(sources, self.span_of(range), message);
        d.code = crate::codes::E0204;
        d.label = label.into();
        d.help = hints;
        d.notes.push(note.into());
        d
    }
}

impl Sources {
    pub fn single(text: &str) -> Sources {
        Sources { files: vec![SourceFile { name: String::new(), text: text.to_string(), base: 0 }], typst: vec![] }
    }

    /// Add a file and return its index.
    pub fn add(&mut self, name: &str, text: String) -> usize {
        let base = self.files.last().map_or(0, |f| f.base + f.text.len() + 1);
        self.files.push(SourceFile { name: name.to_string(), text, base });
        self.files.len() - 1
    }

    pub fn file_of(&self, offset: usize) -> &SourceFile {
        let i = self.files.iter().rposition(|f| f.base <= offset).unwrap_or(0);
        &self.files[i]
    }

    /// (file name, line, column, local start, local end) for a global span.
    pub fn locate(&self, start: usize, end: usize) -> (String, usize, usize, usize, usize) {
        let f = self.file_of(start);
        let ls = start.saturating_sub(f.base).min(f.text.len());
        let le = end.saturating_sub(f.base).clamp(ls, f.text.len());
        let before = &f.text[..floor_char(&f.text, ls)];
        let line = before.matches('\n').count() + 1;
        let column = before[before.rfind('\n').map_or(0, |i| i + 1)..].chars().count() + 1;
        (f.name.clone(), line, column, ls, le)
    }

    pub fn text_of(&self, name: &str) -> Option<&str> {
        self.files.iter().find(|f| f.name == name).map(|f| f.text.as_str())
    }
}

fn floor_char(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Join `path` onto the folder of `from` (both relative to the project root)
/// and normalize `.` and `..` components. Absolute paths (`/x.ras`) are taken
/// from the project root.
pub fn resolve(from: &str, path: &str) -> String {
    let mut parts: Vec<&str> = vec![];
    if !path.starts_with('/') {
        let dir = match from.rfind('/') {
            Some(i) => &from[..i],
            None => "",
        };
        parts.extend(dir.split('/').filter(|p| !p.is_empty()));
    }
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                if parts.last().map_or(true, |l| *l == "..") {
                    parts.push("..");
                } else {
                    parts.pop();
                }
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_paths() {
        assert_eq!(resolve("", "parts/horn.ras"), "parts/horn.ras");
        assert_eq!(resolve("parts/horn.ras", "../lyrics/v1.txt"), "lyrics/v1.txt");
        assert_eq!(resolve("parts/horn.ras", "./x.ras"), "parts/x.ras");
        assert_eq!(resolve("a/b.ras", "/c.ras"), "c.ras");
        assert_eq!(resolve("", "../shared/x.ras"), "../shared/x.ras");
    }

    #[test]
    fn locate_across_files() {
        let mut s = Sources::single("ab\ncd");
        s.add("x.ras", "hello\nworld".into());
        let base = s.files[1].base;
        let (name, line, col, _, _) = s.locate(base + 7, base + 8);
        assert_eq!((name.as_str(), line, col), ("x.ras", 2, 2));
        let (name, line, col, _, _) = s.locate(4, 5);
        assert_eq!((name.as_str(), line, col), ("", 2, 2));
    }
}
