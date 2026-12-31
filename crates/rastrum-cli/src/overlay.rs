//! Unsaved editor buffers. The language server records the text of every
//! open file here, and the compiler reads a file from here before the disk,
//! so diagnostics and the preview follow typing, not saving.
//!
//! Each buffer also remembers its edits. What was compiled a while ago (the
//! preview's source map, the notes behind the inlay hints) keeps the
//! [`Revision`] of the text it was made from, and finds its places in the
//! text as it is now through the edits since.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// A state of an open file's text. The default is a file read from disk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Revision(u64);

/// One change: bytes `start..old_end` became `start..new_end`.
#[derive(Clone, Copy, Debug)]
struct Edit {
    /// The revision the edit made.
    made: Revision,
    start: usize,
    old_end: usize,
    new_end: usize,
}

struct Buffer {
    text: String,
    /// The revision of the text the file was opened with.
    opened: Revision,
    edits: Vec<Edit>,
}

impl Buffer {
    fn revision(&self) -> Revision {
        self.edits.last().map_or(self.opened, |e| e.made)
    }

    /// The edits made after `rev`: none if the buffer does not go back to it.
    fn since(&self, rev: Revision) -> &[Edit] {
        if rev < self.opened {
            return &[];
        }
        &self.edits[self.edits.partition_point(|e| e.made <= rev)..]
    }
}

#[derive(Default)]
struct Files {
    open: HashMap<PathBuf, Buffer>,
    /// The last revision given out, over all files.
    last: Revision,
}

static FILES: RwLock<Option<Files>> = RwLock::new(None);

fn key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Set (or with `None`, forget) the text of an open file.
pub fn set(path: &Path, text: Option<String>) {
    let mut files = FILES.write().unwrap();
    let files = files.get_or_insert_with(Files::default);
    let Some(text) = text else {
        files.open.remove(&key(path));
        return;
    };
    let next = Revision(files.last.0 + 1);
    match files.open.entry(key(path)) {
        std::collections::hash_map::Entry::Occupied(mut e) => {
            let buffer = e.get_mut();
            if buffer.text == text {
                return;
            }
            let (start, old_end, new_end) = difference(&buffer.text, &text);
            buffer.edits.push(Edit { made: next, start, old_end, new_end });
            buffer.text = text;
        }
        std::collections::hash_map::Entry::Vacant(e) => {
            e.insert(Buffer { text, opened: next, edits: vec![] });
        }
    }
    files.last = next;
}

/// The text of every open file.
#[cfg(feature = "embed-typst")]
pub fn open_files() -> Vec<(PathBuf, String)> {
    FILES.read().unwrap().iter().flat_map(|f| &f.open).map(|(p, b)| (p.clone(), b.text.clone())).collect()
}

/// The revision an open file is at.
#[cfg(feature = "embed-typst")]
pub fn revision(path: &Path) -> Revision {
    FILES.read().unwrap().as_ref().and_then(|f| f.open.get(&key(path))).map(Buffer::revision).unwrap_or_default()
}

/// The one stretch in which two texts differ: its start, and its end in each.
fn difference(old: &str, new: &str) -> (usize, usize, usize) {
    let mut start = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1;
    }
    let mut same = old.as_bytes()[start..].iter().rev().zip(new.as_bytes()[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(old.len() - same) || !new.is_char_boundary(new.len() - same) {
        same -= 1;
    }
    (start, old.len() - same, new.len() - same)
}

/// The text of a file: the editor's buffer if it is open, else the disk.
pub fn read(path: &Path) -> std::io::Result<String> {
    read_revision(path).map(|(text, _)| text)
}

/// The text of a file, and which revision it is.
pub fn read_revision(path: &Path) -> std::io::Result<(String, Revision)> {
    if let Some(b) = FILES.read().unwrap().as_ref().and_then(|f| f.open.get(&key(path))) {
        return Ok((b.text.clone(), b.revision()));
    }
    Ok((std::fs::read_to_string(path)?, Revision::default()))
}

fn with_edits<T>(path: &Path, rev: Revision, f: impl FnOnce(&[Edit]) -> T) -> T {
    let files = FILES.read().unwrap();
    f(files.as_ref().and_then(|f| f.open.get(&key(path))).map_or(&[], |b| b.since(rev)))
}

/// Whether an open file was edited after `rev`.
pub fn edited_since(path: &Path, rev: Revision) -> bool {
    with_edits(path, rev, |edits| !edits.is_empty())
}

/// Which end of something an offset is: text typed right before a note moves
/// its start, and text typed right after it does not move its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Start,
    End,
}

/// Where byte `offset` of a file at `rev` is in its text now, and whether
/// what was there still is: an offset inside text that was replaced comes
/// out where the replacement starts.
pub fn to_now(path: &Path, rev: Revision, offset: usize, side: Side) -> (usize, bool) {
    with_edits(path, rev, |edits| {
        edits.iter().fold((offset, true), |(at, kept), e| match side {
            Side::Start if at >= e.old_end => (at - e.old_end + e.new_end, kept),
            _ if at <= e.start => (at, kept),
            _ if at >= e.old_end => (at - e.old_end + e.new_end, kept),
            _ => (e.start, false),
        })
    })
}

/// Where byte `offset` of a file's text now was at `rev`: for an offset in
/// text written since, where that text was put in.
pub fn to_then(path: &Path, rev: Revision, offset: usize) -> usize {
    with_edits(path, rev, |edits| {
        edits.iter().rev().fold(offset, |at, e| match at {
            _ if at >= e.new_end => at - e.new_end + e.old_end,
            _ => at.min(e.start),
        })
    })
}

/// The line and column (in characters) of a byte offset, from 1.
pub fn line_column(text: &str, offset: usize) -> (usize, usize) {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &text[..offset];
    (before.matches('\n').count() + 1, before[before.rfind('\n').map_or(0, |i| i + 1)..].chars().count() + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_follow_the_edits_made_since() {
        let path = Path::new("/nonexistent/overlay.ras");
        set(path, Some("c4 d e f".into()));
        let (_, rev) = read_revision(path).unwrap();
        assert!(!edited_since(path, rev));
        // Edits in two places; what is between them keeps its place.
        set(path, Some("c4 a d e f".into()));
        set(path, Some("c4 a d e g♯".into()));
        assert!(edited_since(path, rev));
        let now = |at, side| to_now(path, rev, at, side);
        assert_eq!(now(0, Side::Start), (0, true));
        assert_eq!((now(3, Side::Start), now(4, Side::End)), ((5, true), (6, true)));
        assert_eq!((now(5, Side::Start), now(6, Side::End)), ((7, true), (8, true)));
        assert_eq!(to_then(path, rev, 7), 5);
        // The new `a` was put in before `d`.
        assert_eq!(to_then(path, rev, 3), 3);
        assert_eq!(line_column(&read(path).unwrap(), 9), (1, 10));
        // Inside replaced text.
        set(path, Some("c4 rest".into()));
        assert!(!now(5, Side::Start).1);
        // Closed and opened again: the old revision means nothing now.
        set(path, None);
        set(path, Some("x".into()));
        assert!(!edited_since(path, rev));
        set(path, None);
    }

    #[test]
    fn differences_keep_characters_whole() {
        assert_eq!(difference("a♯b", "a♭b"), (1, 4, 4));
        assert_eq!(difference("aa", "aaa"), (2, 2, 3));
        assert_eq!(difference("abc", ""), (0, 3, 0));
    }
}
