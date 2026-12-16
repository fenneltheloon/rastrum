//! Navigation: where a variable or part is defined, and links to included
//! files.

use std::ops::Range;

use crate::syntax::{self, Node};

/// A place in one of the files given.
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    /// Index into the files given.
    pub file: usize,
    pub range: Range<usize>,
}

/// Where the thing at `offset` in `files[current]` is defined: a variable
/// (`#motif` → `#let motif`) or a part (`@oboe` → `#part(oboe`). Searches
/// the current file first, then the others.
pub fn definition(files: &[&str], current: usize, offset: usize) -> Option<Location> {
    let text = files[current];
    let w = crate::hover::word_at(text, offset);
    if w.is_empty() || w.start == 0 {
        return None;
    }
    let name = &text[w.clone()];
    let (kind, prev) = match text.as_bytes()[w.start - 1] {
        b'#' => ("let", '#'),
        b'@' => ("part", '@'),
        _ => {
            // A part label in `#part(…)`'s own arguments is its definition.
            return None;
        }
    };
    let _ = prev;
    let order = std::iter::once(current).chain((0..files.len()).filter(|i| *i != current));
    for i in order {
        if let Some(n) = find(&syntax::outline(files[i]), kind, name) {
            return Some(Location { file: i, range: n.detail_range.clone() });
        }
    }
    None
}

fn find<'a>(nodes: &'a [Node], kind: &str, name: &str) -> Option<&'a Node> {
    for n in nodes {
        if n.name == kind && n.detail == name {
            return Some(n);
        }
        if let Some(f) = find(&n.children, kind, name) {
            return Some(f);
        }
    }
    None
}

/// Every place a variable or part label is used, with its definition.
pub fn references(files: &[&str], current: usize, offset: usize) -> Vec<Location> {
    let text = files[current];
    let w = crate::hover::word_at(text, offset);
    if w.is_empty() {
        return vec![];
    }
    let name = &text[w.clone()];
    let before = if w.start > 0 { text.as_bytes()[w.start - 1] } else { b' ' };
    let sigils: &[u8] = if before == b'#' || text[..w.start].trim_end().ends_with("#let") { b"#" } else { b"@" };
    let mut out = vec![];
    for (i, f) in files.iter().enumerate() {
        let b = f.as_bytes();
        for (at, _) in f.match_indices(name) {
            let end = at + name.len();
            let whole = (at == 0 || !(b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'-')) && (end >= b.len() || !(b[end].is_ascii_alphanumeric() || b[end] == b'-' || b[end] == b'_'));
            if !whole || syntax::in_trivia(f, at) {
                continue;
            }
            let used = at > 0 && sigils.contains(&b[at - 1]);
            let defined = f[..at].trim_end().ends_with("#let") || f[..at].ends_with("#part(") && before != b'#';
            if used || defined {
                out.push(Location { file: i, range: at..end });
            }
        }
    }
    out
}

/// The files a text includes: the range of each path (inside the quotes)
/// and the path.
pub fn includes(text: &str) -> Vec<(Range<usize>, String)> {
    let mut out = vec![];
    fn walk(nodes: &[Node], out: &mut Vec<(Range<usize>, String)>) {
        for n in nodes {
            if n.name == "include" && !n.detail_range.is_empty() {
                out.push((n.detail_range.clone(), n.detail.clone()));
            }
            walk(&n.children, out);
        }
    }
    walk(&syntax::outline(text), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_variables_and_parts() {
        let a = "#let motif = [ c d ]\n#part(oboe)[ #motif ]";
        let b = "#part(flute)[ #cue(@oboe)[ R ] #motif ]";
        let files = [a, b];
        let d = definition(&files, 1, b.find("oboe").unwrap() + 1).unwrap();
        assert_eq!((d.file, &a[d.range.clone()]), (0, "oboe"));
        let d = definition(&files, 1, b.find("motif").unwrap() + 2).unwrap();
        assert_eq!(&a[d.range], "motif");
        let r = references(&files, 0, a.find("motif").unwrap());
        assert_eq!(r.len(), 3);
        assert_eq!(includes("#include \"parts/a.ras\""), vec![(10..21, "parts/a.ras".to_string())]);
    }
}
