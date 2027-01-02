//! A forgiving scanner for Rastrum source.
//!
//! The compiler's parser stops at the first error in a block and does not
//! keep the positions of brackets and arguments; an editor needs both while
//! the file is half typed. This scanner finds every `#command`, its
//! arguments in parentheses and its bodies in brackets, and nests commands
//! by their bodies. It skips comments (`//`, `/* */`, `%`), strings
//! and blocks of Typst (```` ```typst … ``` ````), and
//! tells a body bracket (`#part(flute)[`) from a beam (`c8[ d]`) and a
//! command `#` from a sharp (`fs`).

use std::ops::Range;

use rastrum_core::embed::{fence_at, Fence};

/// A command and what it contains.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// The command's name, without `#`: `part`, `let`, `set`.
    pub name: String,
    /// From the `#` to the end of its last body (or arguments).
    pub range: Range<usize>,
    /// The name, without `#`.
    pub name_range: Range<usize>,
    /// Inside the parentheses, if any.
    pub args: Option<Range<usize>>,
    /// Inside each pair of brackets (`#voices[ … ][ … ]` has two).
    pub bodies: Vec<Range<usize>>,
    /// What the command is about, for outlines: the first argument
    /// (`flute` for `#part(flute)`), a variable's name (`#let motif`), the
    /// element of a rule (`#set beams(…)` → `beams`).
    pub detail: String,
    /// Where `detail` is written.
    pub detail_range: Range<usize>,
    pub children: Vec<Node>,
}

struct Scanner<'a> {
    text: &'a str,
    s: &'a [u8],
    i: usize,
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c == b'.'
}

impl<'a> Scanner<'a> {
    fn peek(&self, k: usize) -> u8 {
        *self.s.get(self.i + k).unwrap_or(&0)
    }

    /// The block of Typst at the cursor, if any.
    fn fence(&self) -> Option<Fence> {
        if self.peek(0) == b'`' { fence_at(self.text, self.i) } else { None }
    }

    /// Skip a comment, a string or a block of Typst at the cursor. Returns
    /// true if it did.
    fn skip_trivia(&mut self) -> bool {
        if let Some(f) = self.fence() {
            self.i = f.end;
            return true;
        }
        match (self.peek(0), self.peek(1)) {
            (b'/', b'/') => {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
                true
            }
            (b'/', b'*') => {
                self.i += 2;
                let mut depth = 1;
                while self.i < self.s.len() && depth > 0 {
                    if self.peek(0) == b'*' && self.peek(1) == b'/' {
                        depth -= 1;
                        self.i += 2;
                    } else if self.peek(0) == b'/' && self.peek(1) == b'*' {
                        depth += 1;
                        self.i += 2;
                    } else {
                        self.i += 1;
                    }
                }
                true
            }
            (b'%', _) if self.i == 0 || self.s[self.i - 1].is_ascii_whitespace() => {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
                true
            }
            (b'"', _) => {
                self.i += 1;
                while self.i < self.s.len() {
                    match self.s[self.i] {
                        b'\\' => self.i += 2,
                        b'"' => {
                            self.i += 1;
                            break;
                        }
                        b'\n' => break,
                        _ => self.i += 1,
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn at_command(&self) -> bool {
        self.peek(0) == b'#' && (self.peek(1).is_ascii_alphabetic() || self.peek(1) == b'_') && (self.i == 0 || !self.s[self.i - 1].is_ascii_alphanumeric())
    }

    /// Commands until `close` (or the end).
    fn seq(&mut self, close: Option<u8>) -> Vec<Node> {
        let mut out = vec![];
        let mut beams = 0usize;
        while self.i < self.s.len() {
            if let Some(f) = self.fence() {
                out.push(self.typst(&f));
                self.i = f.end;
                continue;
            }
            if self.skip_trivia() {
                continue;
            }
            let c = self.s[self.i];
            if self.at_command() {
                out.push(self.command());
                continue;
            }
            match c {
                b'[' => beams += 1,
                b']' if beams > 0 => beams -= 1,
                b']' if close == Some(b']') => return out,
                _ => {}
            }
            self.i += 1;
        }
        out
    }

    /// A block of Typst as a node: its code is the body, and what it is about
    /// its first line of text.
    fn typst(&self, f: &Fence) -> Node {
        let code = &self.text[f.code.clone()];
        let first = code.split_inclusive('\n').scan(f.code.start, |at, l| {
            let start = *at;
            *at += l.len();
            Some((start, l))
        });
        let detail_range = first
            .map(|(at, l)| (at + (l.len() - l.trim_start().len()), l.trim()))
            .find(|(_, l)| !l.is_empty())
            .map_or(f.lang.clone(), |(at, l)| at..at + l.len());
        Node {
            name: TYPST.into(),
            range: f.open.start..f.end,
            name_range: f.lang.clone(),
            args: None,
            bodies: vec![f.code.clone()],
            detail: self.text[detail_range.clone()].trim_start_matches(['=', ' ']).chars().take(40).collect(),
            detail_range,
            children: vec![],
        }
    }

    fn ident(&mut self) -> Range<usize> {
        let start = self.i;
        while self.i < self.s.len() && is_ident(self.s[self.i]) {
            self.i += 1;
        }
        // A name never ends in `-` or `.` (`#p-<`, `#fermata.`).
        while self.i > start && matches!(self.s[self.i - 1], b'-' | b'.') {
            self.i -= 1;
        }
        start..self.i
    }

    fn spaces(&mut self) {
        while matches!(self.peek(0), b' ' | b'\t') {
            self.i += 1;
        }
    }

    /// Balanced parentheses from the `(` at the cursor; returns the inside.
    fn parens(&mut self) -> Range<usize> {
        self.i += 1;
        let start = self.i;
        let mut depth = 1;
        while self.i < self.s.len() {
            if self.skip_trivia() {
                continue;
            }
            match self.s[self.i] {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        let r = start..self.i;
                        self.i += 1;
                        return r;
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
        start..self.i
    }

    fn command(&mut self) -> Node {
        let start = self.i;
        self.i += 1;
        let name_range = self.ident();
        let name = String::from_utf8_lossy(&self.s[name_range.clone()]).to_string();
        let mut node = Node { name, range: start..self.i, name_range, args: None, bodies: vec![], detail: String::new(), detail_range: 0..0, children: vec![] };
        match node.name.as_str() {
            "let" => {
                self.spaces();
                let v = self.ident();
                node.detail_range = v.clone();
                self.spaces();
                if self.peek(0) == b'=' {
                    self.i += 1;
                    self.spaces();
                    // `line.with(zigzag)`: its options are the arguments.
                    let of = self.i;
                    let value = self.ident();
                    if !self.text(value).ends_with(".with") || self.peek(0) != b'(' {
                        self.i = of;
                    }
                }
            }
            "set" | "show" => {
                self.spaces();
                let e = self.ident();
                node.detail_range = e;
                if node.name == "show" {
                    // The transform runs to the end of the line.
                    while self.i < self.s.len() && self.s[self.i] != b'\n' {
                        if !self.skip_trivia() {
                            self.i += 1;
                        }
                    }
                    node.range.end = self.i;
                    node.detail = self.text(node.detail_range.clone());
                    return node;
                }
            }
            "include" => {
                self.spaces();
                if self.peek(0) == b'"' {
                    let s = self.i;
                    self.skip_trivia();
                    node.detail_range = s + 1..self.i.saturating_sub(1).max(s + 1);
                }
            }
            _ => {}
        }
        if self.peek(0) == b'(' {
            let args = self.parens();
            if node.detail_range.is_empty() {
                // The first argument, up to a comma or colon.
                let a = &self.s[args.clone()];
                let lead = a.iter().take_while(|c| c.is_ascii_whitespace()).count();
                let len = a[lead..].iter().take_while(|c| !matches!(c, b',' | b')' | b'\n') && !c.is_ascii_whitespace()).count();
                let first = args.start + lead..args.start + lead + len;
                if !self.text(first.clone()).contains(':') {
                    node.detail_range = first;
                }
            }
            node.args = Some(args);
        }
        while self.peek(0) == b'[' {
            self.i += 1;
            let body_start = self.i;
            let children = self.seq(Some(b']'));
            node.bodies.push(body_start..self.i);
            node.children.extend(children);
            if self.peek(0) == b']' {
                self.i += 1;
            }
        }
        node.range.end = self.i;
        node.detail = self.text(node.detail_range.clone());
        node
    }

    fn text(&self, r: Range<usize>) -> String {
        String::from_utf8_lossy(self.s.get(r).unwrap_or_default()).trim().to_string()
    }
}

/// The name of a [`Node`] that is a block of Typst.
pub const TYPST: &str = "```typst";

/// The block of Typst (or the start of one) whose code or fences hold
/// `offset`.
pub fn fence_around(text: &str, offset: usize) -> Option<Fence> {
    let mut sc = Scanner { text, s: text.as_bytes(), i: 0 };
    while sc.i < sc.s.len() && sc.i < offset {
        if let Some(f) = sc.fence() {
            if offset < f.end || !f.closed {
                return Some(f);
            }
        }
        if !sc.skip_trivia() {
            sc.i += 1;
        }
    }
    None
}

/// Every command of a file, nested by their bodies.
pub fn outline(text: &str) -> Vec<Node> {
    Scanner { text, s: text.as_bytes(), i: 0 }.seq(None)
}

/// What a `#let` gives options of its own, `line` in
/// `#let pressure = line.with(zigzag)`.
pub fn preset_of<'a>(text: &'a str, node: &Node) -> Option<&'a str> {
    let args = node.args.as_ref().filter(|_| node.name == "let")?;
    let before = text[..args.start.checked_sub(1)?].strip_suffix(".with")?;
    Some(&before[before.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).map_or(0, |i| i + 1)..])
}

/// The command that `#name` stands for, where a `#let` of this file gives it
/// options of its own.
pub fn preset<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    fn find<'a>(nodes: &[Node], text: &'a str, name: &str) -> Option<&'a str> {
        nodes.iter().find_map(|n| preset_of(text, n).filter(|_| n.detail == name).or_else(|| find(&n.children, text, name)))
    }
    find(&outline(text), text, name)
}

/// Commands that give a file its structure: what an outline shows.
pub const STRUCTURE: &[&str] = &["part", "staff", "voices", "divisi", "movement", "let", "global", "lyrics", "dynamics", "chords", "numerals", "figured-bass", "include", "cue", "only", "tab", TYPST];

/// True if `offset` is inside a comment, a string or a block of Typst.
pub fn in_trivia(text: &str, offset: usize) -> bool {
    let mut sc = Scanner { text, s: text.as_bytes(), i: 0 };
    while sc.i < sc.s.len() && sc.i < offset {
        let start = sc.i;
        if !sc.skip_trivia() {
            sc.i += 1;
            continue;
        }
        let end = sc.i;
        // Line comments and unclosed strings reach the cursor at their end.
        let open_end = match sc.s[start] {
            b'"' => end == start + 1 || sc.s[end - 1] != b'"',
            b'/' => sc.s.get(start + 1) == Some(&b'/'),
            b'%' => true,
            b'`' => !fence_at(text, start).is_some_and(|f| f.closed),
            _ => false,
        };
        if offset > start && (offset < end || (offset == end && open_end)) {
            return true;
        }
    }
    false
}

/// Where the cursor is, structurally.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Context {
    /// The commands whose bodies hold the cursor, outermost first.
    pub enclosing: Vec<String>,
    /// The command whose parentheses hold the cursor, with its node.
    pub in_args: Option<Node>,
}

impl Context {
    /// True if the cursor is in music (a part, a staff, a variable), not at
    /// the top level of a file or a movement.
    pub fn in_music(&self) -> bool {
        self.enclosing.iter().any(|n| !matches!(n.as_str(), "movement" | "only"))
    }
}

/// The structural context of `offset`.
pub fn context(text: &str, offset: usize) -> Context {
    let mut cx = Context::default();
    let mut nodes = outline(text);
    loop {
        let Some(n) = nodes.iter().find(|n| n.range.start < offset && offset <= n.range.end) else { break };
        let n = n.clone();
        if let Some(a) = &n.args {
            // Inside the parentheses (an unclosed one reaches the cursor).
            if a.start <= offset && offset <= a.end {
                cx.in_args = Some(n.clone());
                return cx;
            }
        }
        match n.bodies.iter().find(|b| b.start <= offset && offset <= b.end) {
            Some(_) => {
                cx.enclosing.push(n.name.clone());
                nodes = n.children;
            }
            None => break,
        }
    }
    cx
}

/// Line starts of a text, for converting offsets to lines.
pub fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nests_commands_by_their_bodies() {
        let src = "#let motif = [ c8[ d] e fs ]\n#part(flute, name: \"Fl\")[ #motif #staff[ c4( d) ] ]";
        let o = outline(src);
        assert_eq!(o.iter().map(|n| (n.name.as_str(), n.detail.as_str())).collect::<Vec<_>>(), [("let", "motif"), ("part", "flute")]);
        assert_eq!(o[1].children.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["motif", "staff"]);
        assert_eq!(&src[o[0].range.clone()], "#let motif = [ c8[ d] e fs ]");
    }

    #[test]
    fn skips_comments_and_strings() {
        let src = "// #part(x)[\n#tempo(4=60)[\"#not\"] /* #nested /* ] */ */ #key(d, major)";
        let names: Vec<String> = outline(src).into_iter().map(|n| n.name).collect();
        assert_eq!(names, ["tempo", "key"]);
        assert!(in_trivia(src, 5));
        assert!(!in_trivia(src, 14));
    }

    #[test]
    fn typst_blocks_are_not_music() {
        let src = "```typst\n#let a = 1\n= Notes [\n```\n#part(flute)[ c4^```typst #x ]``` d ]\n```typst #key";
        let o = outline(src);
        assert_eq!(o.iter().map(|n| (n.name.as_str(), n.detail.as_str())).collect::<Vec<_>>(), [(TYPST, "#let a = 1"), ("part", "flute"), (TYPST, "#key")]);
        assert_eq!(&src[o[0].bodies[0].clone()], "\n#let a = 1\n= Notes [\n");
        assert_eq!(o[1].children.len(), 1);
        for (at, inside) in [("#let", true), ("#part", false), ("#x", true), (" d ]", false), ("#key", true)] {
            assert_eq!(in_trivia(src, src.find(at).unwrap() + 1), inside, "{at}");
        }
        assert!(in_trivia(src, src.len()));
        assert_eq!(fence_around(src, src.find("#x").unwrap()).map(|f| f.end), src.find("``` d").map(|i| i + 3));
        assert_eq!(fence_around(src, src.find(" d ]").unwrap() + 1), None);
    }

    #[test]
    fn knows_music_from_the_top_level() {
        let src = "#movement(one)[ #part(flute)[ c4  ] ]";
        assert!(context(src, src.find("c4").unwrap() + 3).in_music());
        assert!(!context(src, src.find("#part").unwrap()).in_music());
        let cx = context("#part(fl", 8);
        assert_eq!(cx.in_args.map(|n| n.name), Some("part".to_string()));
    }
}
