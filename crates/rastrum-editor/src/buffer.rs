//! The text of an open file: editing, the cursor and selection, undo.
//! Everything counts in bytes; the cursor is always between characters.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// Where a key moves the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up(usize),
    Down(usize),
    WordLeft,
    WordRight,
    /// The first character of the line that is not a space, or the start.
    Home,
    End,
    Start,
    Finish,
}

/// One change: `removed` at `at` became `inserted`.
#[derive(Clone, Debug)]
struct Change {
    at: usize,
    removed: String,
    inserted: String,
    /// Cursor and anchor before and after.
    before: (usize, usize),
    after: (usize, usize),
    /// Typing goes on in the same undo step.
    open: bool,
}

/// The lines a change touched, for the highlighter: `lines.start` is the
/// first, `lines` the old ones, `new` how many are there now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touched {
    pub lines: Range<usize>,
    pub new: usize,
}

#[derive(Debug, Default)]
pub struct Buffer {
    text: String,
    /// Where each line starts.
    starts: Vec<usize>,
    cursor: usize,
    /// The other end of the selection; the cursor when there is none.
    anchor: usize,
    /// The column Up and Down aim for.
    goal: Option<usize>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// `undo.len()` when the text was last saved, if it can come back.
    saved: Option<usize>,
    /// The file has CRLF line ends: the text here has LF.
    crlf: bool,
    /// Changes the highlighter has not seen.
    touched: Vec<Touched>,
}

fn is_word(g: &str) -> bool {
    g.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_')
}

impl Buffer {
    pub fn new(text: &str) -> Buffer {
        let crlf = text.contains("\r\n");
        let text = if crlf { text.replace("\r\n", "\n") } else { text.to_string() };
        let mut b = Buffer { text, crlf, saved: Some(0), ..Default::default() };
        b.starts = rastrum_ide::syntax::line_starts(&b.text);
        b
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text to write to the file.
    pub fn to_disk(&self) -> String {
        if self.crlf { self.text.replace('\n', "\r\n") } else { self.text.clone() }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn selection(&self) -> Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// The bytes of a line, without its line end.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let start = self.starts[line];
        let end = self.starts.get(line + 1).map_or(self.text.len(), |e| e - 1);
        start..end
    }

    pub fn line(&self, line: usize) -> &str {
        &self.text[self.line_range(line)]
    }

    pub fn line_of(&self, offset: usize) -> usize {
        self.starts.partition_point(|s| *s <= offset) - 1
    }

    /// The line and column of an offset, from 0, in characters as drawn.
    pub fn line_column(&self, offset: usize) -> (usize, usize) {
        let line = self.line_of(offset);
        (line, self.text[self.starts[line]..offset].graphemes(true).count())
    }

    /// The offset of a line and column, or the closest there is.
    pub fn offset(&self, line: usize, column: usize) -> usize {
        let r = self.line_range(line.min(self.line_count() - 1));
        self.text[r.clone()].grapheme_indices(true).nth(column).map_or(r.end, |(i, _)| r.start + i)
    }

    pub fn is_dirty(&self) -> bool {
        self.saved != Some(self.undo.len())
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.undo.len());
        self.close_step();
    }

    /// The changes since the last call, oldest first.
    pub fn take_touched(&mut self) -> Vec<Touched> {
        std::mem::take(&mut self.touched)
    }

    fn close_step(&mut self) {
        if let Some(c) = self.undo.last_mut() {
            c.open = false;
        }
    }

    fn clamp(&self, offset: usize) -> usize {
        let mut o = offset.min(self.text.len());
        while !self.text.is_char_boundary(o) {
            o -= 1;
        }
        o
    }

    fn put(&mut self, range: Range<usize>, with: &str) {
        let (first, last) = (self.line_of(range.start), self.line_of(range.end));
        self.text.replace_range(range.clone(), with);
        let new: Vec<usize> = with.match_indices('\n').map(|(i, _)| range.start + i + 1).collect();
        self.touched.push(Touched { lines: first..last + 1, new: new.len() + 1 });
        let tail = first + 1 + new.len();
        self.starts.splice(first + 1..last + 1, new);
        for s in &mut self.starts[tail..] {
            *s = *s - range.len() + with.len();
        }
    }

    /// Replace a range as one undo step, and put the cursor at its end.
    pub fn replace(&mut self, range: Range<usize>, with: &str) {
        let after = range.start + with.len();
        self.change(range, with, (after, after), false);
    }

    fn change(&mut self, range: Range<usize>, with: &str, after: (usize, usize), typing: bool) {
        let range = self.clamp(range.start)..self.clamp(range.end).max(self.clamp(range.start));
        if range.is_empty() && with.is_empty() {
            return;
        }
        let removed = self.text[range.clone()].to_string();
        let before = (self.cursor, self.anchor);
        self.put(range.clone(), with);
        self.redo.clear();
        if self.saved.is_some_and(|s| s > self.undo.len()) {
            self.saved = None;
        }
        (self.cursor, self.anchor) = after;
        self.goal = None;
        // Letters typed in a row are undone together, a word at a time.
        if typing && self.saved != Some(self.undo.len()) {
            if let Some(last) = self.undo.last_mut().filter(|c| c.open && removed.is_empty() && c.after == before) {
                if !with.starts_with(char::is_whitespace) || last.inserted.ends_with(char::is_whitespace) {
                    last.inserted.push_str(with);
                    last.after = after;
                    return;
                }
            }
        }
        self.close_step();
        self.undo.push(Change { at: range.start, removed, inserted: with.to_string(), before, after, open: typing });
    }

    pub fn undo(&mut self) {
        if let Some(c) = self.undo.pop() {
            self.put(c.at..c.at + c.inserted.len(), &c.removed);
            (self.cursor, self.anchor) = c.before;
            self.goal = None;
            self.redo.push(c);
        }
    }

    pub fn redo(&mut self) {
        if let Some(mut c) = self.redo.pop() {
            self.put(c.at..c.at + c.removed.len(), &c.inserted);
            (self.cursor, self.anchor) = c.after;
            self.goal = None;
            c.open = false;
            self.undo.push(c);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Type or paste `text` over the selection.
    pub fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let sel = self.selection();
        let after = sel.start + text.len();
        let typing = text.graphemes(true).count() == 1 && text != "\n";
        self.change(sel, &text, (after, after), typing);
    }

    /// A new line, indented as this one, and a step more after an open
    /// bracket; a bracket right after the cursor goes on a line of its own.
    pub fn newline(&mut self) {
        let sel = self.selection();
        let line = self.line_range(self.line_of(sel.start));
        let before = &self.text[line.start..sel.start];
        let indent: String = before.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        let opened = before.trim_end().ends_with(['[', '(', '{']);
        let closes = self.text[sel.end..].starts_with([']', ')', '}']);
        let mut new = format!("\n{indent}");
        if opened {
            new.push_str("  ");
        }
        let at = sel.start + new.len();
        if opened && closes {
            new.push_str(&format!("\n{indent}"));
        }
        self.change(sel, &new, (at, at), false);
    }

    pub fn backspace(&mut self, word: bool) {
        let mut sel = self.selection();
        if sel.is_empty() {
            let line = self.line_range(self.line_of(sel.start));
            let before = &self.text[line.start..sel.start];
            sel.start = if word {
                self.target(Motion::WordLeft).0
            } else if !before.is_empty() && before.len() % 2 == 0 && before.bytes().all(|b| b == b' ') {
                // A step of indentation.
                sel.start - 2
            } else {
                self.target(Motion::Left).0
            };
        }
        self.change(sel.clone(), "", (sel.start, sel.start), false);
    }

    pub fn delete(&mut self, word: bool) {
        let mut sel = self.selection();
        if sel.is_empty() {
            sel.end = self.target(if word { Motion::WordRight } else { Motion::Right }).0;
        }
        self.change(sel.clone(), "", (sel.start, sel.start), false);
    }

    /// Where a motion leads, and the column to keep for the next one.
    fn target(&self, m: Motion) -> (usize, Option<usize>) {
        let at = self.cursor;
        let vertical = |line: Option<usize>, edge: usize| {
            let col = self.goal.unwrap_or_else(|| self.line_column(at).1);
            (line.map_or(edge, |l| self.offset(l, col)), Some(col))
        };
        let line = self.line_of(at);
        let to = match m {
            Motion::Left => self.text[..at].grapheme_indices(true).next_back().map_or(0, |(i, _)| i),
            Motion::Right => self.text[at..].graphemes(true).next().map_or(at, |g| at + g.len()),
            Motion::Up(n) => return vertical(if line == 0 { None } else { Some(line.saturating_sub(n)) }, 0),
            Motion::Down(n) => {
                let last = self.line_count() - 1;
                return vertical(if line == last { None } else { Some((line + n).min(last)) }, self.text.len());
            }
            Motion::WordLeft => {
                let mut it = self.text[..at].graphemes(true).rev().peekable();
                let mut to = at;
                while let Some(g) = it.next_if(|g| g.trim().is_empty()) {
                    to -= g.len();
                }
                if let Some(g) = it.next() {
                    to -= g.len();
                    while let Some(n) = it.next_if(|n| is_word(g) && is_word(n)) {
                        to -= n.len();
                    }
                }
                to
            }
            Motion::WordRight => {
                let mut it = self.text[at..].graphemes(true).peekable();
                let mut to = at;
                if let Some(g) = it.next() {
                    to += g.len();
                    while let Some(n) = it.next_if(|n| is_word(g) && is_word(n)) {
                        to += n.len();
                    }
                }
                while let Some(g) = it.next_if(|g| g.trim().is_empty()) {
                    to += g.len();
                }
                to
            }
            Motion::Home => {
                let r = self.line_range(line);
                let text = &self.text[r.clone()];
                let first = r.start + text.len() - text.trim_start().len();
                if at == first { r.start } else { first }
            }
            Motion::End => self.line_range(line).end,
            Motion::Start => 0,
            Motion::Finish => self.text.len(),
        };
        (to, None)
    }

    pub fn go(&mut self, m: Motion, select: bool) {
        let sel = self.selection();
        // Left and Right leave a selection at its end on that side.
        let (to, goal) = match m {
            Motion::Left if !select && !sel.is_empty() => (sel.start, None),
            Motion::Right if !select && !sel.is_empty() => (sel.end, None),
            _ => self.target(m),
        };
        self.place(to, select);
        self.goal = goal;
    }

    /// Put the cursor at an offset, keeping the anchor with `select`.
    pub fn place(&mut self, offset: usize, select: bool) {
        self.cursor = self.clamp(offset);
        if !select {
            self.anchor = self.cursor;
        }
        self.goal = None;
        self.close_step();
    }

    pub fn select(&mut self, range: Range<usize>) {
        self.anchor = self.clamp(range.start);
        self.cursor = self.clamp(range.end);
        self.goal = None;
        self.close_step();
    }

    /// The word around an offset, or the character there.
    pub fn word_at(&self, offset: usize) -> Range<usize> {
        let line = self.line_range(self.line_of(offset));
        let words = self.text[line.clone()].split_word_bound_indices().map(|(i, w)| line.start + i..line.start + i + w.len());
        words.into_iter().find(|r| r.contains(&offset)).unwrap_or(line.end..line.end)
    }

    /// A line with its line end.
    pub fn whole_line_at(&self, offset: usize) -> Range<usize> {
        let r = self.line_range(self.line_of(offset));
        r.start..(r.end + 1).min(self.text.len())
    }

    /// The lines the selection touches.
    fn selected_lines(&self) -> Range<usize> {
        let sel = self.selection();
        let (a, mut b) = (self.line_of(sel.start), self.line_of(sel.end));
        // A selection up to the start of a line leaves that line out.
        if b > a && sel.end == self.starts[b] {
            b -= 1;
        }
        a..b + 1
    }

    /// Rewrite the selected lines, keeping them selected.
    fn map_lines(&mut self, f: impl Fn(&str) -> String) {
        let lines = self.selected_lines();
        let range = self.starts[lines.start]..self.line_range(lines.end - 1).end;
        let new = self.text[range.clone()].split('\n').map(f).collect::<Vec<_>>().join("\n");
        if new == self.text[range.clone()] {
            return;
        }
        let after = if self.selection().is_empty() {
            // Keep the cursor before the same character.
            let from_end = range.end - self.cursor;
            let c = (range.start + new.len()).saturating_sub(from_end).max(range.start);
            (c, c)
        } else {
            (range.start + new.len(), range.start)
        };
        self.change(range, &new, after, false);
    }

    /// Tab: indent the selected lines, or insert spaces.
    pub fn indent(&mut self) {
        if self.selected().contains('\n') {
            self.map_lines(|l| if l.is_empty() { String::new() } else { format!("  {l}") });
        } else {
            let col = self.line_column(self.selection().start).1;
            self.insert(if col % 2 == 0 { "  " } else { " " });
        }
    }

    pub fn outdent(&mut self) {
        self.map_lines(|l| l.strip_prefix("  ").or_else(|| l.strip_prefix(['\t', ' '])).unwrap_or(l).to_string());
    }

    /// Put `//` before the selected lines, or take it away if all have it.
    pub fn toggle_comment(&mut self) {
        let lines = self.selected_lines();
        let commented = lines.clone().map(|l| self.line(l).trim_start()).filter(|l| !l.is_empty()).all(|l| l.starts_with("//"));
        let indent = lines.map(|l| self.line(l)).filter(|l| !l.trim().is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
        self.map_lines(|l| {
            if l.trim().is_empty() {
                l.to_string()
            } else if commented {
                let at = l.len() - l.trim_start().len();
                let rest = &l[at + 2..];
                format!("{}{}", &l[..at], rest.strip_prefix(' ').unwrap_or(rest))
            } else {
                format!("{}// {}", &l[..indent], &l[indent..])
            }
        });
    }

    /// Replace every one of `ranges` (in order) as one undo step.
    pub fn replace_all(&mut self, ranges: &[Range<usize>], with: &str) {
        let (Some(first), Some(last)) = (ranges.first(), ranges.last()) else { return };
        let mut new = String::new();
        let mut at = first.start;
        for r in ranges {
            new.push_str(&self.text[at..r.start]);
            new.push_str(with);
            at = r.end;
        }
        let end = first.start + new.len();
        self.change(first.start..last.end, &new, (end, end), false);
    }
}

/// Every place `needle` stands in `text`; small letters also find capitals.
pub fn find_all(text: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return vec![];
    }
    if needle.chars().any(char::is_uppercase) || !needle.is_ascii() {
        return text.match_indices(needle).map(|(i, m)| i..i + m.len()).collect();
    }
    let (t, n) = (text.as_bytes(), needle.as_bytes());
    let mut out = vec![];
    let mut i = 0;
    while i + n.len() <= t.len() {
        if t[i..i + n.len()].eq_ignore_ascii_case(n) {
            out.push(i..i + n.len());
            i += n.len();
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starts_agree(b: &Buffer) {
        assert_eq!(b.starts, rastrum_ide::syntax::line_starts(&b.text), "{:?}", b.text);
    }

    #[test]
    fn typing_is_undone_by_words() {
        let mut b = Buffer::new("");
        for c in "c4 d".chars() {
            b.insert(&c.to_string());
        }
        assert!(b.is_dirty());
        b.undo();
        assert_eq!(b.text(), "c4");
        b.undo();
        assert_eq!((b.text(), b.is_dirty()), ("", false));
        b.redo();
        b.redo();
        assert_eq!((b.text(), b.cursor()), ("c4 d", 4));
        // Saved in the middle of a word: undo stops there.
        b.mark_saved();
        b.insert("e");
        b.undo();
        assert_eq!((b.text(), b.is_dirty()), ("c4 d", false));
        // Another change instead: the saved text cannot come back by undo.
        b.undo();
        b.insert("x");
        assert!(b.is_dirty());
    }

    #[test]
    fn lines_follow_every_change() {
        let mut b = Buffer::new("#part(flute)[]\nc4\n");
        b.place(13, false);
        b.newline();
        assert_eq!(b.text(), "#part(flute)[\n  \n]\nc4\n");
        assert_eq!(b.cursor(), 16);
        starts_agree(&b);
        b.backspace(false);
        assert_eq!(b.cursor(), 14);
        b.backspace(false);
        starts_agree(&b);
        b.select(0..b.text().len());
        b.insert("a\r\nb");
        assert_eq!(b.text(), "a\nb");
        starts_agree(&b);
        b.undo();
        starts_agree(&b);
        assert_eq!(b.take_touched().last().unwrap(), &Touched { lines: 0..2, new: 4 });
    }

    #[test]
    fn moves_by_characters_words_and_lines() {
        let mut b = Buffer::new("  é4 f#, <c e>\nx\nlonger line");
        b.go(Motion::Home, false);
        assert_eq!(b.cursor(), 2);
        b.go(Motion::Right, false);
        assert_eq!(b.cursor(), 4);
        b.go(Motion::WordRight, true);
        assert_eq!((b.selected(), b.cursor()), ("4 ", 6));
        b.go(Motion::WordRight, false);
        b.go(Motion::End, false);
        b.go(Motion::Down(1), false);
        assert_eq!(b.line_column(b.cursor()), (1, 1));
        b.go(Motion::Down(1), false);
        assert_eq!(b.line_column(b.cursor()), (2, 11), "kept the column");
        b.go(Motion::Up(5), false);
        assert_eq!(b.line_column(b.cursor()), (0, 14));
        assert_eq!(b.word_at(b.offset(2, 2)), b.offset(2, 0)..b.offset(2, 6));
    }

    #[test]
    fn indents_and_comments_lines() {
        let mut b = Buffer::new("a\n  b\n\nc");
        b.select(0..6);
        b.toggle_comment();
        assert_eq!(b.text(), "// a\n//   b\n\nc");
        b.toggle_comment();
        assert_eq!(b.text(), "a\n  b\n\nc");
        b.indent();
        assert_eq!(b.text(), "  a\n    b\n\nc");
        b.outdent();
        b.undo();
        assert_eq!(b.text(), "  a\n    b\n\nc");
        let mut one = Buffer::new("  c4 d");
        one.place(5, false);
        one.toggle_comment();
        assert_eq!((one.text(), one.cursor()), ("  // c4 d", 8));
    }

    #[test]
    fn finds_and_replaces() {
        assert_eq!(find_all("Part part PART", "part").len(), 3);
        assert_eq!(find_all("Part part", "Part"), [0..4]);
        let mut b = Buffer::new("c4 d c4");
        let all = find_all(b.text(), "c4");
        b.replace_all(&all, "e8.");
        assert_eq!(b.text(), "e8. d e8.");
        b.undo();
        assert_eq!(b.text(), "c4 d c4");
    }

    #[test]
    fn windows_line_ends_come_back() {
        let b = Buffer::new("a\r\nb\r\n");
        assert_eq!((b.text(), b.to_disk().as_str()), ("a\nb\n", "a\r\nb\r\n"));
    }
}
