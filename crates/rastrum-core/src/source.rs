//! Source files of a project and the mapping from global byte offsets (used in
//! every [`Span`]) back to a file, line and column.
//!
//! A project is a main file plus any files it pulls in with `#include "path"`.
//! Each file gets disjoint ranges of offsets, so spans stay plain integers
//! while diagnostics can still name the file they come from.
//!
//! A file is divided into segments, one per part, movement or command at the
//! margin, and each segment's range has room to spare. Typing in one part then leaves the
//! offsets of the music in every other part as they were, which lets the
//! model built from it be reused (see [`incremental`](crate::incremental)).
//! Where the segments begin only matters for that: any division gives the
//! same places. An offset is therefore not a position in the project's text;
//! [`Sources`] converts between the two.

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
    /// Its place in [`Sources::files`].
    index: usize,
    /// Where each line starts in `text`.
    lines: Vec<usize>,
    /// Its segments in [`Sources::segments`].
    segments: std::ops::Range<usize>,
}

/// A stretch of a file whose offsets are consecutive.
#[derive(Clone, Copy, Debug)]
struct Segment {
    /// Global offset of its first byte.
    base: usize,
    /// Index of its file.
    file: usize,
    /// Where it starts in the file's text.
    start: usize,
    len: usize,
}

/// Where the segments of `text` start: at its start, and at every line that
/// opens with a command at the margin, or with a part or a movement. The first
/// segment is what comes before any of them, and may be empty, so that a
/// comment written above the first command moves nothing.
fn segment_starts(text: &str, lines: &[usize]) -> Vec<usize> {
    let opens = |l: &&usize| {
        let line = &text[**l..];
        let inner = line.trim_start_matches([' ', '\t']);
        line.starts_with('#') || inner.starts_with("#part(") || inner.starts_with("#movement")
    };
    std::iter::once(0).chain(lines.iter().filter(opens).copied()).collect()
}

#[derive(Clone, Debug, Default)]
pub struct Sources {
    pub files: Vec<SourceFile>,
    /// Every file's segments, by offset.
    segments: Vec<Segment>,
    /// The Typst code written in the sources, in the order it was read.
    pub typst: Vec<TypstSource>,
    /// What the ```` ```typst … ``` ```` blocks of the whole work define, one
    /// entry for each block, in order.
    pub definitions: Vec<Definitions>,
}

/// The definitions of a block of Typst, for the code that may use them.
#[derive(Clone, Debug, PartialEq)]
pub struct Definitions {
    /// The folder its paths are relative to, from the main file's.
    pub dir: String,
    /// Its `let` and `import` statements, without `#`.
    pub statements: Vec<String>,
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
    /// For a block: the folder its paths are relative to, from the main file's.
    pub dir: String,
    /// How many of [`Sources::definitions`] it may use (more than there are:
    /// all of them).
    pub sees: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypstKind {
    /// Markup in text in the music, where dynamics are defined (`#p`).
    Text,
    /// A ```` ```typst … ``` ```` block between the parts and movements.
    Block,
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
    fn span_of(&self, sources: &Sources, range: std::ops::Range<usize>) -> Span {
        let (at, len) = (self.before.len(), self.code.len());
        let (file, written) = sources.range(self.span);
        if range.start < at || range.start >= at + len || written.len() != len {
            return self.span;
        }
        let start = written.start + range.start - at;
        sources.span(file.index, start, (written.start + range.end.min(at + len) - at).max(start + 1))
    }

    /// A Typst error at the bytes `range` of [`program`], reported where the
    /// code is written (E0204).
    ///
    /// [`program`]: TypstSource::program
    pub fn error(&self, sources: &Sources, range: std::ops::Range<usize>, message: String, hints: Vec<String>) -> Diagnostic {
        let (label, note) = match self.kind {
            TypstKind::Text => ("in this Typst markup", "staff and system text in brackets is Typst markup"),
            TypstKind::Block => ("in this Typst code", "a ```typst block is Typst code, which sees what the blocks before it define"),
            TypstKind::Header => ("in this Typst markup", "a header field in brackets is Typst markup"),
            TypstKind::Argument => ("in this Typst value", "this is an argument of Typst's `text()`"),
            TypstKind::Rule => ("in this Typst code", "show rules on text are Typst code, which Typst evaluates on the text they select"),
        };
        let mut d = Diagnostic::error(sources, self.span_of(sources, range), message);
        d.code = crate::codes::E0204;
        d.label = label.into();
        d.help = hints;
        d.notes.push(note.into());
        d
    }
}

impl Sources {
    pub fn single(text: &str) -> Sources {
        let mut s = Sources::default();
        s.add("", text.to_string());
        s
    }

    /// Add a file and return its index.
    pub fn add(&mut self, name: &str, text: String) -> usize {
        let file = self.files.len();
        let lines: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
        let starts = segment_starts(&text, &lines);
        let first = self.segments.len();
        for (i, &start) in starts.iter().enumerate() {
            let len = starts.get(i + 1).copied().unwrap_or(text.len()) - start;
            // At least one offset more than its bytes, for its end.
            let base = self.segments.last().map_or(0, |s| s.base + (s.len + 1).next_power_of_two().max(256));
            self.segments.push(Segment { base, file, start, len });
        }
        self.files.push(SourceFile { name: name.to_string(), text, index: file, lines, segments: first..self.segments.len() });
        file
    }

    fn segment_of(&self, offset: usize) -> &Segment {
        &self.segments[self.segments.partition_point(|s| s.base <= offset).max(1) - 1]
    }

    /// The definitions that `t` may use.
    pub fn definitions_for(&self, t: &TypstSource) -> &[Definitions] {
        &self.definitions[..t.sees.min(self.definitions.len())]
    }

    /// The global span of the bytes `start..end` of file number `file`.
    pub fn span(&self, file: usize, start: usize, end: usize) -> Span {
        let segments = &self.segments[self.files[file].segments.clone()];
        let global = |local: usize| {
            let s = &segments[segments.partition_point(|s| s.start <= local).max(1) - 1];
            s.base + local - s.start
        };
        let first = global(start);
        // The end belongs to the segment of the last byte.
        Span { start: first, end: if end > start { global(end - 1) + 1 } else { first } }
    }

    /// The file a global offset is in, and the position in its text.
    pub fn local(&self, offset: usize) -> (&SourceFile, usize) {
        let s = self.segment_of(offset);
        (&self.files[s.file], s.start + (offset - s.base).min(s.len))
    }

    pub fn file_of(&self, offset: usize) -> &SourceFile {
        self.local(offset).0
    }

    /// The file and the bytes of it that a global span covers. A span that
    /// ends in another file goes to the end of the one it starts in.
    pub fn range(&self, span: Span) -> (&SourceFile, std::ops::Range<usize>) {
        let (f, start) = self.local(span.start);
        let end = if span.end > span.start {
            let (last, at) = self.local(span.end - 1);
            if std::ptr::eq(last, f) { (at + 1).min(f.text.len()) } else { f.text.len() }
        } else {
            start
        };
        (f, start..end.max(start))
    }

    /// The text a global span covers.
    pub fn text_in(&self, span: Span) -> &str {
        let (f, r) = self.range(span);
        f.text.get(r).unwrap_or("")
    }

    /// (file name, line, column, local start, local end) for a global span.
    pub fn locate(&self, start: usize, end: usize) -> (String, usize, usize, usize, usize) {
        let (f, r) = self.range(Span { start, end });
        let at = floor_char(&f.text, r.start);
        let line = f.lines.partition_point(|l| *l <= at);
        let column = f.text[f.lines[line - 1]..at].chars().count() + 1;
        (f.name.clone(), line, column, r.start, r.end)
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
        let x = s.add("x.ras", "hello\nworld".into());
        let base = s.span(x, 0, 1).start;
        let (name, line, col, _, _) = s.locate(base + 7, base + 8);
        assert_eq!((name.as_str(), line, col), ("x.ras", 2, 2));
        let at = s.span(0, 4, 5);
        let (name, line, col, _, _) = s.locate(at.start, at.end);
        assert_eq!((name.as_str(), line, col), ("", 2, 2));
    }

    #[test]
    fn segments_keep_their_offsets() {
        let text = |first: &str| format!("#key(d)\n#part(flute)[\n  {first}\n]\n  #part(oboe)[ é4 d ]\n");
        let (a, b) = (text("c4 d"), text("c4 d e f // more\n"));
        let (sa, sb) = (Sources::single(&a), Sources::single(&b));
        let (la, lb) = (a.find("d ]").unwrap(), b.find("d ]").unwrap());
        assert_ne!(la, lb);
        // Longer music in the flute leaves the oboe's offsets as they were…
        let span = sa.span(0, la, la + 1);
        assert_eq!(span, sb.span(0, lb, lb + 1));
        // …and they are found where each text has them.
        assert_eq!(sa.locate(span.start, span.end), (String::new(), 5, 19, la, la + 1));
        assert_eq!(sb.locate(span.start, span.end), (String::new(), 6, 19, lb, lb + 1));
        // So does a comment above the first command.
        let c = Sources::single(&format!("// above\n{a}"));
        assert_eq!(span, c.span(0, la + 9, la + 10));
        // Every range of the text comes back, across segments too.
        for s in 0..a.len() {
            for e in s..=a.len() {
                assert_eq!(sa.range(sa.span(0, s, e)).1, s..e);
            }
        }
    }
}
