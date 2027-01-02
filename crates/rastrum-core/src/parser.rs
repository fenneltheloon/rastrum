//! Hand-written recursive-descent parser for Rastrum source.
//!
//! ```text
//! #set info(title: [Minuet], composer: [J. S. Bach])
//! #key(g, major)
//! #meter(3/4)
//!
//! #let motif = [ d8 e f# ]
//!
//! #part(violin)[
//!   d'4 g,8 a b c | #motif g4 |
//! ]
//! #include "parts/cello.ras"
//! ```
//!
//! Files pulled in with `#include "path"` are parsed in the context where the
//! include appears (top level, part, staff, music, lyrics or style block), so a
//! part's music, a set of lyrics or a house style can each live in their own
//! file. Every file gets its own offset range in the [`Sources`] map.

use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::*;
use crate::commands::{self, CommandDoc};
use crate::instruments;
use crate::pitch::{Frac, Mode};
use crate::salzedo::SignPlace;
use crate::model::closest;
use crate::tweak::{self, Tw, Tweak};
use crate::source::{self, Loader, Sources, TypstKind, TypstSource};
use crate::codes::*;
use crate::diagnostic::Builder;
use crate::Diagnostic;

mod rules;
pub(crate) use rules::escape_markup;

pub const HEADER_KEYS: &[&str] = &[
    "title", "composer", "subtitle", "arranger", "lyricist", "copyright", "opus", "dedication",
    "poet", "instrument", "piece", "date", "source", "tagline",
];

/// Commands that structure a file rather than act in music: `#part(flute)[…]`,
/// `#staff[…]`, `#global[…]`, `#let`, `#include`, …. Header fields
/// ([`HEADER_KEYS`]) are set with `#set info(…)`; the old `#title[…]` is an error.
pub const STRUCTURE: &[&str] = &[
    "part", "staff", "voice", "dynamics", "chords", "lyrics", "global", "movement", "tacet", "let", "include", "style", "score", "parts",
    "lyric", "chord-symbol", "numerals", "numeral", "figured-bass", "figures",
];

/// The command spelling of an old bare statement, for the error message:
/// `part <violin1> "Violin I"` → `#part(violin1, name: "Violin I")[ … ]`.
fn legacy_hint(word: &str, head: &str) -> String {
    let mut strings = vec![];
    let mut labels = vec![];
    let mut rest = head;
    while let Some(c) = rest.chars().next() {
        if c == '"' {
            let body = &rest[1..];
            let end = body.find('"').unwrap_or(body.len());
            strings.push(body[..end].to_string());
            rest = body.get(end + 1..).unwrap_or("");
        } else if c == '<' {
            let end = rest.find('>').map_or(rest.len(), |i| i + 1);
            labels.push(rest[1..end].trim_end_matches('>').to_string());
            rest = &rest[end..];
        } else {
            rest = &rest[c.len_utf8()..];
        }
    }
    let label = labels.first().cloned().unwrap_or_else(|| "label".into());
    match word {
        w if HEADER_KEYS.contains(&w) => format!("#set info({w}: \"{}\")", strings.first().map_or("…", |s| s.as_str())),
        "part" => {
            let mut args = vec![label];
            if let Some(n) = strings.first() {
                args.push(format!("name: \"{n}\""));
            }
            if let Some(s) = strings.get(1) {
                args.push(format!("short: \"{s}\""));
            }
            format!("#part({})[ … ]", args.join(", "))
        }
        "movement" => {
            let mut args: Vec<String> = labels.first().cloned().into_iter().collect();
            if let Some(t) = strings.first() {
                args.push(format!("title: \"{t}\""));
            }
            if args.is_empty() {
                "#movement[ … ]".into()
            } else {
                format!("#movement({})[ … ]", args.join(", "))
            }
        }
        "tacet" => "no `#tacet`: leave out the part of a player who does not play".into(),
        "include" => format!("#include \"{}\"", strings.first().map_or("file.ras", |s| s.as_str())),
        "let" => {
            let name = head.split('=').next().unwrap_or("name").trim();
            format!("#let {} = [ … ]", if name.is_empty() { "name" } else { name })
        }
        "score" => "#set score(…)".into(),
        "parts" if head.starts_with('(') => format!("#set part({}, …)", head.trim().trim_matches(['(', ')']).replace("part: ", "@")),
        "parts" => "#set part(…)".into(),
        "style" | "layout" | "settings" => "#set group(setting: value)".into(),
        w => format!("#{w}[ … ]"),
    }
}

pub use crate::commands::DYNAMICS;

/// Parse a single self-contained source (includes are reported as errors).
/// Music that is nothing but `#dynamics[ … ]`, `#chords[ … ]` and such lines (and no notes of its own).
fn only_lines(items: &[Item]) -> bool {
    !items.is_empty() && items.iter().all(|i| matches!(i, Item::DynamicsLine { .. } | Item::ChordsLine { .. } | Item::Cmd { cmd: Command::Look(_), .. }))
}

pub fn parse(src: &str) -> (Document, Vec<Diagnostic>, Sources) {
    parse_project(src, &source::no_loader)
}

/// Parse a project: the main source plus everything it includes via `loader`.
pub fn parse_project(src: &str, loader: Loader) -> (Document, Vec<Diagnostic>, Sources) {
    let sources = Sources::single(src);
    let mut p = Parser {
        src: Rc::from(src),
        file_index: 0,
        file: String::new(),
        pos: 0,
        sources,
        diags: Vec::new(),
        vars: HashMap::new(),
        presets: HashMap::new(),
        drum_lines: None,
        part_drums: None,
        staves_seen: 0,
        many_staves: false,
        loader,
        stack: vec![],
        cmd_end: usize::MAX,
        in_movement: false,
        in_output: false,
        movement_open: Span::default(),
        movement_count: 0,
        cur_part: None,
        outer_vars: None,
        global_span: None,
        symbols_span: None,
        chord_symbols: 0,
        symbol_line: None,
        spacer_line: None,
        bar_end: usize::MAX,
        owners: vec![],
        legacy_body: false,
        scopes: vec![],
        scope: 0,
        note_scope: 0,
        note_scopes: 0,
        line_count: 0,
        part_scope: None,
        look: Look::default(),
    };
    let mut doc = Document::default();
    p.top_level_in(&mut doc, End::Eof);
    p.check_implicit(&doc);
    p.check_work(&doc);
    doc.file_owners = std::mem::take(&mut p.owners);
    doc.scopes = std::mem::take(&mut p.scopes);
    (doc, p.diags, p.sources)
}

struct Saved {
    src: Rc<str>,
    file_index: usize,
    file: String,
    pos: usize,
}

/// A line that holds only spacers, where a duration needs no `s`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpacerLine {
    Dynamics,
    Chords,
    Global,
}

struct Parser<'l> {
    /// Text of the file being parsed.
    src: Rc<str>,
    /// Its number in `sources`.
    file_index: usize,
    /// Name of the file being parsed (relative to the main file; "" = main).
    file: String,
    /// Position within `src`.
    pos: usize,
    sources: Sources,
    diags: Vec<Diagnostic>,
    vars: HashMap<String, Vec<Item>>,
    /// Lines with options of their own, `#let pressure = line.with(zigzag)`.
    presets: HashMap<String, Rc<Preset>>,
    /// Some(lines) while parsing a percussion part.
    drum_lines: Option<u8>,
    /// `drum_lines` at the start of the part.
    part_drums: Option<u8>,
    /// `#staff`s read so far in the part.
    staves_seen: usize,
    /// The part changes to an instrument with several staves. Percussion has
    /// one, so the part's further staves hold pitched music only.
    many_staves: bool,
    loader: Loader<'l>,
    /// Files being included (for cycle detection).
    stack: Vec<String>,
    /// Where the last command in music ended, to word the error for `#p#<`
    /// (two commands with no space) apart from `c4#p`.
    cmd_end: usize,
    /// Inside a `#movement[ … ]` block.
    in_movement: bool,
    /// Inside `#set score(…)` or `#set part(…)`.
    in_output: bool,
    /// The `#movement` being parsed, for "movements do not nest".
    movement_open: Span,
    /// Movements started so far (the index of the next one).
    movement_count: usize,
    /// Label of the part being parsed, if any.
    cur_part: Option<String>,
    /// Work-level variable names, while inside a movement.
    outer_vars: Option<Vec<String>>,
    /// Where a work-level `#global[ … ]` was written.
    global_span: Option<Span>,
    /// Where a work-level system `#chords[ … ]`, `#numerals[ … ]` or
    /// `#figured-bass[ … ]` was written.
    symbols_span: Option<(SymbolKind, Span)>,
    /// Inside a `#chords[ … ]` line or a `#let` body: a quoted string in
    /// music is a chord symbol (elsewhere it is an error).
    chord_symbols: u32,
    /// Which of these lines it is. In a `#let` body, `None`: what a symbol
    /// means is settled by the line that uses the variable.
    symbol_line: Option<SymbolKind>,
    /// Inside a line that holds only spacers (`#dynamics`, `#chords`,
    /// `#global`): a bare duration is a spacer (`#dynamics[ 2 2-< | 1-f ]`)
    /// and `*n` is `n` bars of spacer. Text, and in a dynamics line dynamics
    /// and hairpins, may stand on their own between the spacers
    /// (`#global[ s1 "attacca" ]`): they go where they are written.
    spacer_line: Option<SpacerLine>,
    /// Where the last barline ends, with the texts attached to it.
    bar_end: usize,
    /// Which movement and part each included file belongs to.
    owners: Vec<FileOwner>,
    /// An old bare `staff`/`voice`/`lyrics` was just reported: accept its `{`
    /// without a second error.
    legacy_body: bool,
    /// Rules written in music so far, and the innermost one in effect here
    /// (0: none). See [`ScopeNode`].
    scopes: Vec<ScopeNode>,
    scope: u32,
    /// The scope the notes read so far were told they are under (the last
    /// [`Command::RuleScope`] in this voice), and how many were told so.
    note_scope: u32,
    note_scopes: u32,
    /// Lines over bracketed music so far: each gets a name of its own.
    line_count: u32,
    /// How notes look in the music being read (`#set noteheads(…)` in
    /// music), until the end of the block it was set in.
    look: Look,
    /// While parsing a part: the scope where its music starts.
    part_scope: Option<u32>,
}

pub(crate) fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

/// Where a sequence of items ends.
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// At this closing character (consumed).
    Char(char),
    /// At the end of the current (included) file.
    Eof,
    /// Top-level implicit music: at a top-level keyword or end of file.
    TopLevel,
}

impl<'l> Parser<'l> {
    // ── scanning helpers ───────────────────────────────────────────────
    fn rest(&self) -> &str {
        &self.src[self.pos..]
    }
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }
    fn peek_at(&self, n: usize) -> Option<char> {
        self.rest().chars().nth(n)
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += c.len_utf8();
            true
        } else {
            false
        }
    }
    fn eat_str(&mut self, s: &str) -> bool {
        if self.rest().starts_with(s) {
            self.pos += s.len();
            true
        } else {
            false
        }
    }
    fn at_eof(&self) -> bool {
        self.pos >= self.src.len()
    }
    /// Global span from a local start to the current position.
    fn sp(&self, start: usize) -> Span {
        self.g(start, self.pos.max(start))
    }
    /// Global span of the local range `s..e`.
    fn g(&self, s: usize, e: usize) -> Span {
        self.sources.span(self.file_index, s, e)
    }
    /// An error from a local start to the current position.
    fn error(&mut self, start: usize, msg: impl Into<String>) -> Builder<'_> {
        let end = self.pos.max(start + 1).min(self.src.len().max(start));
        let span = self.g(start, end);
        self.error_at(span, msg)
    }
    /// An error over a local range.
    fn error_in(&mut self, s: usize, e: usize, msg: impl Into<String>) -> Builder<'_> {
        let span = self.g(s, e.max(s + 1).min(self.src.len().max(s)));
        self.error_at(span, msg)
    }
    fn error_at(&mut self, span: Span, msg: impl Into<String>) -> Builder<'_> {
        let d = Diagnostic::error(&self.sources, span, msg);
        Builder::push(&mut self.diags, &self.sources, d)
    }
    fn warn(&mut self, span: Span, msg: impl Into<String>) -> Builder<'_> {
        let d = Diagnostic::warning(&self.sources, span, msg);
        Builder::push(&mut self.diags, &self.sources, d)
    }
    /// The file ended inside something opened at `open..open_end` (local),
    /// which `close` would have closed.
    fn unclosed(&mut self, open: usize, open_end: usize, close: char, what: &str) {
        let end = self.src.trim_end().len();
        let opened = self.g(open, open_end.max(open + 1));
        let at = self.g(end, end);
        self.error_at(at, format!("unclosed {what}"))
            .code(E0001)
            .label(format!("expected `{close}` before the end of the file"))
            .secondary(opened, format!("the {what} opens here"));
    }

    fn skip_ws(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                Some('/') if self.peek_at(1) == Some('/') => {
                    while let Some(c) = self.bump() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
                Some('/') if self.peek_at(1) == Some('*') => {
                    let start = self.pos;
                    self.pos += 2;
                    let mut depth = 1;
                    while depth > 0 {
                        if self.at_eof() {
                            self.unclosed(start, start + 2, '/', "block comment");
                            return;
                        }
                        if self.eat_str("*/") {
                            depth -= 1;
                        } else if self.eat_str("/*") {
                            depth += 1;
                        } else {
                            self.bump();
                        }
                    }
                }
                Some('%') => {
                    // LilyPond-style comment, accepted for familiarity.
                    while let Some(c) = self.bump() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
                _ => return,
            }
        }
    }

    fn ident(&mut self) -> String {
        let start = self.pos;
        while let Some(c) = self.peek() {
            let treble_caret = c == '^' && self.src[start..self.pos].starts_with("treble") || c == '^' && self.src[start..self.pos].starts_with("bass");
            if is_ident_char(c) || treble_caret || c == '+' {
                self.bump();
            } else {
                break;
            }
        }
        self.src[start..self.pos].to_string()
    }

    fn string(&mut self) -> Option<String> {
        let start = self.pos;
        if !self.eat('"') {
            return None;
        }
        let mut s = String::new();
        loop {
            match self.bump() {
                None => {
                    self.unclosed(start, start + 1, '"', "string");
                    return Some(s);
                }
                Some('"') => return Some(s),
                Some('\\') => match self.bump() {
                    Some('n') => s.push('\n'),
                    Some(c) => s.push(c),
                    None => {}
                },
                Some(c) => s.push(c),
            }
        }
    }

    fn number(&mut self) -> Option<u32> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.bump();
        }
        if start == self.pos {
            None
        } else {
            self.src[start..self.pos].parse().ok()
        }
    }

    /// True if the next word is `kw` followed by whitespace or a quote.
    fn at_keyword(&self, kw: &str) -> bool {
        let r = self.rest();
        r.starts_with(kw) && r[kw.len()..].chars().next().map_or(true, |c| c.is_whitespace() || c == '"' || c == '{')
    }

    /// True if the next token is the command `#kw` (not a longer name such as `#partial`).
    fn at_hash(&self, kw: &str) -> bool {
        let r = self.rest();
        r.starts_with('#') && r[1..].starts_with(kw) && !r[1 + kw.len()..].chars().next().is_some_and(is_ident_char)
    }

    /// The name after `#`, if the next token is a structural command
    /// (`#part`, `#staff`, `#title`, …).
    fn at_structure(&self) -> Option<&'static str> {
        let r = self.rest().strip_prefix('#')?;
        let end = r.find(|c: char| !is_ident_char(c)).unwrap_or(r.len());
        let w = &r[..end];
        STRUCTURE.iter().chain(HEADER_KEYS).find(|k| **k == w).copied()
    }

    /// Consume `#include` (or the old bare `include`, with an error), leaving
    /// the parser before the path. False if neither is next.
    fn eat_include(&mut self) -> bool {
        if self.at_hash("include") {
            self.pos += "#include".len();
            return true;
        }
        if self.at_keyword("include") {
            let s = self.pos;
            self.pos += "include".len();
            let sp = self.g(s, s);
            self.error(s, "`include` is a command").code(E0004).label("missing `#`").suggest(sp, "#", "write it with `#`, as in Typst");
            return true;
        }
        false
    }

    /// Open the body of a block command: `[`. The old `{` is accepted with an
    /// error. Returns the closing character, or `None` (with an error) if no
    /// body follows.
    fn open_body(&mut self, _start: usize, what: &str) -> Option<char> {
        self.skip_ws();
        if self.eat('[') {
            return Some(']');
        }
        let legacy = std::mem::take(&mut self.legacy_body);
        if self.eat('{') {
            if !legacy {
                let b = self.pos - 1;
                self.error_in(b, b + 1, format!("the body of `#{what}` goes in square brackets"))
                    .code(E0005)
                    .label("expected `[`")
                    .help(format!("as in Typst, write `#{what}[ … ]`"));
            }
            return Some('}');
        }
        let here = self.pos;
        self.error_in(here, here + 1, format!("expected `[` to open the body of `#{what}`"))
            .code(E0005)
            .label("expected `[`")
            .help(format!("write `#{what}[ … ]`"));
        None
    }

    /// Consume `end`'s closing character if it is next.
    fn eat_end(&mut self, end: End) -> bool {
        match end {
            End::Char(c) => self.eat(c),
            _ => false,
        }
    }

    /// Skip an old-style (pre-command) statement after reporting it: up to the
    /// end of the line, or past its `{ … }` block if one opens on that line.
    fn skip_legacy(&mut self) {
        let mut depth = 0i32;
        while let Some(c) = self.peek() {
            match c {
                '"' => {
                    self.string();
                    continue;
                }
                '/' if self.peek_at(1) == Some('/') => {
                    while matches!(self.peek(), Some(c) if c != '\n') {
                        self.bump();
                    }
                    continue;
                }
                '{' => depth += 1,
                '}' if depth == 0 => return,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        self.bump();
                        return;
                    }
                }
                '\n' if depth == 0 => return,
                _ => {}
            }
            self.bump();
        }
    }

    /// An old bare structural keyword (`part <flute> "Flute" { … }`, `title "…"`):
    /// report it with the command spelling and skip it. `word` has been read.
    fn legacy_statement(&mut self, word: &str, start: usize) {
        let line_end = self.rest().find('\n').map_or(self.src.len(), |i| self.pos + i);
        let head = self.src[self.pos..line_end].split('{').next().unwrap_or("").trim().to_string();
        let hint = legacy_hint(word, &head);
        self.error_in(start, start + word.len(), format!("`{word}` is a command now"))
            .code(E0004)
            .label("missing `#`")
            .help(format!("write `{hint}`"));
        self.skip_legacy();
    }

    /// A header field after `#name`: `#title[Minuet in G]` (or `#title("…")`).
    fn header_field(&mut self, name: &str, start: usize) -> Option<(String, String)> {
        if self.peek() == Some('[') {
            let open = self.pos;
            self.bump();
            return Some((name.to_string(), self.markup_block(open)));
        }
        if self.peek() == Some('(') {
            self.bump();
            let mut args = vec![];
            self.arg_list(&mut args);
            if let [a] = args.as_slice() {
                if a.name.is_none() {
                    return Some((name.to_string(), escape_markup(&a.text)));
                }
            }
        }
        self.error(start, format!("expected the text of `#{name}` in brackets"))
            .code(E0005)
            .help(format!("write `#{name}[…]`"));
        None
    }

    /// Arguments of a structural command, if `(` follows: `#part(flute, name: "Flute")`.
    fn struct_args(&mut self) -> Vec<Arg> {
        let mut args = vec![];
        if self.eat('(') {
            self.arg_list(&mut args);
        }
        args
    }

    /// A label declared by `#part(violin1)` or `#movement(adagio)`: a bare
    /// name. The label and its span.
    fn label_arg(&mut self, a: &Arg, example: &str) -> Option<(String, Span)> {
        let t = a.text.trim();
        let span = self.g(a.start, a.end);
        let bare = t.trim_start_matches('@').trim_start_matches('<').trim_end_matches('>');
        let ok = !bare.is_empty() && bare.chars().all(is_ident_char) && !a.quoted;
        if ok && bare == t {
            return Some((t.to_string(), span));
        }
        if !ok {
            self.arg_error(a, "expected a label").label("not a name").help(format!("a label is a bare name: `{}`", example.replace("LABEL", "violin1")));
        } else if t.starts_with('@') {
            let sp = self.g(a.start, a.end);
            self.arg_error(a, format!("`{t}` refers to a label; it does not give one")).suggest(sp, bare, "to give the label, write it bare");
        } else {
            let sp = self.g(a.start, a.end);
            self.arg_error(a, "labels are written without angle brackets").suggest(sp, bare, "write the label bare");
        }
        ok.then(|| (bare.to_string(), span))
    }

    /// A reference to a part: `@violin1`. The label and its span.
    fn ref_arg(&mut self, a: &Arg, example: &str) -> Option<(String, Span)> {
        let t = a.text.trim();
        let span = self.g(a.start, a.end);
        let bare = t.trim_start_matches('@').trim_start_matches('<').trim_end_matches('>');
        let ok = !bare.is_empty() && bare.chars().all(is_ident_char) && !a.quoted;
        if ok && t.starts_with('@') && &t[1..] == bare {
            return Some((bare.to_string(), span));
        }
        if ok {
            let sp = self.g(a.start, a.end);
            self.arg_error(a, "a reference to a part needs `@`").suggest(sp, format!("@{bare}"), "refer to the part with `@`");
        } else {
            self.arg_error(a, "expected a part reference").help(format!("refer to a part by its label with `@`: `{}`", example.replace("LABEL", "violin1")));
        }
        ok.then(|| (bare.to_string(), span))
    }

    // ── includes ───────────────────────────────────────────────────────
    /// After `#include`: read the path, load the file and switch to it.
    fn enter_include(&mut self, start: usize) -> Option<Saved> {
        self.skip_ws();
        let Some(path) = self.string() else {
            self.error(start, "expected a quoted path after `#include`").code(E0101).help("write the path in quotes: `#include \"parts/horn.ras\"`");
            return None;
        };
        let name = source::resolve(&self.file, &path);
        if self.stack.contains(&name) || name == self.file {
            let mut chain: Vec<String> = self.stack.clone();
            chain.push(self.file.clone());
            let from = chain.iter().position(|f| *f == name).unwrap_or(0);
            let shown: Vec<String> = chain[from..].iter().map(|f| if f.is_empty() { "the main file".to_string() } else { format!("`{f}`") }).collect();
            self.error(start, format!("`{name}` includes itself"))
                .code(E0102)
                .label("this include starts a cycle")
                .note(format!("the cycle: {} → `{name}`", shown.join(" → ")));
            return None;
        }
        let text = match (self.loader)(&name) {
            Ok(t) => t,
            Err(e) => {
                self.error(start, format!("cannot include `{name}`")).code(E0101).label(e).note("include paths are relative to the file that includes them");
                return None;
            }
        };
        Some(self.switch_to(&name, text))
    }

    /// Continue parsing in another file (already loaded); `leave_include` returns.
    fn switch_to(&mut self, name: &str, text: String) -> Saved {
        let name = name.to_string();
        self.owners.push(FileOwner { file: name.clone(), movement: self.in_movement.then(|| self.movement_count - 1), part: self.cur_part.clone() });
        let idx = self.sources.add(&name, text.clone());
        let saved = Saved { src: self.src.clone(), file_index: self.file_index, file: std::mem::take(&mut self.file), pos: self.pos };
        self.stack.push(name.clone());
        self.src = Rc::from(text.as_str());
        self.file_index = idx;
        self.file = name;
        self.pos = 0;
        saved
    }

    fn leave_include(&mut self, s: Saved) {
        self.stack.pop();
        self.src = s.src;
        self.file_index = s.file_index;
        self.file = s.file;
        self.pos = s.pos;
    }

    // ── document level ─────────────────────────────────────────────────
    /// Top-level statements until `end`: the end of the current file, or the
    /// `}` closing a movement.
    fn top_level_in(&mut self, doc: &mut Document, end: End) {
        let open = self.pos.saturating_sub(1);
        loop {
            self.skip_ws();
            if self.at_eof() {
                if let End::Char(c) = end {
                    self.unclosed(open, open + 1, c, "movement");
                }
                break;
            }
            if self.eat_end(end) {
                break;
            }
            let start = self.pos;
            if let Some(kw) = self.at_rule() {
                self.pos += 1 + kw.len();
                self.rule_top(doc, kw, start);
                continue;
            }
            if let Some(word) = self.at_structure() {
                self.pos += 1 + word.len();
                self.structure_top(doc, word, start);
                continue;
            }
            if self.rest().starts_with("```") {
                if let Some((code, span)) = self.typst_block(TypstKind::Block) {
                    let dir = self.dir();
                    let contents = crate::embed::contents(&code);
                    if !self.in_movement {
                        self.sources.definitions.push(source::Definitions { dir: dir.clone(), statements: contents.definitions.clone() });
                    }
                    doc.typst.push(TypstBlock { code, contents, dir, after_parts: !doc.parts.is_empty(), movements_before: doc.movements.len(), movement: None, span });
                }
                continue;
            }
            if self.peek() == Some('#') {
                // `#key(…)`, `#meter(…)`, … at the top level apply to every part.
                self.bump();
                let w = self.ident();
                self.pos = start;
                // (An old name goes where the command does, to say only that.)
                let now = commands::renamed(&w).filter(|_| !self.vars.contains_key(&w));
                match commands::lookup(now.unwrap_or(&w)) {
                    Some((c, _)) if c.scope.top_level() => {
                        let mut items = Vec::new();
                        self.hash_top_level(&mut items);
                        doc.globals.extend(items);
                        continue;
                    }
                    Some((c, _)) if c.scope.in_music() => {
                        // `#clef(bass)` and other music commands at the top
                        // level start (or continue) the implicit sketch part;
                        // `check_implicit` reports it if the file also has
                        // `#part` blocks.
                        self.implicit_part(doc, start);
                        continue;
                    }
                    None if now.is_some() => {
                        self.implicit_part(doc, start);
                        continue;
                    }
                    Some(_) => {
                        self.pos = start + 1 + w.len();
                        self.skip_call_syntax();
                        self.error(start, format!("`#{w}` works only in music, not at the top level"))
                            .code(E0007)
                            .label("not allowed at the top level")
                            .help("put it inside a part, or in `#global[ … ]` to apply it to every part");
                        continue;
                    }
                    None => {}
                }
            }
            let word = self.ident();
            if word.is_empty() {
                // Music at the top level without a part: treat as an implicit part.
                if self.looks_like_music() {
                    self.implicit_part(doc, start);
                    continue;
                }
                self.bump();
                let c = self.src[start..self.pos].to_string();
                self.error(start, format!("unexpected `{c}` at the top level")).code(E0002).label("expected a command such as `#part(flute)[ … ]`");
                continue;
            }
            match word.as_str() {
                w if HEADER_KEYS.contains(&w) || (STRUCTURE.contains(&w) && !matches!(w, "staff" | "voice" | "dynamics" | "chords" | "numerals" | "figured-bass" | "lyrics")) => {
                    let w = w.to_string();
                    if matches!(w.as_str(), "score" | "parts") && !self.at_output_block(&w) {
                        self.pos = start;
                        self.implicit_or_unknown(doc, &word, start);
                    } else {
                        self.legacy_statement(&w, start);
                    }
                }
                "layout" | "settings" => self.legacy_statement(&word, start),
                w if commands::lookup(w).is_some_and(|(c, _)| c.scope.top_level()) => {
                    let end = self.rest().find('\n').map_or(self.src.len(), |i| self.pos + i);
                    let sp = self.g(start, start);
                    self.error_in(start, start + word.len(), format!("`{word}` is a command"))
                        .code(E0004)
                        .label("missing `#`")
                        .suggest(sp, "#", "write it with `#` and its arguments in parentheses, as in `#key(d, major)` or `#meter(3/4)`");
                    self.pos = end;
                }
                _ => {
                    self.pos = start;
                    self.implicit_or_unknown(doc, &word, start);
                }
            }
        }
    }

    /// Bare music at the top level starting with a note name, or an unknown word.
    fn implicit_or_unknown(&mut self, doc: &mut Document, word: &str, start: usize) {
        if self.looks_like_music() {
            self.implicit_part(doc, start);
        } else {
            self.pos = start + word.len();
            self.error(start, format!("unknown top-level word `{word}`"))
                .code(E0002)
                .label("not a command or music")
                .help("the top level holds commands such as `#part(flute)[ … ]`, `#movement`, `#let`, `#include`, `#global`, `#set`, `#show`, `#key(…)` and `#set info(…)`");
        }
    }

    /// A structural command at the top level of a file or movement; `#word`
    /// has been read.
    fn structure_top(&mut self, doc: &mut Document, word: &str, start: usize) {
        match word {
            w if HEADER_KEYS.contains(&w) => self.old_header_field(w, start),
            "part" => {
                if let Some(p) = self.part(start) {
                    if p.has_music() {
                        doc.parts.push(p);
                    } else {
                        let h = p.handle.clone();
                        self.error(start, "a part needs its music")
                            .code(E0104)
                            .label("expected `[ … ]` after this")
                            .help(format!("write `#part({h})[ … ]`"))
                            .note("a work in movements finds its players in each movement, so there is no player list");
                    }
                }
            }
            "movement" => self.movement(doc, start),
            "tacet" => {
                self.skip_call_syntax();
                self.error(start, "there is no `#tacet`")
                    .code(E0104)
                    .help("leave the part out of the movement")
                    .note("a player is tacet in every movement that has no `#part` for them");
            }
            "include" => {
                self.skip_ws();
                let path_start = self.pos;
                let is_pattern = self.string().is_some_and(|p| p.contains("<label>"));
                self.pos = path_start;
                if is_pattern {
                    let pat = self.string().unwrap_or_default();
                    let eg = pat.replace("<label>", "cello");
                    self.error(start, "include each player's file in their part")
                        .code(E0104)
                        .help(format!("write `#part(cello)[ #include \"{eg}\" ]` for each player"))
                        .note("the movement learns who plays from its parts");
                } else if let Some(saved) = self.enter_include(start) {
                    self.top_level_in(doc, End::Eof);
                    self.leave_include(saved);
                }
            }
            "let" => self.let_binding(start),
            "score" | "parts" => self.old_output_block(word, start),
            "global" => {
                if !self.in_movement {
                    self.global_span.get_or_insert(self.sp(start));
                }
                if let Some(c) = self.open_body(start, "global") {
                    let outer = self.spacer_line.replace(SpacerLine::Global);
                    let scope = self.scope;
                    let mut items = self.music_seq_in(End::Char(c));
                    // Bar numbers follow the rules written here, to the end
                    // of the score even if the block's spacers end before.
                    self.tell_scope(&mut items);
                    self.scope = scope;
                    self.tell_scope(&mut vec![]);
                    self.spacer_line = outer;
                    doc.global_music.extend(items);
                }
            }
            "chords" | "numerals" | "figured-bass" => {
                // System-wide: one line of symbols for the whole score.
                let Some(kind) = SymbolKind::from_line(&word) else { return };
                if !self.in_movement {
                    self.symbols_span.get_or_insert((kind, self.sp(start)));
                }
                if let Some(Item::ChordsLine { place, items, span, .. }) = self.symbol_line(kind, start) {
                    if place.is_some() {
                        let line = kind.a_line().trim_start_matches("a ");
                        let choices = if kind == SymbolKind::Chords { "`groups`, `top`, `parts` or `none`" } else { "`bottom`, `groups`, `top`, `parts` or `none`" };
                        self.error_at(span, format!("a system-wide {line} has no `place`"))
                            .code(E0117)
                            .help(format!("choose the staves it is drawn on with the style setting `{}.system`: {choices}", kind.line()));
                    }
                    match kind {
                        SymbolKind::Chords => doc.system_chords.extend(items),
                        SymbolKind::Numerals => doc.system_numerals.extend(items),
                        SymbolKind::Figures => doc.system_figures.extend(items),
                    }
                }
            }
            "style" => self.old_style_block(start),
            "lyric" | "chord-symbol" | "numeral" | "figures" => {
                self.skip_call_syntax();
                self.misplaced(word, start);
            }
            "staff" | "voice" | "dynamics" | "lyrics" => {
                self.skip_call_syntax();
                self.error(start, format!("`#{word}[ … ]` goes inside a part"))
                    .code(E0007)
                    .help(format!("write `#part(piano)[ #{word}[ … ] ]`"));
            }
            _ => unreachable!("structural command `{word}`"),
        }
    }

    /// After the old word `score` or `parts`: is a block (or `parts(…)`) next?
    fn at_output_block(&self, word: &str) -> bool {
        let r = self.rest();
        (word == "parts" && r.starts_with('(')) || r.trim_start().starts_with('{')
    }

    /// Music at the top level of a file: the implicit sketch part. Music
    /// written in several runs (split by a `#let` or a set rule) continues
    /// the same part.
    fn implicit_part(&mut self, doc: &mut Document, start: usize) {
        let items = self.music_seq(End::TopLevel);
        let span = self.sp(start);
        if let Some(p) = doc.parts.iter_mut().find(|p| p.implicit) {
            if let Some(v) = p.staves.first_mut().and_then(|st| st.voices.first_mut()) {
                v.extend(items);
                return;
            }
        }
        // A clef before the first note picks the sketch staff, so the first
        // note is placed from that clef's middle line, as in a part written
        // for an instrument in that clef.
        let first = items.iter().find(|i| !matches!(i, Item::Cmd { cmd, .. } if !matches!(cmd, Command::Clef(_))));
        let instrument = match first {
            Some(Item::Cmd { cmd: Command::Clef(c), .. }) => match instruments::ClefKind::parse(c) {
                Some(instruments::ClefKind::Bass) => "sketch-bass",
                Some(instruments::ClefKind::Alto) => "sketch-alto",
                Some(instruments::ClefKind::Tenor) => "sketch-tenor",
                _ => "sketch",
            },
            _ => "sketch",
        };
        doc.parts.push(PartDef {
            handle: "sketch".into(),
            handle_span: span,
            instrument: instrument.into(),
            instrument_span: None,
            name: Some(String::new()),
            short_name: None,
            staves: vec![StaffDef { voices: vec![items], lyrics: vec![], span }],
            scope: 0,
            span,
            implicit: true,
        });
    }

    /// Top-level music makes a sketch part only in a file (or movement) with
    /// no `#part` blocks: next to real parts it would belong to none of them.
    fn check_implicit(&mut self, doc: &Document) {
        let Some(sketch) = doc.parts.iter().find(|p| p.implicit) else { return };
        let Some(part) = doc.parts.iter().find(|p| !p.implicit) else { return };
        // Point at the first word of the sketch music, not all of it.
        let span = sketch.span;
        let text = self.sources.text_in(span);
        let word = text.split(char::is_whitespace).next().unwrap_or("");
        let first = Span { start: span.start, end: span.start + word.len().max(1) };
        let handle = part.handle.clone();
        let part_span = part.handle_span;
        let what = match word.strip_prefix('#').map(|r| r.split(|c: char| !is_ident_char(c)).next().unwrap_or("")) {
            Some(cmd) if !cmd.is_empty() => format!("`#{cmd}` at the top level of a file that has parts"),
            _ => "music at the top level of a file that has parts".to_string(),
        };
        let help = format!("put it inside the part it belongs to, such as `#part({handle})[ … ]`");
        self.error_at(first, what)
            .code(E0007)
            .label("belongs to no part")
            .secondary(part_span, format!("this file has parts, such as `#part({handle})`"))
            .note("notation at the top level becomes a sketch part only in a file with no `#part` blocks")
            .help(help);
    }

    fn looks_like_music(&self) -> bool {
        let mut chars = self.rest().chars();
        match chars.next() {
            Some(c) if "abcdefgrR<|(#".contains(c) => {
                let next = chars.next();
                c == '<' || c == '|' || c == '(' || c == '#' || next.map_or(true, |n| !n.is_ascii_alphabetic() || matches!(n, 's' | 'f' | 'n' | 'b' | 'x'))
            }
            _ => false,
        }
    }

    fn let_binding(&mut self, start: usize) {
        self.skip_ws();
        let name = self.ident();
        self.skip_ws();
        if name.is_empty() || !self.eat('=') {
            self.error(start, "expected a variable definition").code(E0103).help("write `#let name = [ … ]`");
            return;
        }
        let name_at = self.src[start..].find(&name).map_or(start, |i| start + i);
        if STRUCTURE.contains(&name.as_str()) || HEADER_KEYS.contains(&name.as_str()) || commands::is_command(&name) {
            self.error_in(name_at, name_at + name.len(), format!("`{name}` is a built-in command, so it cannot be a variable name"))
                .code(E0103)
                .label(format!("`#{name}` is a command"))
                .help("choose another name");
        }
        if self.outer_vars.as_ref().is_some_and(|o| o.contains(&name)) {
            self.error_in(name_at, name_at + name.len(), format!("`{name}` is already a variable of the whole work"))
                .code(E0103)
                .help("give this movement's variable another name");
        }
        self.skip_ws();
        if self.let_preset(&name) {
            return;
        }
        self.presets.remove(&name);
        let close = if self.eat('[') {
            ']'
        } else if self.eat('{') {
            let b = self.pos - 1;
            self.error_in(b, b + 1, "a variable's music goes in square brackets").code(E0005).label("expected `[`").help(format!("as in Typst, write `#let {name} = [ … ]`"));
            '}'
        } else {
            self.error(start, format!("expected `[` after `#let {name} =`")).code(E0103).help(format!("write the music in brackets: `#let {name} = [ c4 d e ]`"));
            return;
        };
        // A variable may hold chord symbols, to be used in a `#chords` line.
        self.chord_symbols += 1;
        let items = self.music_seq(End::Char(close));
        self.chord_symbols -= 1;
        self.vars.insert(name, items);
    }

    /// `line.with(zigzag, text: "press.")` after `#let name =`: the command
    /// with options of its own, as Typst's functions have. False if it is
    /// not there.
    fn let_preset(&mut self, name: &str) -> bool {
        let start = self.pos;
        let sharp = self.eat('#');
        let of = self.ident();
        if of.is_empty() || !self.rest().starts_with(".with(") {
            self.pos = start;
            return false;
        }
        if sharp {
            let sp = self.g(start, start + 1);
            self.error_in(start, start + 1 + of.len(), format!("`{of}` needs no `#` here")).code(E0103).suggest(sp, "", "as in Typst, the value of a `#let` is code already");
        }
        let called = self.pos;
        self.pos += ".with(".len();
        let mut args = vec![];
        self.arg_list(&mut args);
        let found = commands::lookup(&of).filter(|(c, _)| PRESET_COMMANDS.contains(&c.name()));
        let Some((entry, canonical)) = found else {
            self.error_in(called - of.len(), called, format!("`{of}` cannot have options of its own")).code(E0103).help(format!("`with` works on {}", PRESET_COMMANDS.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", ")));
            return true;
        };
        let mut call = Call { args, ..Call::default() };
        call.tweak = self.take_tweak(&mut call.args, entry);
        self.check_args(&of, &call, entry);
        let spec = match canonical {
            "line" => self.line_spec(&call).map(PresetSpec::Line),
            "vline" => self.vline_spec(&call).map(PresetSpec::VLine),
            _ => self.cresc_spec(&call).map(PresetSpec::Cresc),
        };
        self.vars.remove(name);
        if let Some(spec) = spec {
            self.presets.insert(name.to_string(), Rc::new(Preset { command: canonical.to_string(), written: of, tweak: call.tweak, spec }));
        }
        true
    }

    // ── style blocks ───────────────────────────────────────────────────
    /// `key: value` entries (or `group { … }` sections) until `end`.
    fn style_block(&mut self, doc: &mut Document, prefix: &str, end: End) {
        loop {
            self.skip_ws();
            while self.eat(';') || self.eat(',') {
                self.skip_ws();
            }
            if self.at_eof() {
                if let End::Char(c) = end {
                    let at = self.src.trim_end().len();
                    self.error_in(at, at, "unclosed style block").code(E0001).label(format!("expected `{c}` before the end of the file"));
                }
                return;
            }
            if let End::Char(c) = end {
                if self.eat(c) {
                    return;
                }
            }
            let start = self.pos;
            if self.eat_include() {
                if let Some(saved) = self.enter_include(start) {
                    self.style_block(doc, prefix, End::Eof);
                    self.leave_include(saved);
                }
                continue;
            }
            let mut key = String::new();
            while let Some(c) = self.peek() {
                if is_ident_char(c) || c == '.' {
                    key.push(c);
                    self.bump();
                } else {
                    break;
                }
            }
            if key.is_empty() {
                self.bump();
                self.error(start, "expected a setting").code(E0110).help("a style block holds settings like `beams.thickness: 0.6`");
                continue;
            }
            let full = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
            self.skip_inline_ws();
            if self.eat('{') {
                self.error(start, "a group of settings is a dictionary").code(E0110).help(format!("as in Typst, write `{key}: (setting: value, …)`"));
                self.style_block(doc, &full, End::Char('}'));
                continue;
            }
            if !self.eat(':') && !self.eat('=') {
                self.error(start, format!("expected `:` after `{full}`")).code(E0110).help(format!("write `{full}: value`"));
                continue;
            }
            self.skip_inline_ws();
            if self.at_dictionary() {
                // `beams: (thickness: 0.6, slope: 1)`: settings of a group.
                self.bump();
                self.style_block(doc, &full, End::Char(')'));
                continue;
            }
            let value = self.style_value();
            doc.style.push(StyleEntry { key: full, value, span: self.sp(start) });
        }
    }

    /// True at `(` opening a dictionary, `(key: …`, rather than a list.
    fn at_dictionary(&self) -> bool {
        let Some(r) = self.rest().strip_prefix('(') else { return false };
        let r = r.trim_start();
        let end = r.find(|c: char| !(is_ident_char(c) || c == '.')).unwrap_or(r.len());
        end > 0 && !r[..end].starts_with(|c: char| c.is_ascii_digit() || c == '-') && r[end..].trim_start_matches([' ', '\t']).starts_with(':')
    }

    fn skip_inline_ws(&mut self) {
        while matches!(self.peek(), Some(c) if c == ' ' || c == '\t') {
            self.bump();
        }
    }

    fn style_value(&mut self) -> serde_json::Value {
        use serde_json::Value;
        self.skip_inline_ws();
        if self.peek() == Some('"') {
            return Value::String(self.string().unwrap_or_default());
        }
        if self.eat('[') || self.eat('(') {
            let mut items = vec![];
            loop {
                self.skip_ws();
                if self.eat(']') || self.eat(')') || self.at_eof() {
                    break;
                }
                if self.eat(',') {
                    continue;
                }
                let before = self.pos;
                items.push(self.style_value());
                if self.pos == before {
                    self.bump();
                }
            }
            return Value::Array(items);
        }
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c == '\n' || c == ';' || c == '}' || c == ',' || c == ']' || c == ')' {
                break;
            }
            if c == '/' && self.peek_at(1) == Some('/') {
                break;
            }
            self.bump();
        }
        let raw = self.src[start..self.pos].trim();
        match raw {
            "true" | "on" | "yes" => Value::Bool(true),
            "false" | "off" | "no" => Value::Bool(false),
            _ => match raw.parse::<f64>() {
                Ok(n) => serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null),
                Err(_) => Value::String(raw.to_string()),
            },
        }
    }

    // ── parts and staves ───────────────────────────────────────────────
    /// After `#part`: `(label, name: "…", short: "…")`, then the body `[ … ]`,
    /// or nothing (an error the caller reports).
    fn part(&mut self, start: usize) -> Option<PartDef> {
        let args = self.struct_args();
        let (mut label, mut name, mut short_name, mut given) = (None, None, None, None);
        let mut n = 0;
        for a in &args {
            let key = match &a.name {
                Some(k) => k.clone(),
                None => {
                    n += 1;
                    ["label", "name", "short"].get(n - 1).copied().unwrap_or("").to_string()
                }
            };
            match key.as_str() {
                "label" => label = self.label_arg(a, "#part(LABEL)[ … ]"),
                "name" | "short" if !a.quoted => {
                    let sp = self.g(a.start, a.end);
                    let t = a.text.clone();
                    self.arg_error(a, format!("expected the {key} in quotes")).suggest(sp, format!("\"{t}\""), "quote it");
                }
                "name" => name = Some(a.text.clone()),
                "short" => short_name = Some(a.text.clone()),
                "instrument" => given = self.instrument_arg(a),
                "" => {
                    self.arg_error(a, "too many arguments for `#part`").help("`#part` takes the label, then `name:`, `short:` and `instrument:`, e.g. `#part(violin1, name: \"Violin I\", short: \"Vln. I\")`");
                }
                k => {
                    let k = k.to_string();
                    self.arg_error(a, format!("`#part` has no option `{k}`")).label("unknown option").help("the options are `name`, `short` and `instrument`");
                }
            }
        }
        let Some((handle, handle_span)) = label else {
            if !args.iter().any(|a| a.name.as_deref() == Some("label") || a.name.is_none()) {
                self.error(start, "expected the part's label").code(E0104).help("write `#part(violin)[ … ]` or `#part(violin1, name: \"Violin I\")[ … ]`");
            }
            self.skip_ws();
            self.skip_call_syntax();
            return None;
        };
        let (instrument, instrument_span) = match given {
            Some((id, sp)) => (id, Some(sp)),
            None => {
                let instrument = instruments::instrument_of_handle(&handle).to_string();
                (instrument, None)
            }
        };
        let save = self.pos;
        self.skip_ws();
        if !matches!(self.peek(), Some('[' | '{')) {
            // No body: the caller reports it.
            self.pos = save;
            return Some(PartDef { handle, handle_span, instrument, instrument_span, name, short_name, staves: vec![], scope: 0, span: self.sp(start), implicit: false });
        }
        let close = self.open_body(start, "part")?;
        let mut p = self.part_with_body(handle, handle_span, instrument, name, short_name, start, End::Char(close));
        p.instrument_span = instrument_span;
        // Empty brackets, as while the part is being written: an empty staff.
        if p.staves.is_empty() {
            p.staves.push(StaffDef { span: p.span, ..Default::default() });
        }
        Some(p)
    }

    /// An instrument id argument, `instrument: clarinet-a` or the first
    /// argument of `#instrument-change(…)`: checked against the instrument list.
    fn instrument_arg(&mut self, a: &Arg) -> Option<(String, Span)> {
        let t = a.text.trim();
        let span = self.g(a.start, a.end);
        if a.quoted || t.is_empty() || !t.chars().all(|c| is_ident_char(c) || c == '_') {
            self.arg_error(a, "expected an instrument id, written bare: `instrument: clarinet-a` (run `rastrum instruments` for the list)");
            return None;
        }
        match instruments::lookup(t) {
            Some(i) => Some((i.id.to_string(), span)),
            None => {
                let hint = instruments::suggest(t).map(|s| format!(" (did you mean `{s}`?)")).unwrap_or_default();
                self.arg_error(a, format!("unknown instrument `{t}`{hint}; run `rastrum instruments` for the list"));
                None
            }
        }
    }

    /// The body of a part, up to `end`, as a part definition.
    #[allow(clippy::too_many_arguments)]
    fn part_with_body(&mut self, handle: String, handle_span: Span, instrument: String, name: Option<String>, short_name: Option<String>, start: usize, end: End) -> PartDef {
        let inst = instruments::lookup(&instrument);
        self.drum_lines = inst.filter(|i| i.percussion).map(|i| i.staff_lines);
        self.part_drums = self.drum_lines;
        self.staves_seen = 0;
        self.many_staves = false;
        let outer_part = self.cur_part.replace(handle.clone());
        let mut body = PartBody::default();
        let (scope, outer_scope) = (self.scope, self.part_scope.take());
        let note_scope = std::mem::take(&mut self.note_scope);
        let look = self.look.clone();
        self.part_body(&mut body, start, end);
        self.look = look;
        let part_scope = self.part_scope.take().unwrap_or(self.scope);
        self.scope = scope;
        self.note_scope = note_scope;
        self.part_scope = outer_scope;
        self.cur_part = outer_part;
        let mut staves = body.staves;
        let mut implicit = body.implicit;
        if only_lines(&body.implicit_voice) && implicit.voices.is_empty() && !staves.is_empty() {
            self.part_lines(body.implicit_voice, &body.implicit_after, &mut staves);
        } else if !body.implicit_voice.is_empty() {
            implicit.voices.insert(0, body.implicit_voice);
        }
        if !implicit.voices.is_empty() {
            implicit.span = self.sp(start);
            staves.insert(0, implicit);
        } else if !implicit.lyrics.is_empty() {
            if let Some(first) = staves.first_mut() {
                first.lyrics.extend(implicit.lyrics);
            }
        }
        self.drum_lines = None;
        PartDef { handle, handle_span, instrument, instrument_span: None, name, short_name, staves, scope: part_scope, span: self.sp(start), implicit: false }
    }

    /// `#dynamics[ … ]` lines written in a part beside its staves. They are
    /// centred between two staves: the ones they are written between, or the
    /// first two when written before or after all the staves. With `place`
    /// they go above the first staff or below the last. Each becomes a line of
    /// the staff it hangs on, from the start of the music.
    fn part_lines(&mut self, lines: Vec<Item>, after: &[usize], staves: &mut [StaffDef]) {
        let last = staves.len() - 1;
        for (line, &after) in lines.into_iter().zip(after).rev() {
            let (place, items, span) = match line {
                Item::DynamicsLine { place, items, span } => (place, items, span),
                // The bass and its analysis go with the last staff.
                Item::ChordsLine { kind: SymbolKind::Numerals | SymbolKind::Figures, place, .. } => {
                    let staff = &mut staves[if place == Some(true) { 0 } else { last }];
                    match staff.voices.first_mut() {
                        Some(v) => v.insert(0, line),
                        None => staff.voices.push(vec![line]),
                    }
                    continue;
                }
                Item::ChordsLine { span, .. } => {
                    self.error_at(span, "a chords line outside the staves of a part that has staves").code(E0106).help("put each `#chords[ … ]` inside the `#staff[ … ]` it belongs to");
                    continue;
                }
                _ => continue,
            };
            let (staff, place) = match place {
                DynPlace::Above => (0, place),
                DynPlace::Below => (last, place),
                _ if last == 0 => (0, DynPlace::Auto),
                _ if (1..=last).contains(&after) => (after - 1, DynPlace::Between),
                _ => (0, DynPlace::Between),
            };
            let line = Item::DynamicsLine { place, items, span };
            match staves[staff].voices.first_mut() {
                Some(v) => v.insert(0, line),
                None => staves[staff].voices.push(vec![line]),
            }
        }
    }

    // ── movements ──────────────────────────────────────────────────────
    /// After `#movement`: `(<handle>, title: "Name")[ … ]`.
    fn movement(&mut self, doc: &mut Document, start: usize) {
        let args = self.struct_args();
        let (mut handle, mut title) = (None, None);
        let mut n = 0;
        for a in &args {
            let key = match &a.name {
                Some(k) => k.clone(),
                None => {
                    n += 1;
                    // The handle is optional: a lone quoted argument is the title.
                    if n == 1 && a.quoted {
                        n = 2;
                    }
                    ["handle", "title"].get(n - 1).copied().unwrap_or("").to_string()
                }
            };
            match key.as_str() {
                "handle" => handle = self.label_arg(a, "#movement(LABEL, title: \"Adagio\")[ … ]"),
                "title" if !a.quoted => {
                    let sp = self.g(a.start, a.end);
                    let t = a.text.clone();
                    self.arg_error(a, "expected the title in quotes").suggest(sp, format!("\"{t}\""), "quote it");
                }
                "title" => title = Some(a.text.clone()),
                "" => {
                    self.arg_error(a, "too many arguments for `#movement`").help("`#movement` takes a handle and a title: `#movement(adagio, title: \"Adagio\")[ … ]`");
                }
                k => {
                    let k = k.to_string();
                    self.arg_error(a, format!("`#movement` has no option `{k}`")).label("unknown option").help("the only option is `title`");
                }
            }
        }
        let Some(close) = self.open_body(start, "movement") else { return };
        if self.in_movement {
            let outer = self.movement_open;
            self.error_in(start, start + "#movement".len(), "movements do not nest")
                .code(E0105)
                .secondary(outer, "inside this movement")
                .help("close the movement before starting the next one");
            let mut junk = Document::default();
            self.top_level_in(&mut junk, End::Char(close));
            return;
        }
        self.movement_count += 1;
        self.in_movement = true;
        self.movement_open = self.g(start, start + "#movement".len());
        let (work_vars, work_presets) = (self.vars.clone(), self.presets.clone());
        self.outer_vars = Some(work_vars.keys().chain(work_presets.keys()).cloned().collect());
        let mut inner = Document::default();
        self.top_level_in(&mut inner, End::Char(close));
        self.check_implicit(&inner);
        self.vars = work_vars;
        self.presets = work_presets;
        self.outer_vars = None;
        self.in_movement = false;
        let title = title.or_else(|| inner.header.iter().find(|(k, _)| k == "title").map(|(_, v)| crate::render::markup_plain(v)));
        inner.header.retain(|(k, _)| k != "title");
        doc.movements.push(Movement { handle, title, doc: inner, span: self.sp(start) });
    }

    /// Checks that need the whole work: where music and
    /// `global` may go, movement handles, and likely typos in labels.
    fn check_work(&mut self, doc: &Document) {
        if doc.movements.is_empty() {
            return;
        }
        for p in &doc.parts {
            self.error_at(p.handle_span, "a part outside the movements of a work")
                .code(E0105)
                .help(format!("this work has movements, so `#part({})[ … ]` goes inside each `#movement[ … ]` it plays in", p.handle));
        }
        if let Some((kind, sp)) = self.symbols_span {
            let line = kind.line();
            self.error_at(sp, format!("a system-wide `#{line}[ … ]` outside the movements of a work"))
                .code(E0105)
                .help("put it inside the movement it belongs to")
                .note(format!("this work has movements, and the spacers of `#{line}[ … ]` count the bars of one movement"));
        }
        if let Some(sp) = self.global_span {
            self.error_at(sp, "`#global[ … ]` outside the movements of a work")
                .code(E0105)
                .help("put it inside a movement")
                .note("this work has movements, and the spacers of `#global[ … ]` count the bars of one movement");
        }
        let mut seen: Vec<&str> = vec![];
        for m in &doc.movements {
            if let Some((h, sp)) = &m.handle {
                if seen.contains(&h.as_str()) {
                    let first = doc.movements.iter().find_map(|m| m.handle.as_ref().filter(|(o, _)| o == h).map(|(_, s)| *s)).unwrap_or_default();
                    self.error_at(*sp, format!("two movements have the handle `{h}`")).code(E0107).label("second use").secondary(first, "first used here");
                } else if let Some(p) = doc.movements.iter().flat_map(|m| &m.doc.parts).find(|p| &p.handle == h) {
                    let ps = p.handle_span;
                    self.error_at(*sp, format!("`{h}` is a part label")).code(E0107).secondary(ps, "the part").help("give the movement a different handle");
                }
                seen.push(h);
            }
        }
        // A label in only one movement that is close to another label is
        // probably a typo (`vilin1` for `violin1`).
        let labels: Vec<String> = {
            let mut v: Vec<String> = vec![];
            for m in &doc.movements {
                for p in &m.doc.parts {
                    if !v.contains(&p.handle) {
                        v.push(p.handle.clone());
                    }
                }
            }
            v
        };
        for m in &doc.movements {
            for part in &m.doc.parts {
                let count = doc.movements.iter().filter(|o| o.doc.parts.iter().any(|p| p.handle == part.handle)).count();
                if count > 1 {
                    continue;
                }
                let others: Vec<String> = labels.iter().filter(|l| **l != part.handle).cloned().collect();
                if let Some(c) = closest(&part.handle, &others) {
                    let h = &part.handle;
                    let sp = part.handle_span;
                    self.warn(sp, format!("`{h}` plays in no other movement")).code(W0009).suggest(sp, c, format!("did you mean `{c}`?"));
                }
            }
        }
    }

    fn part_body(&mut self, body: &mut PartBody, start: usize, end: End) {
        loop {
            self.skip_ws();
            if self.at_eof() {
                if let End::Char(c) = end {
                    self.unclosed(start, start + "#part".len(), c, "part");
                }
                break;
            }
            if self.eat_end(end) {
                break;
            }
            let s = self.pos;
            if self.eat_include() {
                if let Some(saved) = self.enter_include(s) {
                    let (scope, look) = (self.scope, self.look.clone());
                    self.part_body(body, 0, End::Eof);
                    self.scope = scope;
                    self.restore_look(look, &mut body.implicit_voice);
                    body.implicit_after.resize(body.implicit_voice.len(), body.staves.len());
                    self.leave_include(saved);
                }
                continue;
            }
            match self.block_word() {
                Some("staff") => {
                    let st = self.staff(s);
                    body.staves.push(st);
                }
                Some("voice") => {
                    if let Some(v) = self.old_voice(s) {
                        body.implicit.voices.push(v);
                    }
                }
                Some("lyrics") => {
                    let l = self.lyrics(s);
                    body.implicit.lyrics.push(l);
                }
                _ => {
                    let items = self.music_seq_until_block(end);
                    body.implicit_after.resize(body.implicit_voice.len() + items.len(), body.staves.len());
                    body.implicit_voice.extend(items);
                }
            }
        }
    }

    /// `#staff`, `#voice` or `#lyrics` next (consumed, with any old bare
    /// spelling reported): the word.
    fn block_word(&mut self) -> Option<&'static str> {
        for w in ["staff", "voice", "lyrics"] {
            if self.at_hash(w) {
                self.pos += 1 + w.len();
                return Some(w);
            }
        }
        let rest = self.rest();
        let end = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
        let w = ["staff", "voice", "lyrics"].into_iter().find(|k| *k == &rest[..end])?;
        let after = rest[end..].trim_start();
        if after.starts_with('{') || (w == "lyrics" && after.starts_with("include")) {
            let s = self.pos;
            self.pos += w.len();
            let sp = self.g(s, s);
            self.error_in(s, s + w.len(), format!("`{w}` is a command now")).code(E0004).label("missing `#`").help(format!("write `#{w}[ … ]`")).suggest(sp, "#", "add `#`");
            self.legacy_body = true;
            return Some(w);
        }
        None
    }

    /// True if `#staff`, `#voice` or `#lyrics` (or an old bare spelling) is next.
    fn at_block_word(&self) -> bool {
        ["staff", "voice", "lyrics"].iter().any(|w| {
            self.at_hash(w) || {
                let rest = self.rest();
                rest.starts_with(w) && {
                    let after = &rest[w.len()..];
                    !after.chars().next().is_some_and(is_ident_char) && {
                        let after = after.trim_start();
                        after.starts_with('{') || (*w == "lyrics" && after.starts_with("include"))
                    }
                }
            }
        })
    }

    /// After `#staff`: its body.
    fn staff(&mut self, start: usize) -> StaffDef {
        let mut st = StaffDef::default();
        let Some(close) = self.open_body(start, "staff") else { return st };
        let mut implicit: Vec<Item> = Vec::new();
        let (scope, note_scope) = (self.scope, std::mem::take(&mut self.note_scope));
        // Each staff starts on the player's first instrument.
        if self.staves_seen > 0 {
            self.drum_lines = self.part_drums.filter(|_| !self.many_staves);
        }
        self.staves_seen += 1;
        // What was set in the part before the staff holds in it.
        let look = self.look.clone();
        if look != Look::default() {
            implicit.push(Item::Cmd { cmd: Command::Look(look.clone()), span: Span::default() });
        }
        self.staff_body(&mut st, &mut implicit, start, End::Char(close));
        self.look = look;
        (self.scope, self.note_scope) = (scope, note_scope);
        if !implicit.is_empty() {
            st.voices.insert(0, implicit);
        }
        st.span = self.sp(start);
        st
    }

    fn staff_body(&mut self, st: &mut StaffDef, implicit: &mut Vec<Item>, start: usize, end: End) {
        loop {
            self.skip_ws();
            if self.at_eof() {
                if let End::Char(c) = end {
                    self.unclosed(start, start + "#staff".len(), c, "staff");
                }
                break;
            }
            if self.eat_end(end) {
                break;
            }
            let s = self.pos;
            if self.eat_include() {
                if let Some(saved) = self.enter_include(s) {
                    let (scope, look) = (self.scope, self.look.clone());
                    self.staff_body(st, implicit, 0, End::Eof);
                    self.scope = scope;
                    self.restore_look(look, implicit);
                    self.leave_include(saved);
                }
                continue;
            }
            match self.block_word() {
                Some("voice") => {
                    if let Some(v) = self.old_voice(s) {
                        st.voices.push(v);
                    }
                }
                Some("lyrics") => {
                    st.lyrics.push(self.lyrics(s));
                }
                Some(_) => {
                    self.skip_ws();
                    self.skip_call_syntax();
                    self.error(s, "staves do not nest").code(E0106).help("close this `#staff[ … ]` before starting the next");
                }
                None => implicit.extend(self.music_seq_until_block(end)),
            }
        }
    }

    /// After the old `#voice`: report it, and read its music.
    fn old_voice(&mut self, start: usize) -> Option<Vec<Item>> {
        let c = self.open_body(start, "voice")?;
        self.error_in(start, start + "#voice".len(), "there is no `#voice`").code(E0106).help("write the voices of a staff together: `#voices[ e2 f ][ c2 d ]`");
        Some(self.own_line(End::Char(c)))
    }

    /// Music that starts a voice or line of its own, whose notes are yet to
    /// be told the rules they are under.
    fn own_line(&mut self, end: End) -> Vec<Item> {
        let note_scope = std::mem::take(&mut self.note_scope);
        let items = self.music_seq(end);
        self.note_scope = note_scope;
        items
    }

    /// One `[ … ]` of `#voices` or `#divisi`, after its `[`. A stem direction
    /// set before the voices yields to the voices' own.
    fn voice_block(&mut self) -> Vec<Item> {
        let look = self.look.clone();
        if look.stem.is_none() || look.stem_outside {
            return self.music_seq(End::Char(']'));
        }
        self.look.stem_outside = true;
        let mut items = vec![Item::Cmd { cmd: Command::Look(self.look.clone()), span: Span::default() }];
        items.extend(self.music_seq(End::Char(']')));
        self.restore_look(look, &mut items);
        items
    }

    /// After `#voices`: `[ … ][ … ]`, each block one voice, the blocks
    /// touching as in Typst.
    fn voices(&mut self, start: usize) -> Option<Item> {
        if self.peek() == Some('(') {
            let args = self.struct_args();
            for a in &args {
                self.arg_error(a, "`#voices` has no options");
            }
        }
        let mut voices = vec![];
        // The voices start together, on the same instrument; the music after
        // them goes on from the first.
        let (drums, mut after) = (self.drum_lines, self.drum_lines);
        while self.peek() == Some('[') {
            self.bump();
            self.drum_lines = drums;
            voices.push(self.voice_block());
            if voices.len() == 1 {
                after = self.drum_lines;
            }
        }
        self.drum_lines = after;
        if voices.is_empty() {
            self.error(start, "expected the voices in brackets").code(E0106).help("one block for each voice: `#voices[ e2 f ][ c2 d ]`");
            return None;
        }
        Some(Item::Voices { voices, span: self.sp(start) })
    }

    /// After `#ossia`: `(place: above, label: "…", clef: treble)[ … ]`.
    fn ossia(&mut self, start: usize) -> Option<Item> {
        let args = if self.peek() == Some('(') { self.struct_args() } else { vec![] };
        let mut spec = OssiaSpec::default();
        for a in &args {
            let v = a.text.trim().trim_matches('"').to_string();
            match a.name.as_deref() {
                Some("place") | None if v == "above" || v == "below" => spec.above = Some(v == "above"),
                Some("place") => {
                    self.arg_error(a, format!("unknown placement `{v}`")).help("`place` is `above` or `below`");
                }
                Some("label") => spec.label = Some(v),
                Some("clef") => {
                    if crate::instruments::ClefKind::parse(&v).is_none() {
                        self.arg_error(a, format!("unknown clef `{v}`")).help("for example `treble`, `bass`, `alto`, `tenor`");
                    } else {
                        spec.clef = Some(v);
                    }
                }
                Some(k) => {
                    let k = k.to_string();
                    self.arg_error(a, format!("`#ossia` has no option `{k}`")).label("unknown option").help("the options are `place`, `label` and `clef`");
                }
                None => {
                    self.arg_error(a, format!("unknown placement `{v}`")).help("`place` is `above` or `below`");
                }
            }
        }
        let c = self.open_body(start, "ossia")?;
        let items = self.music_seq(End::Char(c));
        Some(Item::Ossia { spec, items, span: self.sp(start) })
    }

    /// After `#divisi`: `(mode: …, solo: …)[ … ][ … ]`, each block one
    /// division of the section.
    fn divisi(&mut self, start: usize) -> Option<Item> {
        let args = if self.peek() == Some('(') { self.struct_args() } else { vec![] };
        let mut spec = DivisiSpec::default();
        for a in &args {
            let v = a.text.trim().to_string();
            match a.name.as_deref() {
                Some("mode") | None if DivisiMode::parse(&v).is_some() && (a.name.is_some() || !a.quoted) => spec.mode = DivisiMode::parse(&v),
                Some("mode") => {
                    self.arg_error(a, format!("unknown divisi mode `{v}`")).help("`mode` is `auto`, `chords`, `voices` or `staves`");
                }
                Some("solo") => {
                    let inner = v.trim_start_matches('(').trim_end_matches(')');
                    let mut ok = true;
                    for n in inner.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                        match n.parse::<usize>() {
                            Ok(k) if k >= 1 => spec.solo.push(k),
                            _ => ok = false,
                        }
                    }
                    if !ok || spec.solo.is_empty() {
                        self.arg_error(a, format!("`solo` takes division numbers, not `{v}`")).help("count the blocks from 1: `solo: 1`, or several: `solo: (1, 2)`");
                        spec.solo.clear();
                    }
                }
                Some("label") => spec.label = Some(v.trim_matches('"').to_string()),
                Some(k) => {
                    let k = k.to_string();
                    self.arg_error(a, format!("`#divisi` has no option `{k}`")).label("unknown option").help("the options are `mode`, `solo` and `label`");
                }
                None => {
                    self.arg_error(a, format!("unknown divisi mode `{v}`")).help("`mode` is `auto`, `chords`, `voices` or `staves`");
                }
            }
        }
        let mut divisions = vec![];
        while self.peek() == Some('[') {
            self.bump();
            divisions.push(self.voice_block());
        }
        let span = self.sp(start);
        if divisions.len() < 2 {
            self.error(start, "a divisi needs two or more divisions").code(E0106).help("one block for each division: `#divisi[ e2 f ][ c2 d ]`");
            if divisions.is_empty() {
                return None;
            }
        }
        if let Some(&k) = spec.solo.iter().find(|&&k| k > divisions.len()) {
            let n = divisions.len();
            self.error_at(span, format!("`solo: {k}` names division {k}, but this divisi has {n}")).code(E0008).help("count the blocks from 1");
            spec.solo.retain(|&k| k <= n);
        }
        if spec.solo.len() >= divisions.len() && divisions.len() > 1 {
            self.warn(span, "every division of this divisi is a solo").code(W0021).help("for single players on one staff, use `#voices`; leave at least one division to the section");
        }
        spec.solo.sort();
        spec.solo.dedup();
        Some(Item::Divisi { spec, divisions, span })
    }

    /// After `#dynamics`: `(place: above)[ … ]`, a line of spacers that
    /// carries dynamics, hairpins and other marks at beats where the staff's
    /// notes have no onset: `#dynamics[ s2 s2-< | s1-f ]`. It runs beside the
    /// music from where it is written (inside a part or staff: from the
    /// start), as a voice of spacers, so it never changes stems or rests.
    fn dynamics_line(&mut self, start: usize) -> Option<Item> {
        let args = if self.peek() == Some('(') { self.struct_args() } else { vec![] };
        let mut place = DynPlace::Auto;
        for a in &args {
            match (a.name.as_deref(), a.text.trim()) {
                (Some("place"), "above") => place = DynPlace::Above,
                (Some("place"), "below") => place = DynPlace::Below,
                (Some("place"), "auto") => place = DynPlace::Auto,
                (Some("place"), v) => {
                    let v = v.to_string();
                    self.arg_error(a, format!("unknown placement `{v}`")).help("`place` is `above`, `below` or `auto`");
                }
                (None, _) => {
                    let sp = self.g(a.start, a.start);
                    self.arg_error(a, "`#dynamics` takes named options only").suggest(sp, "place: ", "name the option");
                }
                (Some(k), _) => {
                    let k = k.to_string();
                    self.arg_error(a, format!("`#dynamics` has no option `{k}`")).label("unknown option").help("the only option is `place`");
                }
            }
        }
        let c = self.open_body(start, "dynamics")?;
        let outer = self.spacer_line.replace(SpacerLine::Dynamics);
        let items = self.own_line(End::Char(c));
        self.spacer_line = outer;
        let whole = self.sp(start);
        self.check_dynamics_line(&items, whole);
        Some(Item::DynamicsLine { place, items, span: whole })
    }

    /// After `#chords`: `(place: below)[ … ]`, a line of spacers carrying
    /// chord symbols: `#chords[ F7 s2 Bb7 s2 | F7 s1 ]`. In music it
    /// runs beside the staff from where it is written; at the top level it is
    /// the score's system-wide chord line.
    /// `#numerals[ … ]` and `#figured-bass[ … ]` work the same way.
    fn symbol_line(&mut self, kind: SymbolKind, start: usize) -> Option<Item> {
        let name = kind.line();
        let mut args = if self.peek() == Some('(') { self.struct_args() } else { vec![] };
        let tweak = commands::lookup(name).and_then(|(entry, _)| self.take_tweak(&mut args, entry));
        let mut place = None;
        for a in &args {
            match (a.name.as_deref(), a.text.trim()) {
                (Some("place"), "above") => place = Some(true),
                (Some("place"), "below") => place = Some(false),
                (Some("place"), "auto") => place = None,
                (Some("place"), v) => {
                    let v = v.to_string();
                    self.arg_error(a, format!("unknown placement `{v}`")).help("`place` is `above`, `below` or `auto`");
                }
                (None, _) => {
                    let sp = self.g(a.start, a.start);
                    self.arg_error(a, format!("`#{name}` takes named options only")).suggest(sp, "place: ", "name the option");
                }
                (Some(k), _) => {
                    let k = k.to_string();
                    self.arg_error(a, format!("`#{name}` has no option `{k}`")).label("unknown option").help("the options are `place` and those every object takes (`color`, `scale`, …)");
                }
            }
        }
        let c = self.open_body(start, name)?;
        self.chord_symbols += 1;
        let outer_kind = self.symbol_line.replace(kind);
        let outer = self.spacer_line.replace(SpacerLine::Chords);
        let items = self.own_line(End::Char(c));
        self.spacer_line = outer;
        self.symbol_line = outer_kind;
        self.chord_symbols -= 1;
        let whole = self.sp(start);
        self.check_symbol_line(kind, &items, whole);
        let items = match tweak {
            Some(t) => each_symbol(items, &t),
            None => items,
        };
        Some(Item::ChordsLine { kind, place, items, span: whole })
    }

    fn check_symbol_line(&mut self, kind: SymbolKind, items: &[Item], whole: Span) {
        for it in items {
            let span = match it {
                Item::Note { span, .. }
                | Item::Chord { span, .. }
                | Item::Repeat { span, .. }
                | Item::Rest { span, .. }
                | Item::MeasureRest { span, .. }
                | Item::BarRepeat { span, .. }
                | Item::Slash { span, .. }
                | Item::Slashes { span, .. }
                | Item::Voices { span, .. }
                | Item::Divisi { span, .. }
                | Item::Ossia { span, .. } => *span,
                Item::Tuplet { items, .. } | Item::Cadenza { items, .. } => {
                    self.check_symbol_line(kind, items, whole);
                    continue;
                }
                Item::Grace { .. } | Item::Cue { .. } => whole,
                Item::DynamicsLine { span, .. } | Item::ChordsLine { span, .. } => {
                    self.error_at(*span, format!("lines do not nest in {}", kind.a_line())).code(E0117);
                    continue;
                }
                _ => continue,
            };
            self.error_at(span, format!("{} holds {} on spacers, not notes or rests", kind.a_line(), kind.symbols()))
                .code(E0117)
                .secondary(whole, format!("in this{}", kind.a_line().trim_start_matches('a')))
                .help(format!("move through time with spacers: `{}`", kind.example()));
        }
    }

    fn check_dynamics_line(&mut self, items: &[Item], whole: Span) {
        for it in items {
            let span = match it {
                Item::Note { span, .. }
                | Item::Chord { span, .. }
                | Item::Repeat { span, .. }
                | Item::Rest { span, .. }
                | Item::MeasureRest { span, .. }
                | Item::BarRepeat { span, .. }
                | Item::Slash { span, .. }
                | Item::Slashes { span, .. } => *span,
                Item::Tuplet { items, .. } | Item::Cadenza { items, .. } => {
                    self.check_dynamics_line(items, whole);
                    continue;
                }
                Item::Grace { .. } | Item::Cue { .. } => whole,
                Item::DynamicsLine { span, .. } | Item::ChordsLine { span, .. } => {
                    self.error_at(*span, "dynamics lines do not nest").code(E0106);
                    continue;
                }
                Item::Voices { span, .. } | Item::Divisi { span, .. } | Item::Ossia { span, .. } => *span,
                _ => continue,
            };
            self.error_at(span, "a dynamics line holds spacers, not notes or rests")
                .code(E0106)
                .secondary(whole, "in this dynamics line")
                .help("move through time with spacers: `#dynamics[ s2 s2-< | s1-f ]`");
        }
    }

    /// After `#lyrics`: `(verse: "1.")[ … ]`.
    fn lyrics(&mut self, start: usize) -> Verse {
        let (label, tweak) = self.verse_label();
        let scope = self.scope;
        let mut syllables = self.lyric_syllables(start);
        self.scope = scope;
        if let Some(outer) = tweak {
            for s in &mut syllables {
                s.tweak = Some(Box::new(s.tweak.take().map_or_else(Tweak::default, |t| *t).within(&outer)));
            }
        }
        Verse { label, syllables }
    }

    /// `(verse: "1.")` after `#lyrics`, if there: the label, and how the
    /// syllables are adjusted.
    fn verse_label(&mut self) -> (Option<String>, Tw) {
        if self.peek() != Some('(') {
            return (None, None);
        }
        let mut label = None;
        let mut args = self.struct_args();
        let tweak = commands::lookup("lyrics").and_then(|(entry, _)| self.take_tweak(&mut args, entry));
        for a in &args {
            match (a.name.as_deref(), a.text.trim()) {
                (Some("verse"), v) => label = Some(v.trim_start_matches('[').trim_end_matches(']').to_string()).filter(|v| !v.is_empty()),
                (None, _) => {
                    let sp = self.g(a.start, a.start);
                    self.arg_error(a, "`#lyrics` takes named options only").suggest(sp, "verse: ", "name the option");
                }
                (Some(k), _) => {
                    let k = k.to_string();
                    self.arg_error(a, format!("`#lyrics` has no option `{k}`")).label("unknown option").help("the options are `verse`, `#lyrics(verse: \"2.\")[ … ]`, and those every object takes (`color`, `scale`, …)");
                }
            }
        }
        (label, tweak)
    }

    fn lyric_syllables(&mut self, start: usize) -> Vec<Syllable> {
        self.skip_ws();
        let mut out = Vec::new();
        if self.at_keyword("include") {
            // The old `lyrics include "verse.txt"`.
            self.pos += "include".len();
            self.error(start, "lyrics from a file are included inside the brackets").code(E0004).help("write `#lyrics[#include \"verse.txt\"]`");
            if let Some(saved) = self.enter_include(start) {
                self.lyric_items(&mut out, start, End::Eof);
                self.leave_include(saved);
            }
            return out;
        }
        let Some(close) = self.open_body(start, "lyrics") else { return out };
        self.lyric_items(&mut out, start, End::Char(close));
        out
    }

    fn lyric_items(&mut self, out: &mut Vec<Syllable>, start: usize, end: End) {
        loop {
            self.skip_ws();
            if self.at_eof() {
                if let End::Char(c) = end {
                    self.unclosed(start, start + "#lyrics".len(), c, "lyrics");
                }
                break;
            }
            if self.eat_end(end) {
                break;
            }
            let s = self.pos;
            if self.eat_include() {
                if let Some(saved) = self.enter_include(s) {
                    let scope = self.scope;
                    self.lyric_items(out, s, End::Eof);
                    self.scope = scope;
                    self.leave_include(saved);
                }
                continue;
            }
            if let Some(kw) = self.at_rule() {
                self.pos += 1 + kw.len();
                self.rule_in_lyrics(kw, s);
                continue;
            }
            let mut tweak = None;
            let text = if self.at_hash("lyric") {
                // `#lyric(color: red)[Glo-]`
                self.pos += "#lyric".len();
                let Some((entry, _)) = commands::lookup("lyric") else { continue };
                let mut call = self.call(entry);
                self.check_args("lyric", &call, entry);
                tweak = call.tweak.take();
                match call.body {
                    Some(Content::Text(t)) if !t.trim().is_empty() => t.trim().to_string(),
                    _ => {
                        self.error(s, "`#lyric` needs its syllable in brackets").code(E0008).help("e.g. `#lyric(color: red)[Glo-]`");
                        continue;
                    }
                }
            } else if self.peek() == Some('"') {
                self.string().unwrap_or_default()
            } else {
                let s = self.pos;
                while matches!(self.peek(), Some(c) if !c.is_whitespace() && c != '}' && c != ']') {
                    self.bump();
                }
                self.src[s..self.pos].to_string()
            };
            if text.is_empty() {
                // A stray closing bracket.
                self.bump();
                continue;
            }
            if text == "|" || text == "||" || text == "|." {
                continue;
            }
            if text == "_" || text == "__" {
                out.push(Syllable { text: String::new(), hyphen: false, skip: true, scope: self.scope, tweak, span: self.sp(s) });
            } else if text == "--" || text == "-" {
                if let Some(last) = out.last_mut() {
                    last.hyphen = true;
                }
            } else if let Some(t) = text.strip_suffix('-') {
                out.push(Syllable { text: t.to_string(), hyphen: true, skip: false, scope: self.scope, tweak, span: self.sp(s) });
            } else {
                out.push(Syllable { text, hyphen: false, skip: false, scope: self.scope, tweak, span: self.sp(s) });
            }
        }
    }

    // ── music ──────────────────────────────────────────────────────────
    /// Parse music until `#staff`/`#voice`/`#lyrics`, an `#include` or the
    /// part's or staff's closing bracket (`end`). Rules in it last to the end
    /// of the part or staff, past `#lyrics` and `#staff` blocks.
    /// Tell the notes that follow which rules they are under, if that changed.
    fn tell_scope(&mut self, items: &mut Vec<Item>) {
        if self.note_scope != self.scope {
            items.push(Item::Cmd { cmd: Command::RuleScope(self.scope), span: Span::default() });
            self.note_scope = self.scope;
            self.note_scopes += 1;
        }
    }

    /// At the end of a block: notes look again as they did before it.
    fn restore_look(&mut self, look: Look, items: &mut Vec<Item>) {
        if self.look != look {
            self.look = look.clone();
            items.push(Item::Cmd { cmd: Command::Look(look), span: Span::default() });
        }
    }

    fn music_seq_until_block(&mut self, end: End) -> Vec<Item> {
        let mut items = Vec::new();
        let close = match end {
            End::Char(c) => Some(c),
            _ => None,
        };
        // Manual beams `[ ]` nest inside a `[ … ]` body.
        let mut beams = 0;
        loop {
            self.skip_ws();
            if self.at_eof() || self.at_hash("include") || self.at_keyword("include") || self.at_block_word() {
                break;
            }
            match (close, self.peek()) {
                (Some(']'), Some('[')) => beams += 1,
                (Some(']'), Some(']')) if beams > 0 => beams -= 1,
                (Some(c), Some(p)) if c == p => break,
                _ => {}
            }
            let before = self.pos;
            self.music_item(&mut items);
            if self.pos == before {
                self.bump();
            }
        }
        items
    }

    /// Parse music items until `end`.
    fn music_seq(&mut self, end: End) -> Vec<Item> {
        let (scope, look) = (self.scope, self.look.clone());
        let (note_scope, told) = (self.note_scope, self.note_scopes);
        let mut items = self.music_seq_in(end);
        if self.note_scopes > told {
            items.push(Item::Cmd { cmd: Command::RuleScopeEnd(self.note_scopes - told), span: Span::default() });
        }
        (self.scope, self.note_scope, self.note_scopes) = (scope, note_scope, told);
        self.restore_look(look, &mut items);
        items
    }

    fn music_seq_in(&mut self, end: End) -> Vec<Item> {
        let start = self.pos;
        let mut items = Vec::new();
        // Inside `[ … ]` content, manual beams `[ ]` nest.
        let mut beams = 0;
        loop {
            self.skip_ws();
            if self.at_eof() {
                if let End::Char(c) = end {
                    let open = start.saturating_sub(1);
                    self.unclosed(open, open + 1, c, "bracket");
                }
                break;
            }
            if let End::Char(c) = end {
                if c == ']' && self.peek() == Some('[') {
                    beams += 1;
                } else if c == ']' && self.peek() == Some(']') && beams > 0 {
                    beams -= 1;
                } else if self.eat(c) {
                    break;
                }
            }
            if end == End::TopLevel {
                // Inside `#movement[ … ]`, the movement's `]` ends its
                // implicit music; manual beams `[ ]` nest as in a part.
                if self.in_movement {
                    if self.peek() == Some('[') {
                        beams += 1;
                    } else if self.peek() == Some(']') {
                        if beams == 0 {
                            break;
                        }
                        beams -= 1;
                    }
                }
                // Top-level implicit music stops at a top-level keyword.
                let r = self.rest();
                if r.starts_with("```") || self.at_structure().is_some() || self.at_rule().is_some() || ["part ", "title ", "composer ", "let ", "include ", "style ", "global ", "score ", "score{", "parts ", "parts{", "parts("].iter().any(|k| r.starts_with(k)) {
                    break;
                }
            }
            let before = self.pos;
            self.music_item(&mut items);
            if self.pos == before {
                self.bump();
            }
        }
        items
    }

    fn music_item(&mut self, items: &mut Vec<Item>) {
        let start = self.pos;
        let Some(c) = self.peek() else { return };
        if self.part_scope.is_none() && self.at_rule().is_none() {
            self.part_scope = Some(self.scope);
        }
        // Lines beside the music tell it themselves.
        if self.at_rule().is_none() && !SymbolKind::ALL.iter().any(|k| self.at_hash(k.line())) && !self.at_hash("dynamics") {
            self.tell_scope(items);
        }
        // Figures come before hairpins, which `<#>` looks like.
        if c == '<' && self.chord_symbols > 0 && matches!(self.symbol_line, None | Some(SymbolKind::Figures)) {
            if let Some(s) = self.bare_figures() {
                items.push(Item::ChordSymbol(s, self.sp(start)));
                return;
            }
        }
        if self.texted_dynamic(items, start) || self.bare_dynamic(items, start) {
            return;
        }
        // In a `#chords` line (or a variable it may use), a chord symbol needs
        // no quotes: `Cmaj7`, `Bb7(#11)/F`, `D|C`, `(G7)`, `N.C.`, `F ped`.
        if self.chord_symbols > 0 && self.drum_lines.is_none() {
            if let Some(s) = self.bare_symbol() {
                items.push(Item::ChordSymbol(s, self.sp(start)));
                return;
            }
        }
        match c {
            '^' | '_' | '-' if self.at_text_prefix() => self.placed_text(items),
            '`' if self.rest().starts_with("```") => {
                if let Some((text, _)) = self.typst_block(TypstKind::Text) {
                    let bar = Self::barline_before(items);
                    items.push(self.cmd(Command::Markup(Markup { text, markup: true, scope: self.scope, bar, ..Markup::default() }), start));
                }
                self.cmd_end = self.pos;
            }
            '^' | '_' | '-' | '+' if self.at_fingering() => self.attached_fingering(items, start),
            '-' => self.attached_mark(items, start),
            '|' | ':' => {
                if let Some(kind) = self.barline() {
                    items.push(Item::Bar { kind, span: self.sp(start) });
                    self.bar_end = self.pos;
                } else {
                    self.bump();
                    self.error(start, "unexpected `:`").code(E0002).help("repeat barlines are `|:`, `:|` and `:|:`");
                }
            }
            '<' => {
                self.bump();
                let mut pitches = Vec::new();
                self.chord_pitches(start, '>', &mut pitches);
                let dur = if pitches.iter().any(|p| p.is_tab()) { self.tab_duration() } else { self.duration() };
                let arts = self.articulations();
                items.push(Item::Chord { pitches, dur, arts, span: self.sp(start) });
            }
            '(' => {
                let postfix = self.attached_to_previous(start);
                self.bump();
                let span = self.sp(start);
                let id = self.span_id();
                items.push(Item::SlurStart { postfix, id, span });
            }
            ')' => {
                self.bump();
                let span = self.sp(start);
                let id = self.span_id();
                items.push(Item::SlurEnd { id, span });
            }
            '[' => {
                let postfix = self.attached_to_previous(start);
                self.bump();
                items.push(Item::BeamStart { postfix });
            }
            ']' => {
                self.bump();
                items.push(Item::BeamEnd);
            }
            '~' => {
                self.bump();
                items.push(Item::Tie { span: self.sp(start) });
            }
            '/' => {
                // A rhythm slash: `/` (to the next beat) or `/4`. (`//` and
                // `/*` start comments, and never reach here.)
                self.bump();
                let dur = if self.is_dur_digit(0) { self.duration() } else { None };
                let arts = self.articulations();
                items.push(Item::Slash { dur, arts, span: self.sp(start) });
            }
            '"' => {
                let s = self.string().unwrap_or_default();
                if self.chord_symbols > 0 {
                    items.push(Item::ChordSymbol(s, self.sp(start)));
                } else if matches!(self.spacer_line, Some(SpacerLine::Dynamics | SpacerLine::Global)) {
                    // Text on its own between spacers: here, after the spacer before.
                    if s.trim().is_empty() {
                        self.error(start, "empty text").code(E0203).help("write the text in the quotes, e.g. `\"attacca\"`");
                    } else {
                        let cmd = Command::Markup(Markup { text: s, scope: self.scope, ..Markup::default() });
                        items.push(Item::Unattached { cmd, span: self.sp(start) });
                    }
                } else {
                    let sp = self.sp(start);
                    self.error_at(sp, "a chord symbol goes in a `#chords[ … ]` line")
                        .code(E0117)
                        .label("a quoted string in music")
                        .help(format!("write the chord symbols on spacers beside the music: `#chords[ {s} s1 ]`"))
                        .note("text above or below a note is written `^\"…\"` or `_\"…\"`");
                }
            }
            '{' => {
                self.bump();
                self.error(start, "braces do not group music")
                    .code(E0005)
                    .help("a tuplet is `#tuplet(3)[ c8 d e ]`, and the voices of a staff `#voices[ e2 f ][ c2 d ]`");
                let inner = self.music_seq(End::Char('}'));
                items.extend(inner);
            }
            '#' if !self.at_hash("include") => self.hash(items),
            '\\' => {
                // The old LilyPond-style `\name`: point to the new spelling.
                self.bump();
                let name = self.ident();
                let target = if name.is_empty() {
                    match self.peek() {
                        Some(c @ ('<' | '>' | '!')) => {
                            self.bump();
                            c.to_string()
                        }
                        _ => String::new(),
                    }
                } else {
                    name
                };
                let bare = commands::lookup(&target).is_some_and(|(c, _)| (c.is_mark() || !c.takes_args() && c.body == commands::Body::None) && target != "f");
                let spelled = if bare { target.clone() } else { format!("#{target}") };
                let is_dynamic = DYNAMICS.contains(&target.as_str()) || matches!(target.as_str(), "<" | ">" | "!");
                let sp = self.g(start, start + 1);
                let (fix, how) = if is_dynamic {
                    ("-".to_string(), "attach the dynamic or hairpin to its note with `-`".to_string())
                } else if bare {
                    (" ".to_string(), format!("write `{spelled}` on its own"))
                } else {
                    ("#".to_string(), "write the command with `#`".to_string())
                };
                let mut e = self.error_in(start, start + 1, "commands are not written with `\\`").code(E0004).label("not a command prefix");
                if !target.is_empty() {
                    e = e.suggest(sp, fix, how);
                }
                e.note("commands are written with `#`, as in Typst: `#key(d, major)`, `#mark[A]`");
            }
            '0'..='9' if self.at_tab_note() => self.note(items, start),
            '0'..='9' if self.spacer_line.is_some() && self.at_bare_duration() => {
                // In a line of spacers a duration is a spacer: `2` is `s2`,
                // `1*4` is `s1*4`. Marks after it attach as they do to `s2`.
                let dur = self.duration();
                let count = self.spacer_count();
                items.push(Item::Skip { dur, count, span: self.sp(start) });
            }
            '*' if self.spacer_line.is_some() && self.is_dur_digit(1) => {
                // `*8` in a line of spacers: eight bars of spacer, as `S*8`.
                self.bump();
                let count = self.number().unwrap_or(1);
                items.push(Item::MeasureSkip { count, span: self.sp(start) });
            }
            '0'..='9' if self.at_bare_duration() => {
                // `a4 8`: the last note or chord again, as an eighth.
                let dur = self.duration();
                let arts = self.articulations();
                items.push(Item::Repeat { dur, arts, span: self.sp(start) });
            }
            '0'..='9' => {
                // Not music: the old tuplet shorthand `3{ … }` / `3[ … ]`.
                let num = self.number().unwrap_or(3);
                let den = if self.eat(':') || self.eat('/') { self.number() } else { None };
                let ratio = den.map_or(num.to_string(), |d| format!("{num}:{d}"));
                self.skip_ws();
                let close = match self.peek() {
                    Some('[') => ']',
                    Some('{') => '}',
                    _ => {
                        self.error(start, "a number is not music").code(E0002).help(format!("a tuplet is `#tuplet({ratio})[ c8 d e ]`"));
                        return;
                    }
                };
                self.bump();
                self.error(start, "a tuplet is a command").code(E0004).help(format!("write `#tuplet({ratio})[ … ]`"));
                let inner = self.music_seq(End::Char(close));
                let den = den.unwrap_or_else(|| default_tuplet_den(num));
                items.push(Item::Tuplet { num, den, unit: None, items: inner, span: self.sp(start) });
            }
            'r' | 's' | 'R' | 'S' if !self.next_is_word_char(1) || self.is_dur_digit(1) || self.peek_at(1) == Some('*') => {
                self.bump();
                match c {
                    'R' => {
                        let _ = self.duration();
                        let count = if self.eat('*') { self.number().unwrap_or(1) } else { 1 };
                        items.push(Item::MeasureRest { count, span: self.sp(start) });
                    }
                    'S' => {
                        // A full-bar spacer, as `R` is a full-bar rest.
                        let _ = self.duration();
                        let count = if self.eat('*') { self.number().unwrap_or(1) } else { 1 };
                        items.push(Item::MeasureSkip { count, span: self.sp(start) });
                    }
                    'r' => {
                        let dur = self.duration();
                        let arts = self.articulations();
                        items.push(Item::Rest { dur, arts, span: self.sp(start) });
                    }
                    _ => {
                        let dur = self.duration();
                        let count = self.spacer_count();
                        items.push(Item::Skip { dur, count, span: self.sp(start) });
                    }
                }
            }
            't' if self.at_keyword("tab") && self.rest()[3..].trim_start().starts_with('{') => {
                // The old `tab { 3v5 8 2v4 }`.
                self.error_in(start, start + 3, "a group of tab notes is a command").code(E0004).help("write `#tab[ 3v5 8 2v4 ]`");
                self.pos += 3;
                self.skip_ws();
                self.bump();
                let inner = self.music_seq(End::Char('}'));
                items.extend(inner);
            }
            '#' | 'i' if self.at_hash("include") || self.at_keyword("include") => {
                self.eat_include();
                if let Some(saved) = self.enter_include(start) {
                    let inner = self.music_seq(End::Eof);
                    self.leave_include(saved);
                    items.extend(inner);
                }
            }
            c if c.is_ascii_alphabetic() && self.at_tab_note() => self.note(items, start),
            c if c.is_ascii_alphabetic() => match self.pitch() {
                Some(mut pitch) => {
                    let dur = self.duration();
                    // `c4v5`: the string may also follow the duration.
                    if let Some(s) = self.string_suffix() {
                        pitch.string = Some(s);
                    }
                    let arts = self.articulations();
                    items.push(Item::Note { pitch, dur, arts, span: self.sp(start) });
                }
                None => {
                    let w = self.ident();
                    if w.is_empty() {
                        self.bump();
                    }
                    if self.drum_lines.is_some() {
                        self.error(start, format!("unknown drum name `{w}`")).code(E0002).label("not a drum of this staff").help("run `rastrum instruments drums` for the names");
                    } else {
                        let mut e = self.error(start, format!("unexpected `{w}`")).code(E0002).label("expected a note (a–g), a rest (r) or a command (#…)");
                        if let Some(c) = crate::commands::suggest(&w) {
                            e = e.help(format!("did you mean the command `#{c}`?"));
                        } else if w.starts_with(|c: char| matches!(c, 'A'..='G')) {
                            e = e.help(format!("notes are lowercase (`{}`); a chord symbol goes in a `#chords[ {w} s1 ]` line", w.to_lowercase()));
                        }
                        let _ = e;
                    }
                }
            },
            _ => {
                self.bump();
                self.error(start, format!("unexpected character `{c}`")).code(E0002);
            }
        }
    }

    /// A dynamic or hairpin attached to its note with `-`: `c4-p`, `c4-f`,
    /// `c4-mf<`, `c4-<`, `c4->`, `c4-!`, `c4-!pp`, `c4-!f>`, named with `@`:
    /// `c4-<@a`.
    /// Several may follow each other: `c4-f-<`.
    fn attached_mark(&mut self, items: &mut Vec<Item>, start: usize) {
        fn ends(s: &str) -> bool {
            s.is_empty() || s.starts_with(|c: char| c.is_whitespace() || "()[]|@#-~".contains(c)) || s.starts_with("//")
        }
        self.bump(); // '-'
        let r = self.rest();
        let word = r.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(r.len());
        // `c4-d`, `c4-u`: a down-bow or up-bow.
        let bowing = match &r[..word] {
            "d" => Some(Articulation::DownBow),
            "u" => Some(Articulation::UpBow),
            _ => None,
        };
        if let Some(a) = bowing {
            self.pos += word;
            if !ends(self.rest()) && !self.at_text_prefix() && !self.at_fingering() {
                let tok: String = self.rest().chars().take_while(|c| !c.is_whitespace()).collect();
                let here = self.pos;
                let what = self.src[start..here].to_string();
                let sp = self.g(here, here);
                self.error_in(here, here + tok.len(), format!("unexpected `{tok}` after `{what}`")).code(E0003).suggest(sp, " ", "separate them with a space");
            }
            items.push(self.cmd(Command::Articulation(a), start));
            self.cmd_end = self.pos;
            return;
        }
        let (end_hairpin, dynamic, hairpin, len) = match r.chars().next() {
            Some('!') => {
                let w = r[1..].find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(r.len() - 1);
                let d = &r[1..1 + w];
                if w == 0 {
                    (true, None, None, 1)
                } else if DYNAMICS.contains(&d) {
                    // `-!f>`: the next hairpin starts on the dynamic.
                    match r[1 + w..].chars().next() {
                        Some(c @ ('<' | '>')) => (true, Some(d.to_string()), Some(c == '<'), w + 2),
                        _ => (true, Some(d.to_string()), None, 1 + w),
                    }
                } else {
                    (false, None, None, 0)
                }
            }
            Some(c @ ('<' | '>')) => (false, None, Some(c == '<'), 1),
            Some(_) if word > 0 && DYNAMICS.contains(&&r[..word]) => {
                let d = r[..word].to_string();
                match r[word..].chars().next() {
                    Some(c @ ('<' | '>')) => (false, Some(d), Some(c == '<'), word + 1),
                    _ => (false, Some(d), None, word),
                }
            }
            _ => (false, None, None, 0),
        };
        if len == 0 {
            let tok: String = r.chars().take_while(|c| !c.is_whitespace()).collect();
            self.pos += tok.len();
            if let Some(n) = tok.strip_prefix('v').filter(|n| n.starts_with(|c: char| c.is_ascii_digit())) {
                self.error(start, format!("the string `v{n}` goes right after the note or its duration")).code(E0003).label("after a mark").help("e.g. `c4v3-1`, a C on string 3 with the first finger");
                return;
            }
            self.error(start, format!("expected a dynamic, a hairpin or a bowing after `-`, found `-{tok}`"))
                .code(E0010)
                .label("not a dynamic, hairpin or bowing")
                .help("e.g. `c4-p`, `c4-mf<`, `c4-!`, or `c4-d` / `c4-u` for a down-bow or up-bow");
            return;
        }
        self.pos += len;
        let id = self.span_id();
        // Text may follow on the same note: `c4-f^"dolce"`.
        if !ends(self.rest()) && !self.at_text_prefix() {
            let tok: String = self.rest().chars().take_while(|c| !c.is_whitespace()).collect();
            let here = self.pos;
            let what = self.src[start..here].to_string();
            let sp = self.g(here, here);
            self.error_in(here, here + tok.len(), format!("unexpected `{tok}` after `{what}`")).code(E0003).suggest(sp, " ", "separate them with a space");
        }
        if end_hairpin {
            items.push(self.cmd(Command::HairpinEnd(id.clone()), start));
        }
        if let Some(d) = dynamic {
            items.push(self.cmd(Command::Dynamic(d), start));
        }
        if let Some(cresc) = hairpin {
            items.push(self.cmd(if cresc { Command::HairpinCresc(id) } else { Command::HairpinDim(id) }, start));
        }
        self.cmd_end = self.pos;
    }

    /// The length of a text that touches a dynamic, `"più"` or `#[*più*]`, at
    /// the start of `r`.
    fn touching_text(r: &str) -> Option<usize> {
        let (mut depth, markup) = match r {
            _ if r.starts_with('"') => (0, false),
            _ if r.starts_with("#[") => (1, true),
            _ => return None,
        };
        let skip = 1 + markup as usize;
        let mut chars = r[skip..].char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '\\' => {
                    chars.next();
                }
                '"' if !markup => return Some(skip + i + 1),
                '[' if markup => depth += 1,
                ']' if markup => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(skip + i + 1);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The text at a [`Parser::touching_text`].
    fn read_touching_text(&mut self) -> Option<LineText> {
        let n = Self::touching_text(self.rest())?;
        let start = self.pos;
        let t = if self.peek() == Some('"') {
            LineText { text: self.string()?, markup: false }
        } else {
            self.pos += n;
            self.typst_markup(TypstKind::Text, start + 2, start + n - 1);
            LineText { text: self.src[start + 2..start + n - 1].to_string(), markup: true }
        };
        if t.text.trim().is_empty() {
            self.error(start, "empty text").code(E0203).help("write the text in the quotes, e.g. `c4-p\"dolce\"`");
            return None;
        }
        Some(t)
    }

    /// A dynamic that a text touches: `c4-"più"f`, `c4-p"dolce"`, with markup
    /// `c4-p#[*dolce*]`, and in a hairpin's shorthands `c4-p"dolce"<` and
    /// `c4-!"più"f`. In a line of dynamics it may stand on its own, `p"dolce"`.
    /// False if there is none.
    fn texted_dynamic(&mut self, items: &mut Vec<Item>, start: usize) -> bool {
        let line = self.spacer_line == Some(SpacerLine::Dynamics);
        let attached = self.peek() == Some('-');
        let r = self.rest();
        // Cheap to tell apart from every other word of the music.
        if !(attached || line && r.starts_with(['"', '#', '!']) || line && r.starts_with(|c: char| c.is_ascii_alphabetic())) {
            return false;
        }
        let mut at = attached as usize;
        let ends = r[at..].starts_with('!');
        at += ends as usize;
        let before = Self::touching_text(&r[at..]);
        at += before.unwrap_or(0);
        let word = r[at..].find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(r.len() - at);
        let after = Self::touching_text(&r[at + word..]);
        if before.is_none() && after.is_none() || !DYNAMICS.contains(&&r[at..at + word]) {
            return false;
        }
        let rest = &r[at + word + after.unwrap_or(0)..];
        let closed = |s: &str| s.is_empty() || s.starts_with(|c: char| c.is_whitespace() || "()[]|@#-~^_".contains(c)) || s.starts_with("//");
        if !closed(rest) && !(rest.starts_with(['<', '>']) && closed(&rest[1..])) {
            return false;
        }
        self.pos += attached as usize + ends as usize;
        let mut t = Tweak::default();
        if before.is_some() {
            t.texts.before = self.read_touching_text();
        }
        let d = self.src[self.pos..self.pos + word].to_string();
        self.pos += word;
        if after.is_some() {
            t.texts.after = self.read_touching_text();
        }
        let hairpin = self.peek().filter(|c| matches!(c, '<' | '>'));
        if hairpin.is_some() {
            self.bump();
        }
        let id = self.span_id();
        let span = self.sp(start);
        let item = |cmd: Command| if attached { Item::Cmd { cmd, span } } else { Item::Unattached { cmd, span } };
        if ends {
            items.push(item(Command::HairpinEnd(id.clone())));
        }
        if t != Tweak::default() {
            items.push(self.cmd(Command::TweakNext(Box::new(t)), start));
        }
        items.push(item(Command::Dynamic(d)));
        match hairpin {
            Some('<') => items.push(item(Command::HairpinCresc(id))),
            Some(_) => items.push(item(Command::HairpinDim(id))),
            None => {}
        }
        self.cmd_end = self.pos;
        true
    }

    /// `#dynamic(…)[p]`, `#dynamic(…)[<]`: a dynamic or hairpin with options.
    fn dynamic_command(&mut self, start: usize, items: &mut Vec<Item>) {
        let mut args = vec![];
        if self.eat('(') {
            self.arg_list(&mut args);
        }
        let open = self.pos;
        if !self.eat('[') {
            self.error(start, "`#dynamic` needs its dynamic or hairpin in brackets").code(E0008).help("e.g. `c4 #dynamic(parentheses: true)[p]` or `c4 #dynamic(dashed)[<]`");
            return;
        }
        let body = self.markup_block(open);
        let (mark, name) = body.trim().split_once('@').map_or((body.trim(), None), |(m, n)| (m.trim_end(), Some(n.trim().to_string())));
        let mark = mark.strip_prefix('-').unwrap_or(mark).to_string();
        let id = name.or_else(|| self.span_id());
        self.marked(&mark, id, args, start, open, items);
    }

    /// The dynamic or hairpin `mark` with options; `open` is where it is written.
    fn marked(&mut self, mark: &str, id: Option<String>, args: Vec<Arg>, start: usize, open: usize, items: &mut Vec<Item>) {
        let dynamic = DYNAMICS.contains(&mark);
        if !dynamic && !matches!(mark, "<" | ">") {
            let end = self.pos.max(open + 1);
            let two = mark.len() > 1 && mark.trim_matches(|c| matches!(c, '<' | '>' | '!')) != mark;
            let e = self.error_in(open, end, format!("`{mark}` is not a dynamic or hairpin")).code(E0010);
            let _ = if mark == "!" {
                e.help("the end of a hairpin has no options: write `-!` after its note")
            } else if two {
                e.help("give each mark its own options: `c4 #dynamic(…)[p] #dynamic(…)[<]`")
            } else {
                e.help("the brackets hold one dynamic, `[p]`, or hairpin, `[<]` or `[>]`")
            };
            return;
        }
        let entry = if dynamic { &commands::DYNAMIC_MARK } else { &commands::HAIRPIN_MARK };
        let mut call = Call { args, span_id: id, ..Call::default() };
        call.tweak = self.take_tweak(&mut call.args, entry);
        self.check_args("dynamic", &call, entry);
        if let Some(t) = call.tweak.take() {
            items.push(self.cmd(Command::TweakNext(t), start));
        }
        let cmd = match mark {
            "<" | ">" if !call.args.is_empty() => {
                let Some(spec) = self.hairpin_spec(&call) else { return };
                Command::Cresc { cresc: mark == "<", id: call.span_id, spec: Box::new(spec) }
            }
            "<" => Command::HairpinCresc(call.span_id),
            ">" => Command::HairpinDim(call.span_id),
            _ => Command::Dynamic(mark.to_string()),
        };
        items.push(self.cmd(cmd, start));
    }

    /// Options on the short form, `#p(…)` or `#<(…)`: an error that shows
    /// the long form, which is what is read. False if the parentheses are a
    /// slur's.
    fn options_on_short_dynamic(&mut self, name: &str, start: usize, items: &mut Vec<Item>) -> bool {
        let hairpin = matches!(name, "<" | ">" | "!");
        let entry = if hairpin { &commands::HAIRPIN_MARK } else { &commands::DYNAMIC_MARK };
        let inside = self.rest().strip_prefix('(').and_then(|r| r.split_once(')')).map(|r| r.0.to_string());
        // `#<(a)` named the hairpin once.
        let named = inside.filter(|n| hairpin && !n.is_empty() && n.chars().all(is_ident_char) && !HAIRPIN_STYLES.contains(&n.as_str()));
        if named.is_none() && !self.at_args(entry) {
            return false;
        }
        let open = self.pos;
        self.bump();
        let mut args = vec![];
        self.arg_list(&mut args);
        let whole = self.g(start, self.pos);
        if let Some(id) = named {
            self.error(start, format!("`#{name}` takes no options")).code(E0006).suggest(whole, format!("#{name}@{id}"), "a hairpin's name goes after `@`");
            items.push(self.cmd(match name {
                "<" => Command::HairpinCresc(Some(id)),
                ">" => Command::HairpinDim(Some(id)),
                _ => Command::HairpinEnd(Some(id)),
            }, start));
            return true;
        }
        let long = format!("#dynamic{}[{name}]", &self.src[open..self.pos]);
        self.error(start, format!("`#{name}` takes no options")).code(E0006).suggest(whole, long, "options go in the long form, `#dynamic`");
        let id = self.span_id();
        self.marked(name, id, args, start, start, items);
        true
    }

    /// Dynamics and hairpins written as words of their own (`p`, `fp<`, `<`,
    /// `!`): an error that shows the attached spelling, `c4-p`.
    fn bare_dynamic(&mut self, items: &mut Vec<Item>, start: usize) -> bool {
        fn ends(s: &str) -> bool {
            s.is_empty() || s.starts_with(|c: char| c.is_whitespace() || "()[]|@#".contains(c)) || s.starts_with("//")
        }
        let r = self.rest();
        let word = |s: &str| -> usize { s.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(s.len()) };
        // (dynamic, hairpin: Some(cresc?), ends a hairpin, length)
        let (dynamic, hairpin, end_hairpin, len): (Option<String>, Option<bool>, bool, usize) = match r.chars().next() {
            Some('!') => {
                let w = word(&r[1..]);
                let d = &r[1..1 + w];
                if w == 0 && ends(&r[1..]) {
                    (None, None, true, 1)
                } else if DYNAMICS.contains(&d) && ends(&r[1 + w..]) {
                    (Some(d.to_string()), None, true, 1 + w)
                } else if DYNAMICS.contains(&d) && r[1 + w..].starts_with(['<', '>']) && ends(&r[2 + w..]) {
                    (Some(d.to_string()), Some(r[1 + w..].starts_with('<')), true, w + 2)
                } else {
                    return false;
                }
            }
            // `<#accidental(dx: -1)[cs] e>`, a chord.
            Some('<') if starts_chord_part(&r[1..]) => return false,
            Some(c @ ('<' | '>')) if ends(&r[1..]) => (None, Some(c == '<'), false, 1),
            Some(c) if c.is_ascii_alphabetic() => {
                let w = word(r);
                let d = &r[..w];
                let in_line = self.spacer_line == Some(SpacerLine::Dynamics);
                if !DYNAMICS.contains(&d) || (d == "f" && !in_line) {
                    return self.bare_command(items, start);
                }
                let after = &r[w..];
                // `ff` among notes is F♭: fortissimo is `c4-ff`, or `ff` on its
                // own in a line of dynamics.
                if self.spacer_line.is_none() && self.drum_lines.is_none() && is_pitch_word(d) && !after.starts_with(['<', '>']) {
                    return false;
                }
                if after.starts_with(['<', '>']) && ends(&after[1..]) {
                    (Some(d.to_string()), Some(after.starts_with('<')), false, w + 1)
                } else if ends(after) && !after.starts_with('@') {
                    (Some(d.to_string()), None, false, w)
                } else {
                    return false;
                }
            }
            _ => return false,
        };
        self.pos += len;
        let id = self.span_id();
        if self.spacer_line == Some(SpacerLine::Dynamics) {
            // On its own in a dynamics line: here, after the spacer before.
            let span = self.sp(start);
            if end_hairpin {
                items.push(Item::Unattached { cmd: Command::HairpinEnd(id.clone()), span });
            }
            if let Some(d) = dynamic {
                items.push(Item::Unattached { cmd: Command::Dynamic(d), span });
            }
            if let Some(cresc) = hairpin {
                items.push(Item::Unattached { cmd: if cresc { Command::HairpinCresc(id) } else { Command::HairpinDim(id) }, span });
            }
            self.cmd_end = self.pos;
            return true;
        }
        let tok = self.src[start..self.pos].to_string();
        // Glue it to the note before, as the fix shows.
        let before = self.src[..start].trim_end_matches([' ', '\t']).len();
        let sp = self.g(before, start);
        let after_note = before > 0 && !self.src[..before].ends_with(['\n', '[', '(', '|']);
        let mut e = self.error(start, format!("`{tok}` is not attached to a note")).code(E0010).label("a dynamic or hairpin on its own");
        if after_note {
            e = e.suggest(sp, "-", "attach it to the note before with `-`");
        } else {
            e = e.help(format!("attach it to its note with `-`: `c4-{tok}`"));
        }
        let _ = e;
        if end_hairpin {
            items.push(self.cmd(Command::HairpinEnd(id.clone()), start));
        }
        if let Some(d) = dynamic {
            items.push(self.cmd(Command::Dynamic(d), start));
        }
        if let Some(cresc) = hairpin {
            items.push(self.cmd(if cresc { Command::HairpinCresc(id) } else { Command::HairpinDim(id) }, start));
        }
        self.cmd_end = self.pos;
        true
    }

    /// A command written without `#`, as symbols are in Typst's math mode:
    /// `fermata`, `mark`, `segno`. Only a command given no arguments and no
    /// content may drop the `#`; a word that is a note (`f`, `bf`) or, on a
    /// percussion staff, a drum name stays one.
    fn bare_command(&mut self, items: &mut Vec<Item>, start: usize) -> bool {
        let r = self.rest();
        let len = r.find(|c: char| !is_ident_char(c)).unwrap_or(r.len());
        // Most words are notes.
        if commands::lookup(&r[..len]).is_none() {
            if let Some(now) = commands::renamed(&r[..len]).filter(|n| n.starts_with("set ")) {
                let old = r[..len].to_string();
                self.pos += len;
                let sp = self.g(start, self.pos);
                self.error(start, format!("`{old}` is now `#{now}`")).code(E0006).label("the old name of the command").suggest(sp, format!("#{now}"), "the command was renamed");
                return true;
            }
            return false;
        }
        let name = r[..len].to_string();
        if STRUCTURE.contains(&name.as_str()) || HEADER_KEYS.contains(&name.as_str()) || is_pitch_word(&name) || (name == "tab" && r[len..].trim_start().starts_with('{')) {
            return false;
        }
        if let Some(lines) = self.drum_lines {
            if instruments::lookup_drum(&name, lines).is_some() {
                return false;
            }
        }
        let Some((entry, canonical)) = commands::lookup(&name) else { return false };
        if !entry.scope.in_music() {
            return false;
        }
        let touches = self.attached_to_previous(start);
        self.pos += len;
        let after = self.peek();
        // Only a command written with `#` has parentheses and brackets.
        let wants_args = self.at_args(entry) || (after == Some('[') && entry.body != commands::Body::None && !entry.is_mark() && articulation_named(entry.name()).is_none());
        if wants_args {
            let sp = self.g(start, start);
            self.error_in(start, start + name.len(), format!("`{name}` with {} needs its `#`", if after == Some('(') { "arguments" } else { "content" }))
                .code(E0004)
                .suggest(sp, "#", "write the command with `#`, as in Typst");
        } else if let Some(open @ ('(' | '[')) = after {
            let (what, to) = if open == '(' { ("parentheses", "to slur the notes in the parentheses") } else { ("brackets", "to beam the notes in the brackets") };
            let sp = self.g(self.pos, self.pos);
            let mut e = self
                .error_in(start, start + name.len() + 1, format!("`{name}` without `#` cannot have {what}"))
                .code(E0004)
                .suggest(sp, " ", format!("{to}, add a space"));
            if open == '[' && entry.body != commands::Body::None {
                e = e.help(format!("to put it on each note in the brackets, write `#{name}[ … ]`"));
            }
            drop(e);
        } else if touches {
            let sp = self.g(start, start);
            self.error_in(start, start + name.len(), format!("missing space before `{name}`")).code(E0003).suggest(sp, " ", "it is separate from the note: add a space");
        }
        let canonical = canonical.to_string();
        let mut call = if wants_args || (matches!(entry.name(), "cresc" | "dim" | "<" | ">" | "!" | "line" | "endline") && after == Some('@')) { self.call(entry) } else { Call::default() };
        if !self.adjusting_command(entry, &name, &mut call, start, items) {
            self.check_args(&name, &call, entry);
            if let Some(item) = self.build_command(&canonical, &name, call, start) {
                items.push(item);
            }
        }
        self.cmd_end = self.pos;
        true
    }

    /// A single tab note with its duration and articulations.
    fn note(&mut self, items: &mut Vec<Item>, start: usize) {
        if let Some(pitch) = self.tab_note() {
            let dur = self.tab_duration();
            let arts = self.articulations();
            items.push(Item::Note { pitch, dur, arts, span: self.sp(start) });
        }
    }

    /// Optional span name after a slur/hairpin token: `@name`.
    fn span_id(&mut self) -> Option<String> {
        if self.peek() == Some('@') {
            self.bump();
            let id = self.ident();
            if id.is_empty() {
                let p = self.pos;
                self.error(p.saturating_sub(1), "expected a name after `@`").code(E0002).help("name a slur or hairpin like `(@a` or `<@a`");
                return None;
            }
            Some(id)
        } else {
            None
        }
    }

    /// True when the character before `pos` ends a note token (no whitespace in between).
    fn attached_to_previous(&self, pos: usize) -> bool {
        match self.src[..pos].chars().last() {
            Some(c) => !c.is_whitespace() && !"({[|<\"".contains(c),
            None => false,
        }
    }

    /// A number standing for a note value on its own (`a4 8`, `a4 8.`): the
    /// last note again. Not the old tuplet shorthand (`3[ … ]`, `4{ … }`,
    /// `3:2[ … ]`), and not a number that is no note value (`3`), which stay
    /// errors.
    fn at_bare_duration(&self) -> bool {
        let r = self.rest();
        let digits = r.bytes().take_while(|c| c.is_ascii_digit()).count();
        let Ok(n) = r[..digits].parse::<u32>() else { return false };
        if Duration::denominator_to_log(n).is_none() {
            return false;
        }
        let after = r[digits..].trim_start_matches('.');
        match after.chars().next() {
            // `8:2[` or `8/3[` is a tuplet ratio; `8{` the old tuplet
            // shorthand. (`8[` is a repeat that starts a beam.)
            Some(':' | '/' | '{') => false,
            // `8c`: a number run into a word is not a duration.
            Some(c) if c.is_ascii_alphanumeric() => false,
            _ => true,
        }
    }

    /// `*n` after a spacer's duration: how many times it repeats (1 without).
    fn spacer_count(&mut self) -> u32 {
        if self.peek() == Some('*') && self.is_dur_digit(1) {
            self.bump();
            self.number().unwrap_or(1)
        } else {
            1
        }
    }

    fn next_is_word_char(&self, n: usize) -> bool {
        matches!(self.peek_at(n), Some(c) if c.is_ascii_alphabetic())
    }
    fn is_dur_digit(&self, n: usize) -> bool {
        matches!(self.peek_at(n), Some(c) if c.is_ascii_digit())
    }

    fn barline(&mut self) -> Option<BarType> {
        Some(if self.eat_str(":|:") || self.eat_str(":||:") {
            BarType::RepeatBoth
        } else if self.eat_str(":|.") || self.eat_str(":||") || self.eat_str(":|") {
            BarType::RepeatEnd
        } else if self.eat_str("|:") || self.eat_str(".|:") || self.eat_str("||:") {
            BarType::RepeatStart
        } else if self.eat_str("|.") {
            BarType::Final
        } else if self.eat_str("||") {
            BarType::Double
        } else if self.eat_str("|!") {
            BarType::Dashed
        } else if self.eat('|') {
            BarType::Single
        } else {
            return None;
        })
    }

    /// Parse a pitch (or, in percussion parts, a drum name).
    /// `~` on one pitch of a chord: `<c e~ g>4`, also after its fingering
    /// or notehead (`<c e-3~ g>`).
    /// The pitches of a chord, to its `>`, or those in the brackets of
    /// `<c #accidental(dx: -0.3)[ef] g>`, to the `]`. `open`: where it opened.
    fn chord_pitches(&mut self, open: usize, close: char, pitches: &mut Vec<PitchSpec>) {
        let mut last = None;
        loop {
            self.skip_ws();
            if self.eat(close) {
                return;
            }
            if self.at_eof() {
                return self.unclosed(open, self.pos.min(open + 1), close, if close == '>' { "chord" } else { "brackets" });
            }
            let ps = self.pos;
            if close == ']' && self.peek() == Some('>') {
                self.error_in(ps, ps + 1, "expected `]` before the end of the chord").code(E0001);
                return;
            }
            if self.at_chord_tie() {
                // Those after a pitch are read with it, below.
                self.chord_tie_command();
                self.error(ps, "`#tie` has no note before it to tie").code(E0002).help("in a chord it goes after the note it ties, as `~` does: `<c e #tie(dashed) g>2`");
                continue;
            }
            if self.peek() == Some('#') && self.next_is_word_char(1) {
                self.chord_part(last, pitches);
                last = None;
            } else if let Some(p) = self.pitch() {
                pitches.push(p);
                last = Some(ps);
            } else {
                self.bump();
                self.error(ps, "expected a pitch inside a chord").code(E0002).label("not a pitch").help("a chord holds pitches: `<c e g>4`");
                continue;
            }
            let Some(mut p) = pitches.pop() else { continue };
            // `<c e~ g>`: this pitch alone is tied to the next note.
            self.chord_note_tie(&mut p);
            // `<c-1 e-3 g-5>`: each pitch takes its own fingering.
            while self.at_fingering() {
                let fs = self.pos;
                if let Some(f) = self.fingering() {
                    p.fingering.push(f);
                } else {
                    self.pos = fs;
                    break;
                }
            }
            self.chord_note_tie(&mut p);
            pitches.push(p);
        }
    }

    /// `#notehead(diamond)[g']` or `#accidental(dx: -0.3)[ef]` inside a chord:
    /// the notes in the brackets with that head or accidental. `before`: where
    /// the pitch before it starts.
    fn chord_part(&mut self, before: Option<usize>, pitches: &mut Vec<PitchSpec>) {
        let start = self.pos;
        self.bump();
        let name = self.ident();
        let entry = match commands::lookup(&name) {
            Some((entry, _)) if matches!(entry.name(), "notehead" | "accidental") => entry,
            _ => {
                self.skip_call_syntax();
                self.error(start, format!("`#{name}` cannot go inside a chord")).code(E0002).help("adjust some of a chord's notes with `<c #notehead(color: red)[e] g>` or `<c #accidental(dx: -0.3)[ef] g>`, tie one with `<c e #tie(dashed) g>`, and adjust the whole chord with `#note(color: red)[<c e g>4]`");
                return;
            }
        };
        let (look, acc) = if entry.name() == "notehead" {
            (self.notehead_args(&name, start), None)
        } else {
            let mut call = Call::default();
            if self.eat('(') {
                self.arg_list(&mut call.args);
            }
            call.options = !call.args.is_empty();
            call.tweak = self.take_tweak(&mut call.args, entry);
            self.check_args(&name, &call, entry);
            if !call.options && self.peek() == Some('[') {
                self.needs_option(&name, start);
            }
            (None, call.tweak)
        };
        let open = self.pos;
        if !self.eat('[') {
            self.needs_content(entry, &name, start, before);
            return;
        }
        let first = pitches.len();
        self.chord_pitches(open, ']', pitches);
        for p in &mut pitches[first..] {
            if let Some(look) = &look {
                p.look = std::mem::take(&mut p.look).within(look);
            }
            p.acc = crate::tweak::nest(p.acc.take(), acc.as_deref());
        }
    }

    /// `#note` or `#note()[c4]`: nothing says how to adjust it.
    fn needs_option(&mut self, written: &str, start: usize) {
        self.error(start, format!("`#{written}` needs an option")).code(E0008).help(format!("e.g. `#{written}(color: red)[ … ]` or `#{written}(dy: -0.5)[ … ]`"));
    }

    /// `c4 #note(color: red)`: a part of a note is adjusted round the note,
    /// `#note(color: red)[c4]`. `before`: where the note before it starts, if
    /// that is what it was meant for.
    fn needs_content(&mut self, entry: &CommandDoc, written: &str, start: usize, before: Option<usize>) {
        let (eg, what) = match entry.name() {
            "rest" => ("[r4]", "rest"),
            "accidental" => ("[fs4]", "note"),
            "dots" => ("[c4.]", "note"),
            "flag" => ("[c8]", "note"),
            "beam" => ("[c8 d e f]", "notes"),
            _ => ("[c4]", "note"),
        };
        let call = self.src[start..self.pos].to_string();
        let args = if call.contains('(') { "(…)" } else { "" };
        let note = before.map(|b| (b, self.src[b..start].trim_end().to_string())).filter(|(_, n)| !n.contains(['(', ')', '[', ']', '{', '}', '|', '\n']));
        let fix = note.filter(|_| !args.is_empty()).map(|(b, n)| (self.g(b, self.pos), format!("{call}[{n}]")));
        let e = self.error(start, format!("`#{written}{args}` needs its {what} in brackets")).code(E0008).label(format!("which {what}?"));
        let _ = match fix {
            Some((sp, new)) => e.suggest(sp, new, format!("put the {what} in the brackets")),
            None => e.help(format!("write `#{written}(…){eg}`")),
        };
    }

    /// `~` or `#tie(…)` on one pitch of a chord: `<c e~ g>4`,
    /// `<c e #tie(dashed) g>4`, also after its fingering or notehead.
    fn chord_note_tie(&mut self, p: &mut PitchSpec) {
        let start = self.pos;
        if p.tie.is_none() && self.eat('~') {
            p.tie = Some(self.sp(start));
        }
        loop {
            let before = self.pos;
            self.skip_ws();
            if !self.at_chord_tie() {
                self.pos = before;
                return;
            }
            let start = self.pos;
            if start == before {
                let sp = self.g(start, start);
                self.error_in(start, start + "#tie".len(), "missing space before `#tie`").code(E0003).suggest(sp, " ", "add a space");
            }
            let tweak = self.chord_tie_command();
            p.tie = p.tie.or(Some(self.sp(start)));
            p.tie_tweak = crate::tweak::nest(p.tie_tweak.take(), tweak.as_deref());
        }
    }

    /// At `#tie`, as a word of its own.
    fn at_chord_tie(&self) -> bool {
        self.rest().strip_prefix("#tie").is_some_and(|r| !r.starts_with(is_ident_char))
    }

    /// Read `#tie` or `#tie(…)` inside a chord: its options.
    fn chord_tie_command(&mut self) -> Tw {
        self.bump();
        let name = self.ident();
        let (entry, _) = commands::lookup(&name)?;
        let mut call = Call::default();
        if self.eat('(') {
            self.arg_list(&mut call.args);
        }
        call.tweak = self.take_tweak(&mut call.args, entry);
        self.check_args(&name, &call, entry);
        call.tweak
    }

    fn pitch(&mut self) -> Option<PitchSpec> {
        let start = self.pos;
        if let Some(lines) = self.drum_lines {
            // Drum names are alphabetic words (plus '-').
            let mut end = self.pos;
            for (i, ch) in self.rest().char_indices() {
                if ch.is_ascii_alphabetic() || ch == '-' {
                    end = self.pos + i + ch.len_utf8();
                } else {
                    break;
                }
            }
            let mut word = self.src[self.pos..end].to_string();
            // `hh-p`: the drum, then a dynamic attached with `-`.
            while instruments::lookup_drum(&word, lines).is_none() {
                match word.rfind('-') {
                    Some(i) => {
                        word.truncate(i);
                        end = self.pos + i;
                    }
                    None => break,
                }
            }
            if instruments::lookup_drum(&word, lines).is_some() {
                self.pos = end;
                return Some(PitchSpec {
                    step: 0,
                    alter: None,
                    octave_marks: 0,
                    force_accidental: false,
                    cautionary: false,
                    drum: Some(word),
                    string: None,
                    tab: None,
                    fingering: vec![],
                    look: Default::default(),
                    acc: None,
                    tie: None,
                    tie_tweak: None,
                    span: self.sp(start),
                });
            }
        }
        if self.at_tab_note() {
            return self.tab_note();
        }
        let step = match self.peek()? {
            'c' => 0,
            'd' => 1,
            'e' => 2,
            'f' => 3,
            'g' => 4,
            'a' => 5,
            'b' => 6,
            _ => return None,
        };
        self.bump();
        // No accidental: the key signature decides. `n` writes a natural.
        let Some(alter) = self.accidental() else {
            // e.g. `cat` – not a pitch.
            self.pos = start;
            return None;
        };
        let mut force = false;
        let mut cautionary = false;
        loop {
            if self.eat('!') {
                force = true;
            } else if self.eat('?') {
                cautionary = true;
            } else {
                break;
            }
        }
        let mut octave_marks = 0i8;
        loop {
            if self.eat('\'') {
                octave_marks += 1;
            } else if self.eat(',') {
                octave_marks -= 1;
            } else {
                break;
            }
        }
        let string = self.string_suffix();
        Some(PitchSpec { step, alter, octave_marks, force_accidental: force, cautionary, drum: None, string, tab: None, fingering: vec![], look: Default::default(), acc: None, tie: None, tie_tweak: None, span: self.sp(start) })
    }

    /// The accidental after a note's letter: `s` or `#` for each sharp, `f` or
    /// `b` for each flat, `x` for a double sharp, or `n`. `None` when the
    /// letter starts another word (`cat`).
    fn accidental(&mut self) -> Option<Option<i8>> {
        let start = self.pos;
        let r = self.rest();
        let b = r.as_bytes();
        let mut end = 0;
        while let Some(&c) = b.get(end) {
            // `f##p`, `f#<`, `f#!@a`: a `#` followed by a letter, `<`, or `>`/`!` with a
            // name starts a command, not a sharp (`f#>` and `f#!` stay accidentals).
            let command = || matches!(b.get(end + 1), Some(c) if c.is_ascii_alphabetic() || *c == b'<') || matches!(b.get(end + 1), Some(b'>' | b'!')) && b.get(end + 2) == Some(&b'@');
            if !(matches!(c, b's' | b'f' | b'n' | b'b' | b'x') || c == b'#' && !command()) {
                break;
            }
            end += 1;
        }
        let digit = b.get(end).is_some_and(u8::is_ascii_digit);
        // `ebs4`: the `s` is no part of the flat but the old way to write a
        // string, see `string_suffix`.
        let string = digit && r[..end].strip_suffix('s').is_some_and(|a| !a.is_empty() && !a.ends_with('s') && crate::pitch::is_accidental(a));
        end -= string as usize;
        // `ebv4`: a string number follows.
        let string = string || r[end..].starts_with('v') && b.get(end + 1).is_some_and(u8::is_ascii_digit);
        if !string && r[end..].starts_with(char::is_alphabetic) {
            return None;
        }
        let written = &r[..end];
        if written.is_empty() {
            return Some(None);
        }
        if !crate::pitch::is_accidental(written) {
            return None;
        }
        let alter = crate::pitch::parse_alter(written);
        let sharp = written.starts_with(['s', '#', 'x']);
        self.pos += end;
        if alter.is_none() {
            let what = if sharp { "sharps" } else { "flats" };
            self.error_in(start - 1, start + end, format!("too many {what} on one note")).code(E0002).label("three at most");
            return Some(Some(if sharp { 1 } else { -1 } * crate::pitch::MAX_ALTER));
        }
        Some(alter)
    }

    /// A symbol written without quotes in a `#chords` or `#numerals` line, or
    /// in a variable that may be used in one, where notes win. (Figures have
    /// brackets of their own: [`Parser::bare_figures`].)
    fn bare_symbol(&mut self) -> Option<String> {
        match self.symbol_line {
            Some(SymbolKind::Chords) => self.bare_chord_symbol(),
            Some(SymbolKind::Numerals) => self.bare_numeral(),
            Some(SymbolKind::Figures) => None,
            None => self.bare_numeral().or_else(|| self.bare_chord_symbol()),
        }
    }

    /// A Roman numeral up to the next space, bar line or bracket: `V7`,
    /// `viio6/5`, `#iv`, `V7/V`, `(V7)`, with a key before it (`G: V7`) and a
    /// second reading after a `|` that touches both (`vi|G: ii`).
    fn bare_numeral(&mut self) -> Option<String> {
        use crate::numerals::{key_prefix, parse, starts};
        let r = self.rest();
        let sure = self.symbol_line.is_some();
        let mut at = 0;
        loop {
            // The key, alone or with the numeral after it.
            let key = key_prefix(&r[at..]).map(|(_, n)| at + n);
            let body = key.map_or(at, |k| k + r[k..].len() - r[k..].trim_start_matches([' ', '\t']).len());
            let open = r[body..].starts_with('(') as usize;
            if !starts(&r[body + open..]) {
                match key {
                    Some(k) if sure => {
                        at = k;
                        break;
                    }
                    _ => return None,
                }
            }
            let end = r[body..].find(|c: char| c.is_whitespace() || "|[]\"".contains(c)).map_or(r.len(), |i| body + i);
            let end = ["//", "/*"].iter().filter_map(|c| r[body..end].find(c)).min().map_or(end, |i| body + i);
            at = end;
            let more = r[at..].strip_prefix('|').is_some_and(|n| key_prefix(n).is_some() || starts(n.trim_start_matches('(')));
            if !more {
                break;
            }
            at += 1;
        }
        let text = r[..at].to_string();
        if parse(&text).is_none() {
            // In a variable, only what is surely a numeral.
            if !sure {
                return None;
            }
            let start = self.pos;
            self.error_in(start, start + at, format!("`{text}` is not a Roman numeral"))
                .code(E0117)
                .label("expected a numeral such as `V7`, `ii6/5` or `V7/V`")
                .help(format!("quote it to print it as it is: `\"{text}\"`"));
        } else if let Some(name) = r.strip_prefix('#').filter(|_| !sure) {
            // `#iv` may also use another variable.
            let end = name.find(|c: char| !is_ident_char(c)).unwrap_or(name.len());
            if self.vars.contains_key(&name[..end]) || commands::is_command(&name[..end]) {
                return None;
            }
        }
        self.pos += at;
        Some(text)
    }

    /// Figures in angle brackets, `<6 4>`: what is inside them.
    fn bare_figures(&mut self) -> Option<String> {
        let inside = self.rest().strip_prefix('<')?;
        let end = inside.find(['>', '\n'])?;
        let closed = inside[end..].starts_with('>');
        let text = inside[..end].trim().to_string();
        if self.symbol_line.is_none() {
            // `< 2 >` is two hairpins round a spacer.
            let spaced = inside[..end].len() != text.len();
            if !closed || spaced || !crate::figured_bass::unlike_notes(&text) {
                return None;
            }
        } else if !closed || crate::figured_bass::parse(&text).is_none() {
            let start = self.pos;
            self.error_in(start, start + end + 1 + closed as usize, "these are not figures")
                .code(E0117)
                .label("expected figures such as `<6>`, `<6 4>`, `<#>` or `<b7 _ 3>`")
                .help("text goes in quotes: `\"tasto solo\" 1`");
        }
        self.pos += 1 + end + closed as usize;
        Some(text)
    }

    /// A chord symbol written without quotes, read up to the next space, bar
    /// line or bracket: it starts with a capital note name (`C`, `Bb`), `N.C.`
    /// or `(` and one of those. A `|` between two chords (`D|C`) makes a
    /// polychord, and a word after a space joins the root when together they
    /// name a pedal, a bass note or a mode (`F ped`, `G bass`, `C dorian`,
    /// `C melodic minor`).
    fn bare_chord_symbol(&mut self) -> Option<String> {
        let r = self.rest();
        let root = |s: &str| s.starts_with(|c: char| matches!(c, 'A'..='G'));
        let no_chord = |s: &str| {
            ["N.C.", "N.C", "NC"].iter().any(|w| {
                s.strip_prefix(w).is_some_and(|t| t.is_empty() || t.starts_with(|c: char| c.is_whitespace() || "|])\"".contains(c)))
            })
        };
        let body = r.strip_prefix('(').unwrap_or(r);
        if !root(body) && !no_chord(body) {
            return None;
        }
        let mut depth = 0i32;
        let mut end = r.len();
        for (i, ch) in r.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' if depth == 0 => {
                    end = i;
                    break;
                }
                ')' => depth -= 1,
                '|' if root(&r[i + 1..]) => {}
                // `C7(b9, #11)`: a space inside parentheses that close on this line.
                ' ' | '\t' if depth > 0 && r[i..].find([')', '\n', ']', '[', '"']).is_some_and(|j| r.as_bytes()[i + j] == b')') => {}
                c if c.is_whitespace() || "|[]\"".contains(c) => {
                    end = i;
                    break;
                }
                _ => {}
            }
            if r[i..].starts_with("//") || r[i..].starts_with("/*") {
                end = i;
                break;
            }
        }
        let mut text = r[..end].to_string();
        let mut len = end;
        // `F ped`, `C melodic minor`: a word or two that complete the symbol.
        if !text.contains(['(', '|']) {
            let mut at = end;
            let mut joined = text.clone();
            for _ in 0..2 {
                let gap = r[at..].len() - r[at..].trim_start_matches([' ', '\t']).len();
                let w_start = at + gap;
                let w_len = r[w_start..].find(|c: char| !(c.is_ascii_alphabetic() || c == '.')).unwrap_or(r.len() - w_start);
                let word = &r[w_start..w_start + w_len];
                if gap == 0 || w_len < 2 || !word.starts_with(|c: char| c.is_ascii_lowercase()) {
                    break;
                }
                joined = format!("{joined} {word}");
                at = w_start + w_len;
                let kind = crate::chord_symbols::parse(&joined).map(|s| s.kind);
                if matches!(kind, Some(crate::chord_symbols::Kind::Pedal(_) | crate::chord_symbols::Kind::RootOnly(_) | crate::chord_symbols::Kind::Modal(..))) {
                    text = joined.clone();
                    len = at;
                }
            }
        }
        self.pos += len;
        Some(text)
    }

    /// At a tab note: digits or `x`, then `v` and the string's number (`2v4`,
    /// `xv5`), or the old `s`.
    fn at_tab_note(&self) -> bool {
        let r = self.rest().as_bytes();
        let mut i = 0;
        if r.first() == Some(&b'x') {
            i = 1;
        } else {
            while i < r.len() && r[i].is_ascii_digit() {
                i += 1;
            }
            if i == 0 {
                return false;
            }
        }
        matches!(r.get(i), Some(b'v' | b's')) && r.get(i + 1).is_some_and(|c| c.is_ascii_digit())
    }

    /// A tab note: `2v4` is fret 2 on string 4, `xv5` a dead note on string 5.
    fn tab_note(&mut self) -> Option<PitchSpec> {
        let start = self.pos;
        let fret = if self.eat('x') {
            None
        } else {
            let n = self.number()?;
            if n > 36 {
                self.error(start, format!("fret {n} is higher than any fingerboard")).code(E0201);
            }
            Some(n.min(36) as u8)
        };
        let string = self.string_suffix().unwrap_or(1);
        Some(PitchSpec {
            step: 0,
            alter: None,
            octave_marks: 0,
            force_accidental: false,
            cautionary: false,
            drum: None,
            string: Some(string),
            tab: Some(fret),
            fingering: vec![],
            look: Default::default(),
            acc: None,
            tie: None,
            tie_tweak: None,
            span: self.sp(start),
        })
    }

    /// `v5` after a note's pitch (`cv5`, `fsv5`) or its duration (`c4v5`), or
    /// after a fret (`2v5`): play it on string 5. It used to be `s5`, which
    /// reads as a sharp or a spacer now, so that is an error with a fix.
    fn string_suffix(&mut self) -> Option<u8> {
        if !matches!(self.peek(), Some('v' | 's')) || !self.is_dur_digit(1) {
            return None;
        }
        let start = self.pos;
        let old = self.peek() == Some('s');
        self.pos += 1;
        let ss = self.pos;
        let n = self.number().unwrap_or(1);
        if old {
            let sp = self.g(start, ss);
            self.error_in(start, self.pos, "a string number is written with `v`").code(E0002).label("the old `s`").suggest(sp, "v", format!("write `v{n}`"));
        }
        if n == 0 || n > 12 {
            self.error(ss, format!("there is no string {n}")).code(E0201).note("strings are numbered from 1, the highest");
        }
        Some(n.clamp(1, 12) as u8)
    }

    /// The duration of a tab note, as the next word (`2v4 8`, `2v4 8.`), or
    /// of a chord of tab notes, directly after it (`<2v4 0v3>8`). Only a
    /// number standing alone is a duration: `2v4 3v4` is two notes and
    /// `2v4 3{ … }` a note and a tuplet.
    fn tab_duration(&mut self) -> Option<Duration> {
        if self.is_dur_digit(0) {
            return self.duration();
        }
        let save = self.pos;
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.bump();
        }
        let digits = self.rest().bytes().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 {
            self.pos = save;
            return None;
        }
        let after = self.rest()[digits..].trim_start_matches('.').chars().next();
        match after {
            Some(c) if c.is_ascii_alphanumeric() || matches!(c, '{' | ':' | '/') => {
                self.pos = save;
                None
            }
            _ => self.duration(),
        }
    }

    fn duration(&mut self) -> Option<Duration> {
        let start = self.pos;
        let n = self.number()?;
        let Some(log) = Duration::denominator_to_log(n) else {
            self.error(start, format!("invalid duration `{n}`")).code(E0009).label("not a note value").help("durations are 1, 2, 4, 8, 16, 32, 64, 128, or 0 for a breve");
            return None;
        };
        let mut dots = 0;
        while self.eat('.') {
            dots += 1;
        }
        Some(Duration { log, dots })
    }

    fn articulations(&mut self) -> Vec<Articulation> {
        let mut v = Vec::new();
        loop {
            if matches!(self.peek(), Some('^' | '_')) && (self.at_text_prefix() || self.at_fingering()) {
                // `c4^"dolce"`, `c4^3`: text or a fingering attached to the note; `music_item` reads it.
                break;
            }
            let a = match self.peek() {
                Some('*') => Articulation::Staccato,
                Some('_') => Articulation::Tenuto,
                Some('^') => Articulation::Marcato,
                Some('>') => Articulation::Accent,
                _ => break,
            };
            self.bump();
            v.push(a);
        }
        v
    }

    // ── commands: `#name`, `#name(args)`, `#name[content]`, `#name(args)[content]` ──

    /// After `#` at the start of a token: a command, a variable or a hairpin shorthand.
    fn hash(&mut self, items: &mut Vec<Item>) {
        self.hash_in(items, false)
    }

    /// A command at the top level of a file (it applies to every part).
    fn hash_top_level(&mut self, items: &mut Vec<Item>) {
        self.hash_in(items, true)
    }

    fn hash_in(&mut self, items: &mut Vec<Item>, top_level: bool) {
        let start = self.pos;
        let touches_before = !top_level && self.attached_to_previous(start);
        let after_cmd = self.cmd_end == start;
        let n = items.len();
        self.hash_call(items, top_level);
        if top_level || self.pos <= start {
            return;
        }
        // A text may touch the barline it is attached to: `:|#markup[_Fine_]`.
        let on_bar = Self::attach_to_barline(items, n) && self.bar_end == start;
        if on_bar {
            self.bar_end = self.pos;
        }
        let touches_before = touches_before && !on_bar;
        let cmd = self.src[start..self.pos].to_string();
        if touches_before {
            // The token the command is glued to, e.g. `c4` in `c4#p`.
            let tok_start = self.src[..start]
                .char_indices()
                .rev()
                .find(|&(_, c)| c.is_whitespace() || "({[|\"".contains(c))
                .map_or(0, |(i, c)| i + c.len_utf8());
            let tok = &self.src[tok_start..start];
            // For `c4 #p#<`, show only the command before: `#p #<`.
            let tok = if after_cmd { tok.rsplit_once(' ').map_or(tok, |(_, t)| t) } else { tok };
            let sharp = matches!((tok.chars().last(), cmd.chars().nth(1)), (Some('a'..='g'), Some(c)) if c.is_ascii_alphabetic() || c == '<');
            let tok = tok.to_string();
            let sp = self.g(start, start);
            let msg = if after_cmd { format!("missing space between two commands, `{tok}` and `{cmd}`") } else { format!("missing space between `{tok}` and `{cmd}`") };
            let mut e = self.error(start, msg).code(E0003).suggest(sp, " ", "add a space");
            if sharp {
                e = e.help(format!("for a sharp, write `s` or `#` right after the note and then a space: `{tok}s {cmd}`"));
            }
            let _ = e;
        }
        if matches!(self.peek(), Some('a'..='g' | 'r' | 'R' | 's' | '<')) {
            let next: String = self.rest().chars().take_while(|c| !c.is_whitespace()).collect();
            let here = self.pos;
            let sp = self.g(here, here);
            self.error_in(here, here + next.len(), format!("missing space between `{cmd}` and `{next}`")).code(E0003).suggest(sp, " ", "add a space");
        }
        self.glued_opener(&cmd);
        self.cmd_end = self.pos;
    }

    fn hash_call(&mut self, items: &mut Vec<Item>, top_level: bool) {
        let start = self.pos;
        self.bump(); // '#'
        let name = match self.peek() {
            Some(c @ ('<' | '>' | '!')) => {
                self.bump();
                c.to_string()
            }
            _ => self.ident(),
        };
        if name.is_empty() {
            self.error(start, "expected a command or variable name after `#`")
                .code(E0002)
                .help("e.g. `#fermata`, `#mark[A]`, `#motif`")
                .note("a sharp is written right after its note, with no space: `fs` or `f#`");
            return;
        }
        if !top_level && name == "dynamic" {
            self.dynamic_command(start, items);
            return;
        }
        if !top_level && self.peek() == Some('(') && (DYNAMICS.contains(&name.as_str()) || matches!(name.as_str(), "<" | ">" | "!")) && self.options_on_short_dynamic(&name, start, items) {
            return;
        }
        if !top_level && self.dynamic_hairpin(&name, start, items) {
            return;
        }
        if let Some(kind) = SymbolKind::from_single(&name).filter(|_| !top_level) {
            let Some((entry, _)) = commands::lookup(&name) else { return };
            // A numeral or figures may also stand on a note.
            let here = match self.symbol_line {
                Some(line) => line == kind,
                None if kind == SymbolKind::Chords => self.chord_symbols > 0,
                None => self.spacer_line != Some(SpacerLine::Global),
            };
            if !here {
                self.skip_call_syntax();
                self.misplaced(&name, start);
                return;
            }
            let mut call = self.call(entry);
            self.check_args(&name, &call, entry);
            match call.body {
                Some(Content::Text(t)) if !t.trim().is_empty() => {
                    if let Some(t) = call.tweak.take() {
                        items.push(self.cmd(Command::TweakNext(t), start));
                    }
                    items.push(Item::Symbol { kind, text: t.trim().trim_matches('"').to_string(), span: self.sp(start) });
                }
                _ => {
                    self.error(start, format!("`#{name}` needs the symbol in brackets")).code(E0008).help(format!("e.g. `{}`", kind.single_example()));
                }
            }
            return;
        }
        if name == "voices" && !top_level {
            if let Some(v) = self.voices(start) {
                items.push(v);
            }
            return;
        }
        if name == "ossia" && !top_level {
            if let Some(v) = self.ossia(start) {
                items.push(v);
            }
            return;
        }
        if name == "divisi" && !top_level {
            if let Some(v) = self.divisi(start) {
                items.push(v);
            }
            return;
        }
        if let Some(kind) = SymbolKind::from_line(&name).filter(|_| !top_level) {
            // Inline: a line of symbols from this point in the music.
            if let Some(line) = self.symbol_line(kind, start) {
                items.push(line);
            }
            return;
        }
        if name == "dynamics" && !top_level {
            // Inline: a dynamics line from this point in the music.
            if let Some(line) = self.dynamics_line(start) {
                items.push(line);
            }
            return;
        }
        if name == "set" && !top_level && self.at_old_instrument_change() {
            self.skip_inline_ws();
            self.ident();
            self.old_instrument_change(start, items);
            return;
        }
        if matches!(name.as_str(), "set" | "show") && !top_level {
            self.rule_in_music(&name, start, items);
            return;
        }
        if STRUCTURE.contains(&name.as_str()) || HEADER_KEYS.contains(&name.as_str()) {
            if name == "instrument" && self.peek() == Some('(') {
                self.old_instrument_change(start, items);
                return;
            }
            self.skip_call_syntax();
            if matches!(name.as_str(), "lyric" | "chord-symbol") {
                self.misplaced(&name, start);
                return;
            }
            let place = match name.as_str() {
                "voice" => "nowhere now: write the voices together, `#voices[ e2 f ][ c2 d ]`",
                "staff" | "lyrics" => "directly inside a `#part[ … ]` (lyrics may also go in a `#staff[ … ]`)",
                _ if HEADER_KEYS.contains(&name.as_str()) => "nowhere now: header fields are set with `#set info(…)` at the top level of a file or movement",
                "score" | "parts" => "nowhere now: settings for one output are set with `#set score(…)` and `#set part(…)` at the top level of a file or movement",
                "style" => "nowhere now: settings are set rules, `#set beams(thickness: 0.6)`, at the top level of a file or movement",
                _ => "at the top level of a file or movement, not in music",
            };
            self.error(start, format!("`#{name}` cannot go in music")).code(E0007).help(format!("it goes {place}"));
            return;
        }
        if let Some(body) = self.vars.get(&name) {
            items.extend(body.clone());
            return;
        }
        if let Some(p) = self.presets.get(&name).cloned() {
            let Some((entry, canonical)) = commands::lookup(&p.command) else { return };
            let mut call = self.call(entry);
            call.preset = Some(p.clone());
            let tweak = match (call.tweak.take(), &p.tweak) {
                (Some(own), Some(t)) => Some(Box::new(own.within(t))),
                (own, t) => own.or_else(|| t.clone()),
            };
            if let Some(t) = tweak {
                items.push(self.cmd(Command::TweakNext(t), start));
            }
            self.place_command(entry, canonical, &name, call, start, items);
            return;
        }
        if matches!(name.as_str(), "textbelow" | "above" | "below" | "expr") {
            let mut call = Call::default();
            if self.peek() == Some('(') {
                self.bump();
                self.arg_list(&mut call.args);
            }
            let text = if self.peek() == Some('[') {
                let open = self.pos;
                self.bump();
                self.markup_block(open)
            } else {
                call.positional(0).map(|a| a.text.clone()).unwrap_or_else(|| "pizz.".into())
            };
            let p = if name == "above" { '^' } else { '_' };
            let side = if p == '^' { "above" } else { "below" };
            self.error(start, format!("there is no `#{name}`")).code(E0004).help(format!("text goes {side} with `{p}\"{text}\"`, or `#markup(placement: {side})[{text}]`"));
            return;
        }
        let Some((entry, canonical)) = commands::lookup(&name) else {
            self.skip_call_syntax();
            if let Some(now) = commands::renamed(&name) {
                let sp = self.g(start + 1, start + 1 + name.len());
                self.error_in(start, start + 1 + name.len(), format!("`#{name}` is now `#{now}`")).code(E0006).label("the old name of the command").suggest(sp, now, "the command was renamed");
                return;
            }
            let mut known: Vec<String> = self.vars.keys().chain(self.presets.keys()).cloned().collect();
            known.sort();
            let near_var = closest(&name, &known).map(str::to_string);
            let suggestion = near_var.clone().or_else(|| crate::commands::suggest(&name).map(str::to_string));
            let sp = self.g(start + 1, start + 1 + name.len());
            let mut e = self.error_in(start, start + 1 + name.len(), format!("unknown command or variable `#{name}`")).code(E0006).label("not a command or variable");
            if let Some(c) = suggestion {
                let what = if near_var.is_some() { "a variable" } else { "a command" };
                e = e.suggest(sp, c, format!("{what} with a similar name exists"));
            }
            if !known.is_empty() {
                e = e.note(format!("variables defined so far: {}", known.join(", ")));
            }
            let _ = e.help(format!("define variables with `#let {name} = [ … ]` before using them"));
            return;
        };
        if !top_level && !entry.scope.in_music() {
            self.skip_call_syntax();
            self.error(start, format!("`#{name}` only works at the top level")).code(E0007).help("put it at the top level of a file, outside any part");
            return;
        }
        let canonical = canonical.to_string();
        if canonical == "notehead" {
            self.notehead_command(entry, &name, start, items);
            return;
        }
        let mut call = self.call(entry);
        if self.adjusting_command(entry, &name, &mut call, start, items) {
            return;
        }
        // The adjustment goes right before what it adjusts.
        let n = items.len();
        if let Some(t) = call.tweak.take() {
            items.push(self.cmd(Command::TweakNext(t), start));
        }
        let told = items.len();
        self.place_command(entry, &canonical, &name, call, start, items);
        if items.len() == told {
            items.truncate(n);
        }
    }

    /// `#lyric`, `#chord-symbol` and the like outside their line.
    fn misplaced(&mut self, name: &str, start: usize) {
        let (line, eg) = match name {
            "lyric" => ("lyrics", "#lyrics[ #lyric(color: red)[Glo-] ri- a ]"),
            "numeral" => ("numerals", "#numerals[ I 2 #numeral(color: red)[V7] 2 ]"),
            "figures" => ("figured-bass", "#figured-bass[ <6>2 #figures(color: red)[6 4] 2 ]"),
            _ => ("chords", "#chords[ #chord-symbol(color: red)[C7] s1 ]"),
        };
        self.error(start, format!("`#{name}` goes in a `#{line}[ … ]` line")).code(E0007).help(format!("e.g. `{eg}`"));
    }

    /// Commands that adjust what the shorthands write (`#note(…)`,
    /// `#stem(length: 5)`, `#slur(…)[ … ]`), and marks written round music
    /// (`#accent[ c4 d ]`: on each note). False if `entry` is none of them.
    fn adjusting_command(&mut self, entry: &CommandDoc, written: &str, call: &mut Call, start: usize, items: &mut Vec<Item>) -> bool {
        let name = entry.name();
        let what = match name {
            "note" => Adjusted::Note,
            "rest" => Adjusted::Rest,
            "accidental" => Adjusted::Accidental,
            "dots" => Adjusted::Dots,
            "flag" => Adjusted::Flag,
            "stem" => {
                if let Some(a) = call.get(0, "direction").filter(|a| matches!(a.text.trim(), "up" | "down" | "auto")).cloned() {
                    self.old_stem_direction(&a, call, start);
                    return true;
                }
                Adjusted::Stem
            }
            "beam" if call.body.is_none() => {
                self.check_args(written, call, entry);
                self.needs_content(entry, written, start, None);
                return true;
            }
            "slur" | "beam" | "tie" => {
                self.check_args(written, call, entry);
                if let Some(t) = call.tweak.take() {
                    items.push(self.cmd(Command::TweakNext(t), start));
                }
                let span = self.sp(start);
                let body = match call.body.take() {
                    Some(Content::Music(m)) => Some(m),
                    _ => None,
                };
                match (name, body) {
                    ("tie", _) => items.push(Item::Tie { span }),
                    ("beam", body) => {
                        items.push(Item::BeamStart { postfix: false });
                        items.extend(body.unwrap_or_default());
                        items.push(Item::BeamEnd);
                    }
                    (_, Some(music)) => {
                        self.line_count += 1;
                        let id = Some(format!("\u{0}{}", self.line_count));
                        items.push(Item::SlurStart { postfix: false, id: id.clone(), span });
                        items.extend(music);
                        items.push(Item::SlurEnd { id, span });
                    }
                    (_, None) => items.push(Item::SlurStart { postfix: true, id: call.span_id.take(), span }),
                }
                return true;
            }
            _ if articulation_named(name).is_some() && matches!(call.body, Some(Content::Music(_))) => {
                self.check_args(written, call, entry);
                let Some(Content::Music(music)) = call.body.take() else { return true };
                let mut mark = vec![];
                if let Some(t) = call.tweak.take() {
                    mark.push(self.cmd(Command::TweakNext(t), start));
                }
                mark.extend(self.build_command(name, written, std::mem::take(call), start));
                let rests = matches!(name, "fermata" | "breath" | "caesura");
                items.extend(on_each(music, true, rests, false, &mark));
                return true;
            }
            _ => return false,
        };
        self.check_args(written, call, entry);
        let tweak = call.tweak.take().unwrap_or_default();
        let Some(Content::Music(music)) = call.body.take() else {
            let before = self.note_before(items, start, what);
            self.needs_content(entry, written, start, before);
            return true;
        };
        if !call.options {
            self.needs_option(written, start);
        }
        let (notes, rests) = (what != Adjusted::Rest, matches!(what, Adjusted::Rest | Adjusted::Dots));
        self.check_adjusts(written, &music, notes, rests, start);
        let cmd = self.cmd(Command::Adjust { what, tweak }, start);
        items.extend(on_each(music, notes, rests, true, std::slice::from_ref(&cmd)));
        true
    }

    /// `#stem(up)` and `#stem(up)[ … ]`, as the direction was written up to
    /// Rastrum 0.2: an error with what to write now.
    fn old_stem_direction(&mut self, a: &Arg, call: &Call, start: usize) {
        let dir = a.text.trim();
        // The call without its direction: `#stem(length: 5)[c4]`.
        let mut before = self.src[start..a.start].trim_end();
        if a.name.is_some() {
            before = before.trim_end_matches(':').trim_end().trim_end_matches("direction").trim_end();
        }
        let mut after = self.src[a.end..self.pos].trim_start();
        match before.strip_suffix(',') {
            Some(b) => before = b,
            None => after = after.strip_prefix(',').unwrap_or(after).trim_start(),
        }
        let alone = before.ends_with('(') && after.starts_with(')');
        let (new, what) = match (&call.body, alone) {
            (None, true) => (format!("#set note(stem: {dir}){}", &after[1..]), "a set rule gives the direction from here on"),
            (Some(_), true) => (format!("#note(stem: {dir}){}", &after[1..]), "the direction is an option of the note"),
            (Some(_), false) => (format!("#note(stem: {dir})[{before}{after}]"), "the direction is an option of the note"),
            (None, false) => {
                self.error(start, "a stem's direction is an option of the note now").code(E0006).help(format!("write `#note(stem: {dir})[c4]`, or `#set note(stem: {dir})` from here on"));
                return;
            }
        };
        let whole = self.g(start, self.pos);
        self.error(start, "a stem's direction is an option of the note now").code(E0006).label("the old way to write it").suggest(whole, new, what);
    }

    /// Where the note (or rest) that a command at `start` follows starts, if
    /// it is one `what` can adjust.
    fn note_before(&self, items: &[Item], start: usize, what: Adjusted) -> Option<usize> {
        let last = items.iter().rfind(|i| !matches!(i, Item::Cmd { .. }))?;
        let span = match last {
            Item::Note { span, .. } | Item::Chord { span, .. } if what != Adjusted::Rest => span,
            Item::Rest { span, .. } if matches!(what, Adjusted::Rest | Adjusted::Dots) => span,
            _ => return None,
        };
        // In this file, and not in a variable.
        let at = span.start.checked_sub(self.g(0, 0).start)?;
        (at < start && self.src.is_char_boundary(at)).then_some(at)
    }

    /// Warn if nothing in the brackets of `#rest(…)[ … ]` can be adjusted.
    fn check_adjusts(&mut self, written: &str, music: &[Item], notes: bool, rests: bool, start: usize) {
        if !any_marked(music, notes, rests) {
            let what = match (notes, rests) {
                (true, true) => "note or rest",
                (true, _) => "note",
                _ => "rest",
            };
            self.warn(self.sp(start), format!("there is no {what} in the brackets of `#{written}`")).code(W0006).label("nothing to adjust here");
        }
    }

    /// The items of a call that is none of the special forms above.
    fn place_command(&mut self, entry: &CommandDoc, canonical: &str, name: &str, mut call: Call, start: usize, items: &mut Vec<Item>) {
        if canonical == "tab" {
            if let Some(Content::Music(group)) = call.body.take() {
                // `#tab[3v5 8 2v4]`: a group of tab notes.
                if !call.args.is_empty() {
                    self.error(start, "`#tab` takes settings or tab notes, not both").code(E0008).help("write settings as `#tab(show: tab)` and a group of tab notes as `#tab[3v5 2v4]`");
                }
                items.extend(group);
                return;
            }
        }
        if canonical == "count" {
            self.check_args(name, &call, entry);
            self.count_command(name, call, start, items);
            return;
        }
        if let Some(role) = ["vibrato", "palm-mute", "let-ring"].into_iter().find(|r| *r == canonical) {
            if let Some(Content::Music(music)) = call.body.take() {
                // `#palm-mute[ … ]`: a line over the music.
                self.check_args(name, &call, entry);
                let label = if role == "vibrato" { self.vibrato_width(&call).unwrap_or_default() } else { String::new() };
                items.push(self.cmd(Command::LineStart { role, label, scope: self.scope }, start));
                items.extend(music);
                items.push(self.cmd(Command::LineEnd { role }, start));
                return;
            }
        }
        if matches!(canonical, "sul" | "barre") {
            self.check_args(name, &call, entry);
            self.line_command(canonical, name, call, start, items);
            return;
        }
        if canonical == "line" {
            if let Some(Content::Music(music)) = call.body.take() {
                // `#line(…)[ … ]`: from the first note of the music to its last.
                self.check_args(name, &call, entry);
                let Some(spec) = self.line_spec(&call) else { return };
                if call.span_id.is_some() || call.named("id").is_some() {
                    self.error(start, "a line over bracketed music needs no name").code(E0008).help("it ends with its music; name a line that starts and ends at notes: `c4 #line@a d e #endline@a`");
                }
                self.line_count += 1;
                let id = Some(format!("\u{0}{}", self.line_count));
                items.push(self.cmd(Command::LineOpen { id: id.clone(), spec, here: true }, start));
                items.extend(music);
                items.push(self.cmd(Command::LineClose(id), start));
                return;
            }
        }
        self.check_args(name, &call, entry);
        if let Some(item) = self.build_command(canonical, name, call, start) {
            items.push(item);
        }
    }

    /// After `#notehead` (or `#head`): its arguments, as a head's look.
    /// `None` after an error.
    fn notehead_args(&mut self, written: &str, start: usize) -> Option<HeadLook> {
        let entry = commands::lookup("notehead").map(|(c, _)| c)?;
        let mut args = vec![];
        if self.peek() == Some('(') {
            self.bump();
            self.arg_list(&mut args);
        }
        let written_without = args.is_empty();
        let tweak = self.take_tweak(&mut args, entry);
        let call = Call { args, ..Call::default() };
        self.check_args(written, &call, entry);
        let mut look = HeadLook { tweak, ..HeadLook::default() };
        if let Some(a) = call.get(0, "shape").cloned() {
            look.shape = Some(self.look_value("noteheads.shape", &a)?);
        }
        if let Some(a) = call.named("color").cloned() {
            look.color = Some(self.look_value("noteheads.color", &a)?);
        }
        if written_without {
            self.error(start, format!("`#{written}` needs a shape, a colour or another option")).code(E0008).help("e.g. `#notehead(x)[c4]`, `#notehead(diamond, color: red)[c4]` or `#notehead(color: blue)[ c4 d ]`");
            return None;
        }
        Some(look)
    }

    /// `#notehead(x)[ … ]`: the heads of the notes in the brackets.
    fn notehead_command(&mut self, entry: &CommandDoc, written: &str, start: usize, items: &mut Vec<Item>) {
        let head = self.notehead_args(written, start);
        if !self.eat('[') {
            // Without options that has been said.
            if head.is_some() {
                let before = self.note_before(items, start, Adjusted::Note);
                self.needs_content(entry, written, start, before);
            }
            return;
        }
        let outer = self.look.clone();
        let mut music = self.music_seq(End::Char(']'));
        if let Some(head) = head {
            self.check_adjusts(written, &music, true, false, start);
            music = on_each(music, true, false, true, &[self.cmd(Command::Notehead(head), start)]);
        }
        items.extend(music);
        self.restore_look(outer, items);
    }

    /// The value of a look setting (`noteheads.shape`, a colour), checked.
    pub(super) fn look_value(&mut self, key: &str, a: &Arg) -> Option<String> {
        let v = a.text.trim();
        let (ok, expected): (bool, String) = match key {
            "noteheads.shape" => (crate::noteheads::shape_name(v).is_some(), format!("a notehead shape: {}", crate::noteheads::SHAPES.iter().map(|(n, _)| format!("`{n}`")).collect::<Vec<_>>().join(", "))),
            "noteheads.shape-notes" => (crate::noteheads::system_name(v).is_some(), "`none`, `four`, `aikin`, `funk` or `walker`".into()),
            "noteheads.names" => (crate::noteheads::names_name(v).is_some(), "`none`, `letters`, `german`, `solfege` or `fixed-do`".into()),
            "notes.stem" => (matches!(v, "up" | "down" | "auto"), "`up`, `down` or `auto`".into()),
            "fingering.kind" => (v == "auto" || crate::fingering::Kind::named(v).is_some(), {
                let kinds = crate::style::CHOICES.iter().find(|(k, _)| *k == key).map_or(&[][..], |c| c.1);
                kinds.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ")
            }),
            _ => (crate::color::is_unset(v) || crate::color::parse(v).is_some(), crate::color::EXPECTED.into()),
        };
        if !ok {
            self.arg_error(a, format!("`{v}` is not a value of `{key}`")).help(format!("expected {expected}"));
            return None;
        }
        Some(v.to_string())
    }

    /// `#count(4, from: 2)[ … ]`: the bracketed music between the start and
    /// the end of a count of its bars.
    fn count_command(&mut self, written: &str, mut call: Call, start: usize, items: &mut Vec<Item>) {
        let number = |p: &mut Self, a: Option<Arg>, min: u32| -> Option<u32> {
            let a = a?;
            match a.text.parse::<u32>() {
                Ok(n) if n >= min => Some(n),
                _ => {
                    p.arg_error(&a, format!("expected a whole number, {min} or more")).help("e.g. `#count(4, from: 2)[ … ]`");
                    None
                }
            }
        };
        let every = number(self, call.get(0, "every").cloned(), 1);
        let from = number(self, call.named("from").cloned(), 0).unwrap_or(1);
        let parens = call.named("parentheses").cloned().and_then(|a| self.bool_arg(&a));
        let Some(music) = self.music_of(written, &mut call, start, "#count(4)[ c1 | bar-repeat | bar-repeat | bar-repeat ]") else { return };
        items.push(self.cmd(Command::CountStart { every, from, parens, scope: self.scope }, start));
        items.extend(music);
        items.push(self.cmd(Command::CountEnd, start));
    }

    /// `#sul(g)[ … ]`, `#barre(5)[ … ]`: the music between the start and the
    /// end of a line drawn over it.
    fn line_command(&mut self, name: &str, written: &str, mut call: Call, start: usize, items: &mut Vec<Item>) {
        let Some(arg) = call.positional(0).cloned() else {
            let ex = if name == "sul" { "#sul(g)[ d'4 e f g ]" } else { "#barre(5)[ a,4 c e a ]" };
            self.error(start, format!("`#{written}` needs its {}", if name == "sul" { "string" } else { "fret" })).code(E0008).help(format!("e.g. `{ex}`"));
            return;
        };
        let label = if name == "sul" {
            let t = arg.text.to_lowercase();
            let named = t.is_char_boundary(1) && t.starts_with(|c| matches!(c, 'a'..='g')) && (t.len() == 1 || crate::pitch::parse_alter(&t[1..]).is_some_and(|a| a.abs() == 1));
            let ok = named || t.parse::<u8>().is_ok_and(|n| (1..=12).contains(&n));
            if !ok {
                self.arg_error(&arg, format!("expected a string, found `{}`", arg.text)).help("a letter (`g`, `d`, `a`, `e`, `c`), with its accidental on a retuned string (`fs`), or a number from the highest string (`4`)");
                return;
            }
            t
        } else {
            match arg.text.parse::<u8>() {
                Ok(n) if (1..=24).contains(&n) => {
                    let partial = call.named("partial").cloned().and_then(|a| self.bool_arg(&a)).unwrap_or(false);
                    format!("{}{n}", if partial { "½" } else { "" })
                }
                _ => {
                    self.arg_error(&arg, format!("expected a fret, found `{}`", arg.text)).help("e.g. `#barre(5)[ … ]`");
                    return;
                }
            }
        };
        let example = if name == "sul" { "#sul(g)[ d'4 e f g ]" } else { "#barre(5)[ a,4 c e a ]" };
        let Some(music) = self.music_of(written, &mut call, start, example) else { return };
        let role: &'static str = if name == "sul" { "sul" } else { "barre" };
        items.push(self.cmd(Command::LineStart { role, label, scope: self.scope }, start));
        items.extend(music);
        items.push(self.cmd(Command::LineEnd { role }, start));
    }

    /// `wide` or nothing, from the arguments of `#vibrato`; `None` after an
    /// error.
    fn vibrato_width(&mut self, call: &Call) -> Option<String> {
        match call.get(0, "width").cloned() {
            Some(a) => Some(if self.word_choice(&a, "a vibrato width", &["normal", "wide"])? == "wide" { "wide".into() } else { String::new() }),
            None => Some(String::new()),
        }
    }

    /// The amount of a string bend in quarter tones: `1/2`, `1 1/2`, `full`.
    fn bend_amount(&mut self, a: &Arg) -> Option<u8> {
        let mut quarters = 0;
        let mut ok = !a.text.trim().is_empty();
        for w in a.text.trim().split([' ', '+']).filter(|w| !w.is_empty()) {
            let q = match w {
                "full" => Some(4),
                "1/4" | "¼" => Some(1),
                "1/2" | "½" => Some(2),
                "3/4" | "¾" => Some(3),
                "3/2" => Some(6),
                "5/2" => Some(10),
                _ => w.parse::<u8>().ok().filter(|n| (1..=4).contains(n)).map(|n| n * 4),
            };
            ok &= q.is_some();
            quarters += q.unwrap_or(0);
        }
        if !ok || quarters == 0 || quarters > 16 {
            self.arg_error(a, format!("`{}` is not a bend amount", a.text.trim())).help("in whole tones: `1/4`, `1/2` (a semitone), `1` or `full` (a tone), `1 1/2`, `2`");
            return None;
        }
        Some(quarters)
    }

    /// One of a few words, or an error that says what was expected.
    fn word_choice(&mut self, a: &Arg, what: &str, allowed: &[&str]) -> Option<String> {
        let v = a.text.trim();
        if allowed.contains(&v) {
            return Some(v.to_string());
        }
        let list = allowed.iter().map(|w| format!("`{w}`")).collect::<Vec<_>>().join(", ");
        self.arg_error(a, format!("`{v}` is not {what}")).help(format!("expected {list}"));
        None
    }

    /// `#slide`, `#bend`, `#prebend`, `#harmonic(…)`, and `#vibrato`,
    /// `#palm-mute` and `#let-ring` on one note.
    fn technique(&mut self, name: &str, call: &Call, start: usize) -> Option<Command> {
        let scope = self.scope;
        Some(match name {
            "slide" => {
                let wavy = match call.get(0, "style").cloned() {
                    Some(a) => Some(self.word_choice(&a, "a slide style", &["straight", "wavy"])? == "wavy"),
                    None => None,
                };
                let into = call.named("in").cloned();
                let out = call.named("out").cloned();
                let text = call.named("text").map(|a| a.text.clone());
                if into.is_some() as u8 + out.is_some() as u8 + text.is_some() as u8 > 1 {
                    self.error(start, "a slide goes one way").code(E0008).help("write two commands for a note with a slide on both sides: `c4 #slide(in: below) #slide(out: down)`; `text:` belongs to a slide to the next note");
                    return None;
                }
                Command::Technique(if let Some(a) = into {
                    Technique::SlideIn { below: self.word_choice(&a, "where a slide comes from", &["below", "above"])? == "below", wavy, scope }
                } else if let Some(a) = out {
                    Technique::SlideOut { down: self.word_choice(&a, "where a slide goes", &["up", "down"])? == "down", wavy, scope }
                } else {
                    Technique::Slide { wavy, text, scope }
                })
            }
            "bend" => {
                let release = call.named("release").cloned().and_then(|a| self.bool_arg(&a)).unwrap_or(false);
                match call.get(0, "amount").cloned() {
                    Some(a) => Command::Technique(Technique::BendBy { quarters: self.bend_amount(&a)?, release, scope }),
                    None if release => {
                        self.error(start, "`release:` needs the amount of the bend").code(E0008).help("e.g. `#bend(1/2, release: true)`; to let a bend back down to a written note, use `#bend` again: `g4 #bend a #bend g`");
                        return None;
                    }
                    None => Command::Technique(Technique::Bend { scope }),
                }
            }
            "prebend" => {
                let quarters = match call.get(0, "amount").cloned() {
                    Some(a) => {
                        let q = self.bend_amount(&a)?;
                        if q % 2 == 1 {
                            self.arg_error(&a, "a pre-bend is a whole number of semitones").help("the written note is the sounding one, so the fretted note is `1/2`, `1`, `1 1/2` or `2` tones below it");
                            return None;
                        }
                        q
                    }
                    None => 4,
                };
                Command::Technique(Technique::PreBend { quarters, scope })
            }
            "harmonic" => Command::Technique(Technique::Harmonic(self.harmonic_spec(call)?)),
            "vibrato" => Command::NoteLine { role: "vibrato", label: self.vibrato_width(call)?, scope },
            "palm-mute" => Command::NoteLine { role: "palm-mute", label: String::new(), scope },
            "let-ring" => Command::Technique(Technique::LetRing),
            _ => return None,
        })
    }

    /// The options of `#harmonic`; `None` after an error.
    fn harmonic_spec(&mut self, call: &Call) -> Option<HarmonicSpec> {
        let mut spec = HarmonicSpec::default();
        if let Some(a) = call.get(0, "kind").cloned() {
            spec.kind = match self.word_choice(&a, "a kind of harmonic", &["auto", "natural", "artificial", "touch", "pinch", "harp"])?.as_str() {
                "natural" => HarmonicKind::Natural,
                "artificial" => HarmonicKind::Artificial,
                "touch" => HarmonicKind::Touch,
                "pinch" => HarmonicKind::Pinch,
                "harp" => HarmonicKind::Harp,
                _ => HarmonicKind::Auto,
            };
        }
        if let Some(a) = call.named("touch").cloned() {
            let place = |w: &str| {
                Some(match w.trim() {
                    "minor-third" => 3,
                    "major-third" => 4,
                    "fourth" => 5,
                    "fifth" => 7,
                    "octave" => 12,
                    n => n.parse::<u8>().ok().filter(|n| (1..=43).contains(n))?,
                })
            };
            let places: Option<Vec<u8>> = a.text.split('+').map(place).collect();
            match places {
                Some(mut t) if t.len() <= 2 => {
                    t.sort();
                    t.dedup();
                    spec.touch = t;
                }
                _ => {
                    self.arg_error(&a, format!("`{}` is not a place to touch a string", a.text.trim())).help("a number of semitones above the open string or the stopped note, `touch: 5`; an interval, `touch: fourth`; or two places at once, `touch: 5+7`");
                    return None;
                }
            }
        }
        if let Some(a) = call.named("partial").cloned() {
            match a.text.trim().parse::<u8>() {
                Ok(n) if (2..=12).contains(&n) => spec.partial = Some(n),
                _ => {
                    self.arg_error(&a, format!("expected a partial from 2 to 12, found `{}`", a.text.trim())).help("the 2nd partial is the octave, the 3rd the twelfth, the 4th the second octave");
                    return None;
                }
            }
            if !spec.touch.is_empty() {
                self.arg_error(&a, "`touch:` already says which partial sounds").code(E0008).help("give one of `touch:` and `partial:`");
                return None;
            }
        }
        if let Some(a) = call.named("note").cloned() {
            spec.note = Some(match self.word_choice(&a, "what a written note can be", &["sounding", "touched", "stopped"])?.as_str() {
                "sounding" => HarmonicNote::Sounding,
                "touched" => HarmonicNote::Touched,
                _ => HarmonicNote::Stopped,
            });
        }
        if let Some(a) = call.named("sounding").cloned() {
            spec.sounding = Some(self.bool_arg(&a)?);
        }
        Some(spec)
    }

    /// The look of a line from the arguments of `#line(…)`; `None` after an
    /// error.
    fn line_spec(&mut self, call: &Call) -> Option<LineSpec> {
        let mut spec = LineSpec { scope: self.scope, ..LineSpec::default() };
        if let Some(a) = call.get(0, "style").cloned() {
            spec.style = Some(self.line_choice(&a, "style", LINE_STYLES)?);
        }
        for (key, slot) in [("start", &mut spec.start_cap), ("end", &mut spec.end_cap)] {
            if let Some(a) = call.named(key).cloned() {
                *slot = Some(self.line_choice(&a, key, LINE_CAPS)?);
            }
        }
        for (key, slot) in [("text", &mut spec.text), ("middle", &mut spec.middle), ("end-text", &mut spec.end_text)] {
            if let Some(a) = call.named(key) {
                self.typst_markup_arg(TypstKind::Text, a);
                let t = a.text.trim();
                *slot = Some(if !a.quoted && t.starts_with('[') && t.ends_with(']') {
                    LineText { text: t[1..t.len() - 1].to_string(), markup: true }
                } else {
                    LineText { text: t.to_string(), markup: false }
                });
            }
        }
        if let Some(a) = call.named("placement").cloned() {
            spec.placement = match self.line_choice(&a, "placement", &["above", "below", "auto"])?.as_str() {
                "above" => Placement::Above,
                "below" => Placement::Below,
                _ => Placement::Auto,
            };
        }
        if let Some(a) = call.named("attach").cloned() {
            spec.notes = Some(self.line_choice(&a, "attach", &["staff", "notes"])? == "notes");
        }
        for (key, slot) in [("spread", &mut spec.spread), ("repeat", &mut spec.repeat)] {
            if let Some(a) = call.named(key) {
                self.typst_markup_arg(TypstKind::Text, a);
                *slot = Some(Self::line_text(a)).filter(|t| !t.text.trim().is_empty());
            }
        }
        spec.repeat_gap = self.spaces_arg(call, "repeat-gap")?;
        spec.body = self.line_body(call)?;
        spec.thickness = self.line_thickness(call)?;
        if let Some(a) = call.named("color").cloned() {
            spec.color = Some(self.look_value("lines.color", &a)?);
        }
        if let Some(PresetSpec::Line(p)) = call.preset.as_deref().map(|p| &p.spec) {
            spec = spec.over(p);
        }
        Some(spec)
    }

    /// The dashes, dots or glyphs of a line; `None` after an error.
    fn line_body(&mut self, call: &Call) -> Option<LineBody> {
        let mut body = LineBody {
            dash_length: self.spaces_arg(call, "dash-length")?,
            dash_gap: self.spaces_arg(call, "dash-gap")?,
            dot_gap: self.spaces_arg(call, "dot-gap")?,
            ..LineBody::default()
        };
        if let Some(a) = call.named("dash").cloned() {
            let list = a.text.strip_prefix('(').and_then(|t| t.strip_suffix(')')).unwrap_or("");
            let lengths: Vec<&str> = list.split(',').map(str::trim).filter(|t| !t.is_empty()).collect();
            let fits = |t: &&str| t.parse::<f64>().is_ok_and(|n| n > 0.0 && n < 20.0);
            if lengths.len() < 2 || lengths.len() % 2 == 1 || !lengths.iter().all(fits) {
                self.arg_error(&a, format!("`{}` is not a dash pattern", a.text.trim())).help("the lengths of a dash and the gap after it, in staff spaces, as many pairs as you like: `dash: (1.2, 0.3, 0.3, 0.3)`");
                return None;
            }
            body.dash = lengths.iter().map(|t| t.to_string()).collect();
        }
        if let Some(a) = call.named("glyph").cloned() {
            body.glyph = Some(self.glyph_name(a.text.trim().trim_matches('"'), a.start, a.end)?);
        }
        Some(body)
    }

    /// A glyph of the music font by its SMuFL name, or an error at the place given.
    fn glyph_name(&mut self, name: &str, start: usize, end: usize) -> Option<&'static str> {
        if let Some(g) = crate::glyphs::GLYPH_NAMES.iter().find(|g| **g == name) {
            return Some(g);
        }
        let near = crate::glyphs::GLYPH_NAMES.iter().map(|g| (commands::distance(g, name), *g)).min().filter(|g| g.0 <= 3).map(|g| g.1);
        let e = self.error_in(start, end, format!("there is no glyph `{name}`")).code(E0008);
        let _ = match near {
            Some(g) => e.help(format!("did you mean `{g}`?")),
            None => e.help("glyphs go by their SMuFL names, such as `wiggleSawtooth` or `stringsMuteOn`; the documentation lists those Rastrum has"),
        };
        None
    }

    /// The look of a line beside a chord, from the arguments of `#vline(…)`.
    fn vline_spec(&mut self, call: &Call) -> Option<VLineSpec> {
        let mut v = VLineSpec::default();
        if let Some(a) = call.get(0, "style").cloned() {
            v.style = Some(self.line_choice(&a, "style", LINE_STYLES)?);
        }
        for (key, slot) in [("start", &mut v.start_cap), ("end", &mut v.end_cap)] {
            if let Some(a) = call.named(key).cloned() {
                *slot = Some(self.line_choice(&a, key, VLINE_CAPS)?);
            }
        }
        if let Some(a) = call.named("side").cloned() {
            v.right = Some(self.line_choice(&a, "side", &["left", "right"])? == "right");
        }
        v.body = self.line_body(call)?;
        v.thickness = self.line_thickness(call)?;
        if let Some(a) = call.named("color").cloned() {
            v.color = Some(self.look_value("lines.color", &a)?);
        }
        if let Some(PresetSpec::VLine(p)) = call.preset.as_deref().map(|p| &p.spec) {
            v = v.over(p);
        }
        Some(v)
    }

    /// The option `p` of an object, where it holds texts beside or along it
    /// (see [`tweak::MarkTexts`]).
    fn mark_text(&mut self, p: &commands::Param, a: &Arg, out: &mut tweak::MarkTexts) {
        let along = p.values == commands::ALONG_VALUES;
        if a.quoted || a.text.starts_with('[') || a.text.trim() == "none" {
            self.typst_markup_arg(TypstKind::Text, a);
            let t = Some(Self::line_text(a)).filter(|t| !t.text.trim().is_empty());
            match p.name {
                "before" => out.before = t,
                "after" => out.after = t,
                _ => out.along = t.map(|t| ("50".to_string(), t)).into_iter().collect(),
            }
        } else if let Some(list) = along.then(|| self.sub(a, |s| s.texts_by_place())).flatten() {
            out.along = list;
        } else if along {
            self.arg_error(a, "expected texts and their places along it").help("each place is a percentage from 0% to 100%: `along: (25%: \"poco\", 75%: [*molto*])`; a text alone goes in the middle: `along: \"molto\"`");
        } else {
            self.arg_error(a, format!("`{}` is not a text", a.text.trim())).help(format!("put it in quotes, `{0}: \"{1}\"`, or in brackets as Typst markup, `{0}: [{1}]`", p.name, a.text.trim()));
        }
    }

    /// `(25%: "poco", 75%: [*molto*])`.
    fn texts_by_place(&mut self) -> Option<Vec<(String, LineText)>> {
        let mut out = vec![];
        if !self.eat('(') {
            return None;
        }
        loop {
            self.skip_ws();
            if self.eat(')') {
                return Some(out);
            }
            let s = self.pos;
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
                self.bump();
            }
            let at: f64 = self.src[s..self.pos].parse().ok().filter(|p| (0.0..=100.0).contains(p))?;
            self.eat('%');
            self.skip_ws();
            if !self.eat(':') {
                return None;
            }
            self.skip_ws();
            let start = self.pos;
            let text = if self.peek() == Some('"') { Some(self.string()?) } else { None };
            if text.is_none() {
                self.skip_value();
            }
            let quoted = text.is_some();
            let text = text.unwrap_or_else(|| self.src[start..self.pos].trim_end().to_string());
            let end = if quoted { self.pos } else { start + text.len() };
            if !quoted && !(text.starts_with('[') && text.ends_with(']')) {
                return None;
            }
            let a = Arg { name: None, start, end, text, quoted };
            self.typst_markup_arg(TypstKind::Text, &a);
            out.push((at.to_string(), Self::line_text(&a)));
            self.skip_ws();
            if !self.eat(',') {
                return self.eat(')').then_some(out);
            }
        }
    }

    /// Text on a line: `"rit."` as written, `[_poco_ rit.]` as markup, and
    /// `none` for no text.
    fn line_text(a: &Arg) -> LineText {
        let t = a.text.trim();
        if !a.quoted && t.starts_with('[') && t.ends_with(']') {
            LineText { text: t[1..t.len() - 1].to_string(), markup: true }
        } else if !a.quoted && t == "none" {
            LineText::default()
        } else {
            LineText { text: t.to_string(), markup: false }
        }
    }

    /// A positive number of staff spaces under `key`, as written; `Some(None)`
    /// when not given, `None` after an error.
    fn spaces_arg(&mut self, call: &Call, key: &str) -> Option<Option<String>> {
        let Some(a) = call.named(key).cloned() else { return Some(None) };
        match a.text.trim().parse::<f64>() {
            Ok(t) if t > 0.0 && t < 20.0 => Some(Some(a.text.trim().to_string())),
            _ => {
                self.arg_error(&a, format!("expected a length in staff spaces, found `{}`", a.text)).help(format!("e.g. `{key}: 0.5`"));
                None
            }
        }
    }

    /// The options of a hairpin, `#dynamic(dashed, parentheses: true)[<]`: the ones
    /// `#cresc(hairpin, …)` takes.
    fn hairpin_spec(&mut self, call: &Call) -> Option<CrescSpec> {
        let mut spec = CrescSpec { form: Some("hairpin".into()), scope: self.scope, ..CrescSpec::default() };
        let unnamed = call.positional(0).filter(|a| HAIRPIN_STYLES.contains(&a.text.trim()));
        if let Some(a) = call.named("style").or(unnamed).cloned() {
            spec.style = Some(self.line_choice(&a, "style", HAIRPIN_STYLES)?);
        }
        if let Some(a) = call.named("parentheses").cloned() {
            spec.parentheses = Some(self.bool_arg(&a)?);
        }
        spec.thickness = self.line_thickness(call)?;
        if let Some(a) = call.named("color").cloned() {
            spec.color = Some(self.look_value("cresc.color", &a)?);
        }
        Some(spec)
    }

    /// The options of `#cresc(…)` and `#dim(…)`.
    fn cresc_spec(&mut self, call: &Call) -> Option<CrescSpec> {
        let mut spec = CrescSpec { scope: self.scope, ..CrescSpec::default() };
        // The form and the style may come in either order, unnamed:
        // `#cresc(hairpin, dashed)`, `#cresc(dotted)`.
        let mut given: Vec<(Arg, &str)> = vec![];
        for (i, key) in ["form", "style"].iter().enumerate() {
            if let Some(a) = call.named(key) {
                given.push((a.clone(), key));
            }
            if let Some(a) = call.positional(i) {
                given.push((a.clone(), ""));
            }
        }
        for (a, key) in given {
            let v = a.text.trim();
            let as_form = key == "form" || (key.is_empty() && CRESC_FORMS.contains(&v));
            if as_form {
                spec.form = Some(self.line_choice(&a, "form", CRESC_FORMS)?);
            } else {
                let mut all: Vec<&str> = CRESC_STYLES.to_vec();
                if key.is_empty() {
                    all.extend(CRESC_FORMS);
                }
                let v = self.line_choice(&a, "style", &all)?;
                spec.style = Some(v);
            }
        }
        if spec.form.as_deref() == Some("hairpin") {
            if let Some(st) = spec.style.as_deref().filter(|st| !HAIRPIN_STYLES.contains(st)) {
                let a = call.args.iter().find(|a| a.text.trim() == st).cloned().unwrap();
                self.arg_error(&a, format!("a hairpin can't be `{st}`")).help("a hairpin's lines are `solid`, `dashed` or `dotted`");
                return None;
            }
        }
        for (key, slot) in [("text", &mut spec.text), ("middle", &mut spec.middle), ("spread", &mut spec.spread), ("end-text", &mut spec.end_text)] {
            if let Some(a) = call.named(key) {
                self.typst_markup_arg(TypstKind::Text, a);
                *slot = Some(Self::line_text(a));
            }
        }
        if let Some(a) = call.named("poco").cloned() {
            spec.poco = Some(match a.text.trim() {
                "true" | "yes" | "on" => "start".to_string(),
                "false" | "no" | "off" => "none".to_string(),
                _ => self.line_choice(&a, "poco", POCO_PLACES)?,
            });
        }
        if let Some(a) = call.named("middle-at").cloned() {
            let v = a.text.trim();
            match v.strip_suffix('%').unwrap_or(v).trim().parse::<f64>() {
                Ok(p) if (0.0..=100.0).contains(&p) => spec.middle_at = Some(p.to_string()),
                _ => {
                    self.arg_error(&a, format!("expected a percentage from 0% to 100%, found `{v}`")).help("e.g. `middle-at: 30%`");
                    return None;
                }
            }
        }
        spec.thickness = self.line_thickness(call)?;
        spec.dash_length = self.spaces_arg(call, "dash-length")?;
        spec.dash_gap = self.spaces_arg(call, "dash-gap")?;
        spec.dot_gap = self.spaces_arg(call, "dot-gap")?;
        if let Some(a) = call.named("parentheses").cloned() {
            spec.parentheses = Some(self.bool_arg(&a)?);
        }
        if let Some(a) = call.named("color").cloned() {
            spec.color = Some(self.look_value("cresc.color", &a)?);
        }
        if let Some(PresetSpec::Cresc(p)) = call.preset.as_deref().map(|p| &p.spec) {
            spec = spec.over(p);
        }
        Some(spec)
    }

    /// One of `allowed`, or an error that lists them.
    fn line_choice(&mut self, a: &Arg, key: &str, allowed: &[&str]) -> Option<String> {
        let v = a.text.trim();
        if allowed.contains(&v) {
            return Some(v.to_string());
        }
        let list = allowed.iter().map(|w| format!("`{w}`")).collect::<Vec<_>>().join(", ");
        let near = closest(v, &allowed.iter().map(|w| w.to_string()).collect::<Vec<_>>()).map(str::to_string);
        let what = if matches!(key, "form" | "poco") { format!("a `{key}`") } else { format!("a line {key}") };
        let mut e = self.arg_error(a, format!("`{v}` is not {what}")).help(format!("expected {list}"));
        if let Some(n) = near {
            e = e.note(format!("did you mean `{n}`?"));
        }
        let _ = e;
        None
    }

    /// `thickness: 0.2`: a positive number of staff spaces. `Some(None)`
    /// when not given; `None` after an error.
    fn line_thickness(&mut self, call: &Call) -> Option<Option<String>> {
        let Some(a) = call.named("thickness").cloned() else { return Some(None) };
        match a.text.trim().parse::<f64>() {
            Ok(t) if t > 0.0 && t < 2.0 => Some(Some(a.text.trim().to_string())),
            _ => {
                self.arg_error(&a, format!("expected a thickness in staff spaces, found `{}`", a.text)).help("e.g. `thickness: 0.2`");
                None
            }
        }
    }

    /// `#instrument-change(piccolo, name: "…", short: "…", staff: new)`.
    fn instrument_change(&mut self, call: &Call, start: usize) -> Option<Command> {
        let Some(a) = call.get(0, "id").cloned() else {
            self.error(start, "expected the instrument to change to").code(E0114).help("e.g. `#instrument-change(piccolo)`");
            return None;
        };
        let (id, _) = self.instrument_arg(&a)?;
        let mut text = |key: &str| -> Option<String> {
            let a = call.named(key)?.clone();
            if !a.quoted {
                self.arg_error(&a, format!("expected the name in quotes, e.g. `{key}: \"Piccolo\"`"));
                return None;
            }
            Some(a.text)
        };
        let name = text("name");
        let short = text("short");
        let staff = match call.named("staff").cloned() {
            None => None,
            Some(a) => {
                let v = StaffChange::parse(a.text.trim().trim_matches('"'));
                if v.is_none() {
                    self.arg_error(&a, format!("unknown staff `{}`", a.text)).help("`staff: change` changes the staff the player reads, `staff: new` gives the instrument a staff of its own, and `staff: auto` chooses");
                }
                v
            }
        };
        if let Some(i) = instruments::lookup(&id) {
            self.drum_lines = i.percussion.then_some(i.staff_lines);
            self.many_staves |= i.clefs.len() > 1;
        }
        Some(Command::ChangeInstrument { id, name, short, staff })
    }

    /// `#set instrument(piccolo)` (as instrument changes were once written)
    /// or `#instrument(piccolo)`, with `self.pos` at the `(`: an error that
    /// gives the command to write, read as that command so that the music
    /// after it is read for the new instrument.
    fn old_instrument_change(&mut self, start: usize, items: &mut Vec<Item>) {
        let written = self.src[start..self.pos].to_string();
        let span = self.g(start, self.pos);
        self.error_at(span, format!("`{written}(…)` does not change the instrument")).code(E0114).suggest(span, "#instrument-change", "an instrument change is a command");
        let Some((entry, _)) = commands::lookup("instrument-change") else { return };
        let call = self.call(entry);
        self.check_args("instrument-change", &call, entry);
        if let Some(cmd) = self.instrument_change(&call, start) {
            items.push(self.cmd(cmd, start));
        }
    }

    /// At a `#set instrument(` whose first argument has no name: an
    /// instrument, where a set rule takes named settings only.
    fn at_old_instrument_change(&self) -> bool {
        let Some(args) = self.rest().trim_start_matches([' ', '\t']).strip_prefix("instrument(") else { return false };
        let first = args.split([',', ')']).next().unwrap_or("");
        !first.trim().is_empty() && !first.contains(':')
    }

    /// Shorthands that join a dynamic and a hairpin in one command: `#p<` and
    /// `#mf>` (the dynamic, then a hairpin starting at the same note), and `#!f`
    /// (the open hairpin ends at the note, on that dynamic), or both: `#!f>`. A
    /// name may follow: `#p<@a`, `#!f@a`. Returns false if `name` is not such a shorthand.
    fn dynamic_hairpin(&mut self, name: &str, start: usize, items: &mut Vec<Item>) -> bool {
        if DYNAMICS.contains(&name) && self.peek() == Some('!') {
            // `#f!` would put the dynamic before the hairpin's end: they coincide, so `#!f`.
            self.bump();
            self.error(start, format!("the `!` comes first: `#!{name}`")).code(E0010).note(format!("the hairpin ends where the dynamic is, so write `-!{name}` to end a hairpin on a dynamic"));
            let id = self.span_id();
            items.push(self.cmd(Command::HairpinEnd(id), start));
            items.push(self.cmd(Command::Dynamic(name.to_string()), start));
            return true;
        }
        let (dynamic, ends) = if DYNAMICS.contains(&name) && matches!(self.peek(), Some('<' | '>')) {
            (name.to_string(), false)
        } else if name == "!" && self.next_is_word_char(0) {
            let save = self.pos;
            let d = self.ident();
            if !DYNAMICS.contains(&d.as_str()) {
                self.pos = save;
                return false;
            }
            (d, true)
        } else {
            return false;
        };
        let cresc = match self.peek() {
            Some(c @ ('<' | '>')) => {
                self.bump();
                Some(c == '<')
            }
            _ => None,
        };
        let id = self.span_id();
        if ends {
            items.push(self.cmd(Command::HairpinEnd(id.clone()), start));
        }
        items.push(self.cmd(Command::Dynamic(dynamic), start));
        if let Some(cresc) = cresc {
            items.push(self.cmd(if cresc { Command::HairpinCresc(id) } else { Command::HairpinDim(id) }, start));
        }
        true
    }

    /// Skip `(…)` and `[…]` right after an unknown name, so one typo gives one error.
    fn skip_call_syntax(&mut self) {
        for (open, close) in [('(', ')'), ('[', ']')] {
            if self.peek() == Some(open) {
                let mut depth = 0;
                while let Some(c) = self.bump() {
                    if c == open {
                        depth += 1;
                    } else if c == close {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
            }
        }
    }

    /// Parse the argument list and content block of a command, as its shape allows.
    /// `(` and `[` count only directly after the name (no space), as in Typst;
    /// commands without arguments leave them alone, so `c4#p( d e)` starts a slur.
    fn call(&mut self, entry: &CommandDoc) -> Call {
        let mut call = Call::default();
        let named_span = matches!(entry.name(), "cresc" | "dim" | "<" | ">" | "!" | "line" | "endline" | "slur");
        if named_span && self.peek() == Some('@') {
            call.span_id = self.span_id();
        }
        if self.at_args(entry) {
            self.bump();
            self.arg_list(&mut call.args);
            self.number_names(&mut call.args, entry);
            call.options = !call.args.is_empty();
            call.tweak = self.take_tweak(&mut call.args, entry);
            // `#line(dashed)@a`: the name may follow the arguments too.
            if named_span && call.span_id.is_none() && self.peek() == Some('@') {
                call.span_id = self.span_id();
            }
        } else if entry.body == commands::Body::Text && self.rest().starts_with("(\"") {
            // `#attacca("subito")`: text in parentheses, where only options go.
            self.bump();
            self.arg_list(&mut call.args);
        }
        if entry.body != commands::Body::None && self.peek() == Some('[') {
            let open = self.pos;
            self.bump();
            call.body = Some(match entry.body {
                commands::Body::Text if matches!(entry.name(), "markup" | "pedals" | "manual" | "stops") => {
                    let text = self.markup_block(open);
                    self.typst_markup(TypstKind::Text, open + 1, self.pos.saturating_sub(1).max(open + 1));
                    Content::Text(text)
                }
                commands::Body::Text => {
                    let text = self.text_block(open);
                    if entry.name() == "fingering" {
                        self.typst_markup(TypstKind::Text, open + 1, self.pos.saturating_sub(1).max(open + 1));
                    }
                    Content::Text(text)
                }
                _ => Content::Music(self.music_seq(End::Char(']'))),
            });
        }
        call
    }

    /// At the `(` of a command's arguments. `c4 #accent( d)` lacks a space
    /// before a slur: a mark's parentheses hold arguments if they are named,
    /// or a choice the mark offers (`#fermata(long)`), or if they are empty.
    /// Anything else is left for [`Parser::glued_opener`] to report.
    fn at_args(&self, entry: &CommandDoc) -> bool {
        if self.peek() != Some('(') || !entry.takes_args() {
            return false;
        }
        if !entry.is_mark() {
            return true;
        }
        let inside = &self.rest()[1..];
        let r = inside.trim_start();
        let word = r.find(|c: char| !is_ident_char(c)).unwrap_or(r.len());
        let after = r[word..].trim_start();
        if word == 0 {
            return r.starts_with(')');
        }
        if after.starts_with(':') {
            return !after.starts_with(":|");
        }
        // (`#stem(up)` is read to say what it is now.)
        let choice = entry.positional().any(|p| choices(p.values).any(|c| c == &r[..word])) || entry.name() == "stem" && matches!(&r[..word], "up" | "down" | "auto");
        after.starts_with([',', ')']) && (choice || word > 3 && r.len() == inside.len())
    }

    /// Parentheses and brackets that touch a command are its options and its
    /// content. Those left over after `cmd` were meant as a slur or a beam.
    fn glued_opener(&mut self, cmd: &str) {
        let (what, holds, starts) = match self.peek() {
            Some('(') => ('(', "parentheses that touch a command hold its options", "slur"),
            Some('[') => ('[', "brackets that touch a command hold its content", "beam"),
            _ => return,
        };
        let here = self.pos;
        let sp = self.g(here, here);
        // The command alone, without its own options and content.
        let name = &cmd[..cmd.find(['(', '[']).unwrap_or(cmd.len())];
        self.error_in(here, here + 1, format!("missing space between `{name}` and `{what}`"))
            .code(E0003)
            .suggest(sp, " ", format!("to start a {starts}, add a space"))
            .note(format!("{holds}: `#name(options)[content]`"));
    }

    /// Take the options that adjust what `entry` draws out of `args`: those
    /// every object takes, and the object's own that are read here.
    fn take_tweak(&mut self, args: &mut Vec<Arg>, entry: &CommandDoc) -> Tw {
        if !entry.object {
            return None;
        }
        let mut t = Tweak::default();
        let mut first = entry.positional().next().filter(|p| p.own);
        // A slide from or to nowhere has one end for a text.
        let given = |k: &str| entry.name() == "slide" && args.iter().any(|a| a.name.as_deref() == Some(k));
        let one_way = if given("in") { Some(("before", "in")) } else { given("out").then_some(("after", "out")) };
        for a in std::mem::take(args) {
            if let (Some((side, way)), Some(k @ ("before" | "after" | "along"))) = (one_way, a.name.as_deref()) {
                if k != side {
                    self.arg_error(&a, format!("a slide with `{way}:` takes no `{k}:`")).help(format!("its text goes at the end away from the note: `{side}:`"));
                    continue;
                }
            }
            let own = match &a.name {
                Some(k) => entry.params.iter().find(|p| p.name == k),
                None => first.take(),
            };
            match (own, a.name.as_deref()) {
                (Some(p), _) if p.own && matches!(p.values, commands::TEXT_VALUES | commands::ALONG_VALUES) => self.mark_text(p, &a, &mut t.texts),
                (Some(p), _) if p.own => match own_value(p, a.text.trim()) {
                    Ok(Some(v)) => {
                        t.opts.retain(|o| o.0 != p.name);
                        t.opts.push((p.name, v));
                    }
                    Ok(None) => {}
                    Err(expected) => {
                        self.arg_error(&a, format!("`{}` is not a value of `{}`", a.text.trim(), p.name)).help(format!("expected {expected}"));
                    }
                },
                (None, Some(k)) if tweak::is_common(k) => {
                    if let Err(expected) = t.set(k, &a.text) {
                        self.arg_error(&a, format!("`{}` is not a value of `{k}`", a.text.trim())).help(format!("expected {expected}"));
                    }
                }
                _ => args.push(a),
            }
        }
        (t != Tweak::default()).then(|| Box::new(t))
    }

    /// The named argument `key`, one of `allowed`; anything else is an error.
    fn one_of(&mut self, call: &Call, key: &str, allowed: &[&str]) -> Option<String> {
        let a = call.named(key)?.clone();
        if allowed.contains(&a.text.as_str()) {
            return Some(a.text);
        }
        self.arg_error(&a, format!("unknown `{key}` value `{}`", a.text)).help(format!("expected {}", allowed.join(", ")));
        None
    }

    /// Skip an argument's value: to the `,`, comment or closing bracket after
    /// it. Brackets nest; in parentheses, strings and comments are skipped
    /// whole, and in `[markup]` only square brackets count.
    fn skip_value(&mut self) {
        let mut open: Vec<char> = vec![];
        while let Some(c) = self.peek() {
            match (open.last(), c) {
                (Some('['), '\\') => {
                    self.bump();
                }
                (Some('['), '[') => open.push(c),
                (Some('['), ']') => {
                    open.pop();
                }
                (Some('['), _) => {}
                (Some(_), '"') => {
                    self.string();
                    continue;
                }
                (Some(_), '/') if matches!(self.peek_at(1), Some('/' | '*')) => {
                    self.skip_ws();
                    continue;
                }
                (None, '/') if self.peek_at(1) == Some('/') => break,
                (_, '(' | '[' | '{') => open.push(c),
                (None, ')' | ']' | '}' | ',') => break,
                (Some(_), ')' | ']' | '}') => {
                    open.pop();
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// `16: 4` where the command has an option named `16`: elsewhere a number
    /// before a colon is a value (`#tuplet(3:2)`).
    fn number_names(&self, args: &mut [Arg], entry: &CommandDoc) {
        if !entry.params.iter().any(|p| p.name.starts_with(|c: char| c.is_ascii_digit())) {
            return;
        }
        for a in args.iter_mut().filter(|a| a.name.is_none() && !a.quoted) {
            let Some((name, value)) = a.text.split_once(':') else { continue };
            let name = name.trim_end();
            if !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()) {
                let value = value.trim_start().to_string();
                a.name = Some(name.to_string());
                a.start = a.end - value.len();
                a.text = value;
            }
        }
    }

    /// Arguments after `(`: `value` or `name: value`, separated by commas.
    fn arg_list(&mut self, out: &mut Vec<Arg>) {
        let open = self.pos.saturating_sub(1);
        loop {
            self.skip_ws();
            if self.eat(')') {
                return;
            }
            if self.at_eof() {
                self.unclosed(open, open + 1, ')', "argument list");
                return;
            }
            let s = self.pos;
            let mut name = None;
            if matches!(self.peek(), Some(c) if c.is_ascii_alphabetic()) {
                let w = self.ident();
                self.skip_inline_ws();
                if self.peek() == Some(':') {
                    self.bump();
                    self.skip_ws();
                    name = Some(w);
                } else {
                    self.pos = s;
                }
            }
            let vs = self.pos;
            let arg = if self.peek() == Some('"') {
                let text = self.string().unwrap_or_default();
                Arg { name, start: vs, end: self.pos, text, quoted: true }
            } else {
                self.skip_value();
                let raw = self.src[vs..self.pos].trim_end().to_string();
                Arg { name, start: vs, end: vs + raw.len(), text: raw, quoted: false }
            };
            if arg.text.is_empty() && !arg.quoted {
                self.error(s, "expected a value").code(E0008);
            }
            out.push(arg);
            self.skip_ws();
            if self.eat(',') {
                continue;
            }
            if self.eat(')') {
                return;
            }
            let p = self.pos;
            if self.at_eof() {
                self.unclosed(open, open + 1, ')', "argument list");
                return;
            }
            self.bump();
            self.error(p, "expected `,` or `)` in the argument list").code(E0002);
        }
    }

    /// At `^"`, `_"` or `-"` (or the same before `#markup` / `#text`): a text shorthand.
    fn at_text_prefix(&self) -> bool {
        let r = self.rest();
        let Some(c) = r.chars().next() else { return false };
        if !matches!(c, '^' | '_' | '-') {
            return false;
        }
        let after = &r[1..];
        let is_cmd = |kw: &str| after.strip_prefix('#').and_then(|a| a.strip_prefix(kw)).is_some_and(|a| !a.starts_with(is_ident_char));
        after.starts_with('"') || after.starts_with("```") || is_cmd("markup") || is_cmd("text") || is_cmd("fingering") || is_cmd("finger") || is_cmd("fingering-diagram")
    }

    /// At a fingering attached to a note: `-3`, `^4-3`, `_t`, `-R`, `-/1`, `-x2`, `+i`.
    pub(crate) fn at_fingering(&self) -> bool {
        let r = self.rest();
        match r.chars().next() {
            Some('-' | '^' | '_') => finger_ahead(&r[1..]),
            Some('+') => pluck_len(&r[1..]) > 0,
            _ => false,
        }
    }

    /// A fingering after its prefix (`-`, `^`, `_` or `+`): one sign or a
    /// chain of them joined by `-` (`-4-3`), each after a `/` if a shift leads
    /// to it (`-/1`, and in a chord `-1/3`) or an `x` if the hand extends to it
    /// (`-x2`, `-1x4`), or a run of plucking letters (`+pima`).
    fn fingering(&mut self) -> Option<Fingering> {
        let start = self.pos;
        let prefix = self.bump()?;
        let placement = match prefix {
            '^' => Placement::Above,
            '_' => Placement::Below,
            _ => Placement::Auto,
        };
        let mut f = Fingering { placement, pluck: prefix == '+', scope: self.scope, ..Fingering::default() };
        if f.pluck {
            let n = pluck_len(self.rest());
            let run: String = self.rest()[..n].to_string();
            self.pos += n;
            for c in run.chars() {
                f.signs.push(if c.is_ascii_digit() { FingerSign::Digits(c.to_string()) } else { FingerSign::Letter(c) });
            }
        } else {
            loop {
                if self.peek() == Some('/') && finger_ahead(self.rest()) {
                    self.bump();
                    f.shifts.push(f.signs.len());
                }
                if extended_finger(self.rest()) {
                    self.bump();
                    f.extended.push(f.signs.len());
                }
                let n = finger_sign_len(self.rest());
                if n == 0 {
                    break;
                }
                let word = self.rest()[..n].to_string();
                self.pos += n;
                let first = word.chars().next().unwrap_or('0');
                f.signs.push(match first {
                    't' | 'T' => FingerSign::Thumb(word[1..].to_string()),
                    _ if word.bytes().all(|b| b.is_ascii_digit()) => FingerSign::Digits(word),
                    c @ ('h' | 'R' | 'L') => FingerSign::Letter(c),
                    _ => FingerSign::Word(word),
                });
                // `-4-3`: the chain goes on after `-` when a sign follows, and
                // at a `/` or `x`, which the next round reads.
                if self.peek() == Some('-') && finger_ahead(&self.rest()[1..]) {
                    self.bump();
                } else if matches!(self.peek(), Some('/' | 'x')) && finger_ahead(self.rest()) {
                    continue;
                } else {
                    break;
                }
            }
        }
        f.span = self.sp(start);
        (!f.signs.is_empty()).then_some(f)
    }

    /// A fingering written after a note (or chord), `c4-3`, `e4+i`.
    fn attached_fingering(&mut self, items: &mut Vec<Item>, start: usize) {
        let glued = self.attached_to_previous(start);
        let Some(mut f) = self.fingering() else { return };
        f.chord = matches!(items.iter().rev().find(|i| !matches!(i, Item::Cmd { .. })), Some(Item::Chord { .. }));
        let written = self.src[start..self.pos].to_string();
        if !glued {
            let before = self.src[..start].trim_end();
            let gap = self.g(before.len(), start);
            let _ = self.error(start, "fingering is not attached to a note").code(E0003).label("fingering on its own").suggest(gap, "", "attach it to the note before: remove the space");
        }
        if matches!(self.peek(), Some('a'..='g' | 'r' | 'R' | 's' | '<')) || self.peek().is_some_and(|c| c.is_ascii_digit()) {
            let next: String = self.rest().chars().take_while(|c| !c.is_whitespace()).collect();
            let here = self.pos;
            let sp = self.g(here, here);
            self.error_in(here, here + next.len(), format!("unexpected `{next}` after `{written}`")).code(E0003).suggest(sp, " ", "separate them with a space");
        }
        if written.contains('#') {
            self.glued_opener(&written);
        }
        items.push(self.cmd(Command::Fingering(f), start));
        self.cmd_end = self.pos;
    }

    /// The barline that `items` ends with, and the texts attached to it.
    fn barline_before(items: &[Item]) -> Option<AtBar> {
        items.iter().rev().find_map(|i| match i {
            Item::Cmd { cmd: Command::TweakNext(_), .. } => None,
            Item::Cmd { cmd: Command::Markup(m), .. } => Some(m.bar),
            Item::Bar { kind, .. } => Some(Some(AtBar { after: Frac::ZERO, start: *kind == BarType::RepeatStart })),
            _ => Some(None),
        })?
    }

    /// Attach the text that is item `n`, if it is one (after its adjustment),
    /// to the barline just before it. Whether there is such a barline.
    fn attach_to_barline(items: &mut [Item], n: usize) -> bool {
        let (before, new) = items.split_at_mut(n);
        let first = new.iter_mut().find(|i| !matches!(i, Item::Cmd { cmd: Command::TweakNext(_), .. }));
        let Some(Item::Cmd { cmd: Command::Markup(m), .. }) = first else { return false };
        m.bar = Self::barline_before(before);
        m.bar.is_some()
    }

    /// `^"text"` (above), `_"text"` (below), `-"text"` (automatic), or the
    /// same prefixes before `#markup(…)[…]`, attached to the note or barline before:
    /// `c4^"dolce"`. `c4^` and `c4_` without a quote or `#markup` stay
    /// marcato and tenuto.
    fn placed_text(&mut self, items: &mut Vec<Item>) {
        let start = self.pos;
        let prefix = self.bump().unwrap_or('-');
        let placement = match prefix {
            '^' => Placement::Above,
            '_' => Placement::Below,
            _ => Placement::Auto,
        };
        // After a note, or after the note's previous text (`c4^"a"_"b"`).
        let glued = self.attached_to_previous(start) || self.src[..start].ends_with(['"', '`']) || self.bar_end == start;
        let first = items.len();
        if self.peek() == Some('"') {
            // A quoted string is plain text, as in Typst; markup goes in `#markup[…]`.
            let text = self.string().unwrap_or_default();
            if text.trim().is_empty() {
                self.error(start, "empty text").code(E0203).help(format!("write the text in the quotes, e.g. `{prefix}\"dolce\"`"));
            } else {
                items.push(self.cmd(Command::Markup(Markup { text, placement, scope: self.scope, ..Markup::default() }), start));
            }
        } else if self.peek() == Some('`') {
            if let Some((text, _)) = self.typst_block(TypstKind::Text) {
                items.push(self.cmd(Command::Markup(Markup { text, markup: true, placement, scope: self.scope, ..Markup::default() }), start));
            }
        } else {
            let n = items.len();
            self.hash_call(items, false);
            // After its adjustment, if it has one.
            let n = n + matches!(items.get(n), Some(Item::Cmd { cmd: Command::TweakNext(_), .. })) as usize;
            if let Some(Item::Cmd { cmd: Command::Fingering(f), .. }) = items.get_mut(n) {
                if placement != Placement::Auto {
                    f.placement = placement;
                    f.side = None;
                }
            }
            if let Some(Item::Cmd { cmd: Command::Markup(m), .. }) = items.get_mut(n) {
                if m.placement != Placement::Auto && m.placement != placement {
                    self.error_in(start, start + 1, format!("`{prefix}` and `placement:` disagree")).code(E0203).help("keep one of them");
                } else {
                    m.placement = placement;
                }
            }
        }
        if Self::attach_to_barline(items, first) && self.bar_end == start {
            self.bar_end = self.pos;
        }
        let written = self.src[start..self.pos].to_string();
        // In a line of spacers `-`, `^` and `_` attach the text to the spacer
        // before, space or not.
        if !glued && self.spacer_line.is_none() {
            // Text is attached to its note, like a dynamic: `c4^"dolce"`.
            let before = self.src[..start].trim_end();
            let tok_start = before
                .char_indices()
                .rev()
                .find(|&(_, c)| c.is_whitespace() || "({[|".contains(c))
                .map_or(0, |(i, c)| i + c.len_utf8());
            let empty = before[tok_start..].is_empty();
            let gap = self.g(before.len(), start);
            let mut e = self.error(start, "text is not attached to a note").code(E0003).label("text on its own");
            if empty {
                e = e.help(format!("write it right after its note, as in `c4{written}`"));
            } else {
                e = e.suggest(gap, "", "attach it to the note before: remove the space");
            }
            let _ = e;
        }
        if matches!(self.peek(), Some('a'..='g' | 'r' | 'R' | 's' | '<')) {
            let next: String = self.rest().chars().take_while(|c| !c.is_whitespace()).collect();
            let here = self.pos;
            let sp = self.g(here, here);
            self.error_in(here, here + next.len(), format!("missing space between `{written}` and `{next}`")).code(E0003).suggest(sp, " ", "add a space");
        }
        if written[1..].starts_with('#') {
            self.glued_opener(&written);
        }
        self.cmd_end = self.pos;
    }

    /// The folder of the file being parsed, from the main file's.
    fn dir(&self) -> String {
        self.file.rfind('/').map_or("", |i| &self.file[..i]).to_string()
    }

    /// Record Typst markup written at `start..end` of the file, for its
    /// mistakes to be reported there.
    fn typst_markup(&mut self, kind: TypstKind, start: usize, end: usize) {
        let raw = &self.src[start..end];
        let code = raw.trim().to_string();
        let start = start + raw.len() - raw.trim_start().len();
        let span = self.g(start, start + code.len());
        if matches!(kind, TypstKind::Text) {
            for (at, name) in crate::render::markup_glyphs(&code) {
                self.glyph_name(name, start + at, start + at + name.len());
            }
        }
        if !code.is_empty() {
            // A block of the whole work sees what those before it define.
            let sees = if kind == TypstKind::Block && !self.in_movement { self.sources.definitions.len() } else { usize::MAX };
            let dir = if kind == TypstKind::Block { self.dir() } else { String::new() };
            self.sources.typst.push(TypstSource { kind, span, before: String::new(), code, after: "", dir, sees });
        }
    }

    /// At three backticks: a ```` ```typst … ``` ```` block. Its code, and where
    /// it is written.
    fn typst_block(&mut self, kind: TypstKind) -> Option<(String, Span)> {
        let start = self.pos;
        let src = self.src.clone();
        let fence = crate::embed::fence_at(&src, start)?;
        self.pos = fence.end;
        if !fence.is_typst(&src) {
            let lang = &src[fence.lang.clone()];
            let ticks = fence.lang.start - start;
            let label = if lang.is_empty() { "no language".to_string() } else { format!("`{lang}`") };
            let at = self.g(fence.lang.start, fence.lang.end);
            let e = self.error_in(start, start + ticks + lang.len(), "only Typst can be embedded in a score").code(E0204).label(label);
            if lang.is_empty() {
                e.suggest(at, "typst ", "say that the block is Typst");
            } else {
                e.help("write Typst code in a ```` ```typst … ``` ```` block");
            }
            return None;
        }
        if !fence.closed {
            let ticks = src[start..fence.lang.start].to_string();
            let opened = self.g(fence.open.start, fence.open.end);
            let end = src.trim_end().len();
            let at = self.g(end, end);
            self.error_at(at, "unclosed Typst block").code(E0001).label(format!("expected `{ticks}` before the end of the file")).secondary(opened, "the block opens here");
            return None;
        }
        let code = src[fence.code.clone()].trim().to_string();
        if code.is_empty() {
            self.error(start, "empty Typst block").code(E0203).help("write Typst markup between the backticks");
            return None;
        }
        self.typst_markup(kind, fence.code.start, fence.code.end);
        Some((code, self.sp(start)))
    }

    /// Record an argument's value if it is markup in brackets.
    fn typst_markup_arg(&mut self, kind: TypstKind, a: &Arg) {
        if !a.quoted && a.text.len() >= 2 && a.text.starts_with('[') && a.text.ends_with(']') {
            self.typst_markup(kind, a.start + 1, a.end - 1);
        }
    }

    /// Record an argument passed on to Typst's `text()`, as `key: value`.
    fn typst_text_arg(&mut self, a: &Arg, key: &str, value: &str) {
        let span = self.g(a.start, a.end);
        self.sources.typst.push(TypstSource { kind: TypstKind::Argument, span, before: format!("#text({key}: "), code: value.to_string(), after: ")[x]", dir: String::new(), sees: usize::MAX });
    }

    /// Typst markup after `[`, up to the matching `]`. Brackets nest, and
    /// backslash escapes are kept as they are (Typst reads `\]` as a bracket).
    fn markup_block(&mut self, open: usize) -> String {
        let mut s = String::new();
        let mut depth = 0;
        loop {
            match self.bump() {
                None => {
                    self.unclosed(open, open + 1, ']', "content block");
                    break;
                }
                Some('\\') => {
                    s.push('\\');
                    if let Some(c) = self.bump() {
                        s.push(c);
                    }
                }
                Some('[') => {
                    depth += 1;
                    s.push('[');
                }
                Some(']') if depth == 0 => break,
                Some(']') => {
                    depth -= 1;
                    s.push(']');
                }
                Some(c) => s.push(c),
            }
        }
        s.trim().to_string()
    }

    /// Text content after `[`, up to the matching `]`. Brackets nest; `\]`, `\[`
    /// and `\\` are escapes.
    fn text_block(&mut self, open: usize) -> String {
        let mut s = String::new();
        let mut depth = 0;
        loop {
            match self.bump() {
                None => {
                    self.unclosed(open, open + 1, ']', "content block");
                    break;
                }
                Some('\\') => {
                    if let Some(c) = self.bump() {
                        s.push(if c == 'n' { '\n' } else { c });
                    }
                }
                Some('[') => {
                    depth += 1;
                    s.push('[');
                }
                Some(']') if depth == 0 => break,
                Some(']') => {
                    depth -= 1;
                    s.push(']');
                }
                Some(c) => s.push(c),
            }
        }
        s.trim().to_string()
    }

    /// Run a sub-parser over an argument's source text; it must consume all of it.
    fn sub<T>(&mut self, a: &Arg, f: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        if a.quoted {
            return None;
        }
        let saved = self.pos;
        // Parse a truncated copy of the source so nothing past the value (`,`, `)`) is read.
        let cut: Rc<str> = Rc::from(&self.src[..a.end]);
        let full = std::mem::replace(&mut self.src, cut);
        self.pos = a.start;
        let r = f(self);
        self.skip_inline_ws();
        let ok = self.pos == a.end;
        self.src = full;
        self.pos = saved;
        if ok {
            r
        } else {
            None
        }
    }

    /// An error about one argument (code E0008 unless changed).
    fn arg_error(&mut self, a: &Arg, msg: impl Into<String>) -> Builder<'_> {
        let span = self.g(a.start, a.end.max(a.start + 1));
        self.error_at(span, msg).code(E0008)
    }

    /// Check the arguments against the command table; report the rest.
    fn check_args(&mut self, name: &str, call: &Call, entry: &CommandDoc) {
        let max = entry.positional().count();
        let mut n = 0;
        for a in &call.args {
            match &a.name {
                Some(k) if entry.param(k).is_none() => {
                    let keys: Vec<&str> = entry.all_params().map(|p| p.name).collect();
                    let owned: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
                    let near = closest(k, &owned).map(str::to_string);
                    let valid = if keys.is_empty() { "it takes no options".to_string() } else { format!("the options are: {}", keys.join(", ")) };
                    let a = a.clone();
                    let k = k.clone();
                    let mut e = self.arg_error(&a, format!("`#{name}` has no option `{k}`")).label("unknown option");
                    if let Some(n) = near {
                        e = e.help(format!("did you mean `{n}`?"));
                    }
                    let _ = e.note(valid);
                }
                Some(_) => {}
                None if max == 0 && entry.params.is_empty() && entry.object => {
                    let a = a.clone();
                    self.arg_error(&a, format!("`#{name}` takes named options only")).help(format!("e.g. `#{name}(scale: 1.1)`"));
                }
                None if max == 0 && !entry.params.is_empty() => {
                    let a = a.clone();
                    let first = entry.params[0].name;
                    let sp = self.g(a.start, a.start);
                    self.arg_error(&a, format!("`#{name}` takes named arguments only")).suggest(sp, format!("{first}: "), "name the argument");
                }
                None => {
                    n += 1;
                    if n > max {
                        let a = a.clone();
                        let sig = entry.signature();
                        self.arg_error(&a, format!("too many arguments for `#{name}`")).label("unexpected argument").note(format!("`{sig}` takes {max}"));
                    }
                }
            }
        }
    }

    /// The groups in an argument of `#beamgroups`: `3+3+2`, or `default` (empty).
    fn beam_group_list(&mut self, a: &Arg, example: &str) -> Option<Vec<u32>> {
        if matches!(a.text.as_str(), "default" | "auto") {
            return Some(vec![]);
        }
        let list = self.sub(a, |p| {
            let mut g = vec![];
            while let Some(n) = p.number() {
                g.push(n);
                if !p.eat('+') {
                    break;
                }
            }
            (!g.is_empty() && !g.contains(&0)).then_some(g)
        });
        if list.is_none() {
            self.arg_error(a, format!("expected beat groups like `{example}`, or `default`"));
        }
        list
    }

    fn bool_arg(&mut self, a: &Arg) -> Option<bool> {
        match a.text.as_str() {
            "true" | "on" | "yes" => Some(true),
            "false" | "off" | "no" => Some(false),
            _ => {
                self.arg_error(a, format!("expected `true` or `false`, found `{}`", a.text));
                None
            }
        }
    }

    /// Text from the content block, or else from the first positional argument.
    /// The text of a command whose text is content: `#mark[B]`. Parentheses
    /// hold only options, so text there (`#mark("B")`, `label: "B"`) is an
    /// error that shows the bracket form; the text is still used.
    fn content_text(&mut self, call: &Call, written: &str, param: &str) -> Option<String> {
        let arg = call.get(0, param).cloned();
        if let Some(a) = &arg {
            let t = a.text.trim_matches('"').to_string();
            self.arg_error(a, "text goes in brackets, not parentheses").code(E0005).help(format!("write the text as content: `#{written}[{t}]`")).note("parentheses hold only options");
        }
        match &call.body {
            Some(Content::Text(t)) => Some(t.clone()),
            _ => arg.map(|a| a.text),
        }
    }

    fn music_of(&mut self, name: &str, call: &mut Call, start: usize, example: &str) -> Option<Vec<Item>> {
        match call.body.take() {
            Some(Content::Music(m)) => Some(m),
            _ => {
                self.error(start, format!("`#{name}` needs music in brackets")).code(E0008).help(format!("e.g. `{example}`"));
                None
            }
        }
    }

    /// Turn a parsed call into an item.
    /// `name` is the canonical name from the command table, `written` the name as written.
    fn build_command(&mut self, name: &str, written: &str, mut call: Call, start: usize) -> Option<Item> {
        if DYNAMICS.contains(&name) {
            return Some(self.cmd(Command::Dynamic(name.to_string()), start));
        }
        if name == "trill" {
            if let Some(a) = call.get(0, "upper").cloned() {
                let alter = match accidental_word(&a.text).and_then(crate::pitch::parse_alter) {
                    Some(alter) => alter,
                    None => {
                        self.arg_error(&a, "expected the upper note's accidental: `flat`, `sharp`, `natural`, `double-sharp` or `double-flat`");
                        return Some(self.cmd(Command::Articulation(Articulation::Trill), start));
                    }
                };
                return Some(self.cmd(Command::Trill(alter), start));
            }
        }
        if matches!(name, "slide" | "bend" | "prebend" | "harmonic" | "vibrato" | "palm-mute" | "let-ring") {
            let cmd = self.technique(name, &call, start)?;
            return Some(self.cmd(cmd, start));
        }
        if let Some(a) = articulation_named(name) {
            return Some(self.cmd(Command::Articulation(a), start));
        }
        let cmd = match name {
            "tuplet" => {
                let (num, den) = match call.get(0, "ratio").cloned() {
                    Some(a) => match self.sub(&a, |p| {
                        let n = p.number()?;
                        let d = if p.eat('/') || p.eat(':') { Some(p.number()?) } else { None };
                        Some((n, d))
                    }) {
                        Some((n, d)) if n > 0 && d != Some(0) => (n, d.unwrap_or_else(|| default_tuplet_den(n))),
                        Some(_) => {
                            self.arg_error(&a, "a tuplet's ratio cannot be zero").code(E0202);
                            (3, 2)
                        }
                        None => {
                            self.arg_error(&a, "expected a ratio like `3:2` (three in the time of two) or a number like `3`");
                            (3, 2)
                        }
                    },
                    None => (3, 2),
                };
                let unit = call.named("unit").cloned().and_then(|a| self.sub(&a, |p| p.duration()));
                let inner = self.music_of(written, &mut call, start, "#tuplet(3:2)[c8 d e]")?;
                return Some(Item::Tuplet { num, den, unit, items: inner, span: self.sp(start) });
            }
            "grace" | "acciaccatura" | "appoggiatura" => {
                let mut slash = name == "acciaccatura";
                if let Some(a) = call.named("slash").cloned() {
                    slash = self.bool_arg(&a).unwrap_or(slash);
                }
                let inner = self.music_of(written, &mut call, start, "#grace[d16 e]")?;
                return Some(Item::Grace { items: inner, slash });
            }
            "line" => {
                let spec = self.line_spec(&call)?;
                let id = call.span_id.clone().or_else(|| call.named("id").map(|a| a.text.clone()));
                Command::LineOpen { id, spec, here: false }
            }
            "endline" => Command::LineClose(call.span_id.clone().or_else(|| call.get(0, "id").map(|a| a.text.clone()))),
            "vline" => Command::VLine(self.vline_spec(&call)?),
            "<" => Command::HairpinCresc(call.span_id.clone()),
            ">" => Command::HairpinDim(call.span_id.clone()),
            "!" => Command::HairpinEnd(call.span_id.clone()),
            "cresc" | "dim" => {
                let id = call.span_id.clone().or_else(|| call.named("id").map(|a| a.text.clone()));
                let mut spec = self.cresc_spec(&call)?;
                spec.word = call.preset.as_ref().map_or(written, |p| &p.written).to_string();
                Command::Cresc { cresc: name == "cresc", id, spec: Box::new(spec) }
            }
            "key" => {
                let Some(a) = call.get(0, "tonic").cloned() else {
                    self.error(start, "expected a key").code(E0008).help("e.g. `#key(D)` (D major), `#key(fs)` (F♯ minor), `#key(d lydian)` or `#key(none)`");
                    return None;
                };
                if matches!(a.text.as_str(), "none" | "open" | "atonal") {
                    Command::KeyNone
                } else {
                    // `#key(d, major)`; `#key(d major)` is accepted too. Without a mode the
                    // letter's case gives it: `#key(D)` is D major, `#key(d)` D minor.
                    let parsed = self.sub(&a, |p| {
                        let upper = p.peek().filter(|c| matches!(c, 'A'..='G'));
                        if let Some(c) = upper {
                            // Read the tonic as the lowercase note name (the source is a
                            // copy here, which `sub` puts back).
                            let mut s = p.src.to_string();
                            s.replace_range(p.pos..p.pos + 1, &c.to_ascii_lowercase().to_string());
                            p.src = Rc::from(s);
                        }
                        let saved = p.drum_lines.take();
                        let t = p.pitch();
                        p.drum_lines = saved;
                        p.skip_inline_ws();
                        let ms = p.pos;
                        let w = p.ident();
                        Some((t?, upper.is_some(), if w.is_empty() { None } else { Some((w, ms)) }))
                    });
                    let Some((tonic, upper, inline_mode)) = parsed else {
                        self.arg_error(&a, format!("`{}` is not a key: write the tonic like a note, e.g. `D` (major), `d` (minor), `Fs`, `bf`", a.text));
                        return None;
                    };
                    let mode_arg = call.get(1, "mode").cloned();
                    let word = inline_mode.map(|(w, _)| w).or(mode_arg.as_ref().map(|m| m.text.clone()));
                    let mode = match word {
                        None if upper => Mode::Major,
                        None => Mode::Minor,
                        Some(w) => match Mode::parse(&w) {
                            Some(m) => m,
                            None => {
                                let target = mode_arg.unwrap_or(a);
                                self.arg_error(&target, format!("unknown mode `{w}`")).help("expected major, minor, dorian, phrygian, lydian, mixolydian, locrian");
                                Mode::Major
                            }
                        },
                    };
                    Command::Key { tonic, mode }
                }
            }
            "meter" => {
                let Some(a) = call.get(0, "meter").cloned() else {
                    self.error(start, "expected a time signature").code(E0008).help("e.g. `#meter(3/4)`, `#meter(2+3/8)`, `#meter(common)`");
                    return None;
                };
                let ts = match a.text.as_str() {
                    "common" | "C" => Some(TimeSpec::Common),
                    "cut" | "C|" => Some(TimeSpec::Cut),
                    "none" => Some(TimeSpec::None),
                    _ => self.sub(&a, |p| p.time_fraction()),
                };
                match ts {
                    Some(TimeSpec::Fraction(_, d)) | Some(TimeSpec::Additive(_, d)) if !d.is_power_of_two() || d > 128 => {
                        self.arg_error(&a, format!("time signature denominator {d} is not a note value (1, 2, 4, 8, 16, 32, 64)"));
                        return None;
                    }
                    Some(ts) => Command::Time(ts),
                    None => {
                        self.arg_error(&a, "expected a time signature like `3/4`, `6/8`, `2+3/8`, `common`, `cut` or `none`");
                        return None;
                    }
                }
            }
            "clef" => {
                let Some(a) = call.get(0, "name").cloned() else {
                    self.error(start, "expected a clef").code(E0008).help("e.g. `#clef(bass)`");
                    return None;
                };
                if a.text != "auto" && crate::instruments::ClefKind::parse(&a.text).is_none() {
                    self.arg_error(&a, format!("unknown clef `{}`", a.text)).help("expected treble, bass, alto, tenor, treble_8, bass_8, percussion, … or auto");
                    return None;
                }
                Command::Clef(a.text)
            }
            "instrument-change" => self.instrument_change(&call, start)?,
            "tempo" => {
                let mut tp = TempoSpec { text: None, beat: None, bpm: None, paren: false, scope: self.scope };
                for a in call.args.clone() {
                    match a.name.as_deref() {
                        None if a.quoted => {
                            self.arg_error(&a, "text goes in brackets, not parentheses").code(E0005).help(format!("write the text as content: `#{written}[{}]`", a.text));
                            tp.text = Some(a.text);
                        }
                        None | Some("metronome") => match self.sub(&a, |p| p.metronome()) {
                            Some((beat, bpm)) => {
                                tp.beat = Some(beat);
                                tp.bpm = Some(bpm);
                            }
                            None => {
                                self.arg_error(&a, "expected a metronome mark like `4=120`, `4.=60` or `2=80-88`");
                            }
                        },
                        Some("text") => {
                            let t = a.text.trim_matches('"').to_string();
                            self.arg_error(&a, "text goes in brackets, not parentheses").code(E0005).help(format!("write the text as content: `#{written}[{t}]`"));
                            tp.text = Some(a.text);
                        }
                        Some("beat") => match self.sub(&a, |p| p.duration()) {
                            Some(d) => tp.beat = Some(d),
                            None => {
                                self.arg_error(&a, "expected a note value like `4` or `4.`");
                            }
                        },
                        Some("bpm") => tp.bpm = Some(a.text),
                        Some("parens") => tp.paren = self.bool_arg(&a).unwrap_or(false),
                        _ => {}
                    }
                }
                if let Some(Content::Text(t)) = call.body.take() {
                    tp.text = Some(t);
                }
                if tp.bpm.is_some() && tp.beat.is_none() {
                    tp.beat = Some(Duration { log: 3, dots: 0 });
                }
                if tp.beat.is_some() && tp.bpm.is_none() {
                    self.error(start, "a metronome mark needs `bpm:` as well as `beat:`").code(E0008);
                    tp.beat = None;
                }
                if tp.text.is_none() && tp.beat.is_none() {
                    self.error(start, "expected `#tempo[Allegro]`, `#tempo(4=120)` or `#tempo(4=120)[Allegro]`").code(E0008);
                    return None;
                }
                tp.paren &= tp.beat.is_some();
                Command::Tempo(tp)
            }
            "partial" => {
                let d = call.get(0, "length").cloned().and_then(|a| self.sub(&a, |p| p.duration()));
                match d {
                    Some(d) => Command::Partial(d),
                    None => {
                        self.error(start, "expected a note value").code(E0008).help(format!("e.g. `#{written}(4)` for a quarter-note pickup"));
                        return None;
                    }
                }
            }
            "bar-length" => {
                let arg = call.get(0, "length").cloned();
                let len = arg.as_ref().and_then(|a| {
                    if a.text.contains('/') {
                        self.sub(a, |p| p.time_fraction()).and_then(|t| match t {
                            TimeSpec::Fraction(n, d) => Some((n, d)),
                            TimeSpec::Additive(g, d) => Some((g.iter().sum(), d)),
                            _ => None,
                        })
                    } else {
                        // A note value: 2^(dots+1) - 1 of its smallest dot.
                        self.sub(a, |p| p.duration()).map(|d| {
                            let dots = d.dots.min(4) as u32;
                            (((1 << (dots + 1)) - 1) * 2, (1u32 << d.log) << dots)
                        })
                    }
                });
                match len {
                    Some((n, d)) if n > 0 && d.is_power_of_two() && d <= 1024 => Command::BarLength(n, d),
                    _ => {
                        match &arg {
                            Some(a) => self.arg_error(a, format!("`{}` is not the length of a bar", a.text)),
                            None => self.error(start, "expected the length of the bar").code(E0008),
                        }
                        .help(format!("e.g. `#{written}(5/4)` or `#{written}(2.)`"));
                        return None;
                    }
                }
            }
            "transpose" => {
                match call.get(0, "pitch").map(|a| a.text.as_str()) {
                    Some(w @ ("written" | "concert")) => Command::Transpose(w.to_string()),
                    _ => {
                        self.error(start, "expected `#transpose(written)` or `#transpose(concert)`").code(E0008);
                        return None;
                    }
                }
            }
            "markup" => {
                // `#markup(options)[content]`: parentheses hold options only.
                if let Some(a) = call.positional(0).cloned() {
                    let shown = if a.quoted { format!("\"{}\"", a.text) } else { a.text.clone() };
                    self.arg_error(&a, "text goes in brackets, not parentheses").code(E0005).help(format!("write `#{written}[{}]`, or `c4^{shown}` for plain text", a.text));
                }
                let text = match &call.body {
                    Some(Content::Text(t)) if !t.trim().is_empty() => t.clone(),
                    _ => {
                        if call.positional(0).is_none() {
                            self.error(start, format!("`#{written}` needs text in brackets")).code(E0005).help(format!("e.g. `#{written}[_dolce_]`, or plain text with `c4^\"dolce\"`"));
                        }
                        return None;
                    }
                };
                let mut m = self.markup_options(&call, text);
                m.markup = true;
                Command::Markup(m)
            }
            "mark" => {
                let enclosure = match call.named("enclosure").cloned() {
                    Some(a) if matches!(a.text.as_str(), "box" | "circle" | "none") => Some(a.text),
                    Some(a) => {
                        self.arg_error(&a, format!("unknown enclosure `{}`", a.text)).help("expected box, circle or none");
                        None
                    }
                    None => None,
                };
                let label = self.content_text(&call, written, "label").filter(|t| !t.is_empty());
                Command::Rehearsal { label, enclosure, scope: self.scope }
            }
            "volta" => {
                let label = match (&call.body, call.get(0, "number")) {
                    (Some(Content::Text(t)), _) => t.clone(),
                    (_, Some(a)) if !a.quoted && a.text.chars().all(|c| c.is_ascii_digit()) => format!("{}.", a.text),
                    (_, Some(a)) => {
                            let a = a.clone();
                            let t = a.text.trim_matches('"').to_string();
                            self.arg_error(&a, "the ending number is a whole number").help(format!("write a number as `#{written}(2)`, and a label as content, `#{written}[{t}]`"));
                            a.text
                        }
                    _ => {
                        self.error(start, "expected an ending number or label").code(E0008).help("`#volta(1)` or `#volta[1.–3.]`");
                        return None;
                    }
                };
                Command::Volta(label)
            }
            "ottava" => {
                let a = call.get(0, "octaves");
                let auto = a.is_some_and(|a| a.text == "auto");
                let n = a.and_then(|a| a.text.parse::<i8>().ok());
                match n {
                    _ if auto => Command::OttavaAuto,
                    Some(n) if (-2..=2).contains(&n) => Command::Ottava(n),
                    _ => {
                        self.error(start, "expected `#ottava(1)` (8va), `#ottava(-1)` (8vb), `#ottava(2)` (15ma), `#ottava(0)` (end) or `#ottava(auto)`").code(E0008);
                        return None;
                    }
                }
            }
            "tab" => {
                let mut show = None;
                let mut rhythms = None;
                if let Some(a) = call.get(0, "show").cloned() {
                    if matches!(a.text.as_str(), "both" | "notation" | "tab") {
                        show = Some(a.text);
                    } else {
                        self.arg_error(&a, format!("unknown `show` value `{}`", a.text)).help("expected both, notation or tab");
                    }
                }
                if let Some(a) = call.named("rhythms").cloned() {
                    match a.text.as_str() {
                        "auto" => rhythms = Some("auto".to_string()),
                        "on" | "true" | "show" => rhythms = Some("on".to_string()),
                        "off" | "false" | "hide" => rhythms = Some("off".to_string()),
                        other => {
                            self.arg_error(&a, format!("unknown `rhythms` value `{other}`")).help("expected auto, on or off");
                        }
                    }
                }
                Command::Tab { show, rhythms }
            }
            "tuning" => {
                let preset = call.get(0, "preset").map(|a| a.text.clone()).filter(|_| call.named("strings").is_none());
                let strings = call.named("strings").map(|a| a.text.clone());
                if preset.is_none() && strings.is_none() {
                    self.error(start, "expected `#tuning(preset: drop-d)` or `#tuning(strings: \"D2 A2 D3 G3 B3 E4\")`, with every string from the lowest up").code(E0008);
                    return None;
                }
                Command::Tuning { preset, strings, span: self.sp(start) }
            }
            "capo" => match call.get(0, "fret").and_then(|a| a.text.parse::<u8>().ok()) {
                Some(n) if n <= 24 => Command::Capo(n),
                _ => {
                    self.error(start, "expected the capo's fret").code(E0008).help("`#capo(fret: 2)`, or `#capo(fret: 0)` to take it off");
                    return None;
                }
            },
            "position" => match (call.named("fret").map(|a| a.text.clone()), call.positional(0).map(|a| a.text.clone())) {
                (Some(t), _) if t == "auto" => Command::Position(None),
                (Some(t), _) if t.parse::<u8>().is_ok() => Command::Position(t.parse().ok()),
                (None, Some(t)) if t == "auto" => Command::Position(None),
                (None, Some(t)) if matches!(t.as_str(), "half" | "thumb") => Command::PositionMark { label: t, fret: None, scope: self.scope },
                (None, Some(t)) if t.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)) => Command::PositionMark { fret: t.parse().ok(), label: t, scope: self.scope },
                _ => {
                    self.error(start, "expected a position or a fret").code(E0008).help("`#position(3)`, `#position(half)`, `#position(thumb)`, or `#position(fret: 5)` to steer the fret choice only");
                    return None;
                }
            },
            "extension" => {
                let Some(a) = call.get(0, "note").cloned() else {
                    self.error(start, "expected a note or `auto`").code(E0008).help("`#extension(d)` sets the string to D, and `#extension(auto)` places the changes");
                    return None;
                };
                let text = a.text.to_ascii_lowercase();
                if text != "auto" && crate::extension::note(&text).is_none() {
                    self.arg_error(&a, format!("an extension cannot be set to `{}`", a.text)).help("the settings are e, ef, d, df, c and b, or `auto`");
                    return None;
                }
                let placement = match self.one_of(&call, "placement", &["above", "below"]).as_deref() {
                    Some("above") => Placement::Above,
                    Some(_) => Placement::Below,
                    None => Placement::Auto,
                };
                Command::Extension(Markup { text, role: crate::extension::ROLE, placement, scope: self.scope, ..Markup::default() })
            }
            "fingering" => {
                let text = match &call.body {
                    Some(Content::Text(t)) if !t.trim().is_empty() => t.clone(),
                    _ => {
                        self.error(start, format!("`#{written}` needs text in brackets")).code(E0005).help(format!("e.g. `c4-#{written}[♭4]`, or the shorthand `c4-3`"));
                        return None;
                    }
                };
                let mut f = Fingering { span: self.sp(start), scope: self.scope, ..Fingering::default() };
                let mut rest = Call::default();
                for a in call.args.iter().cloned() {
                    match a.name.as_deref() {
                        Some("placement") => match a.text.as_str() {
                            "above" => f.placement = Placement::Above,
                            "below" => f.placement = Placement::Below,
                            "auto" => f.placement = Placement::Auto,
                            "left" => f.side = Some("left"),
                            "right" => f.side = Some("right"),
                            v => {
                                self.arg_error(&a, format!("unknown placement `{v}`")).help("expected auto, above, below, left or right");
                            }
                        },
                        Some("editorial") => f.editorial = self.bool_arg(&a).unwrap_or(false),
                        Some("shift") => {
                            if self.bool_arg(&a).unwrap_or(false) {
                                f.shifts = vec![0];
                            }
                        }
                        _ => rest.args.push(a),
                    }
                }
                let mut m = self.markup_options(&rest, text);
                m.markup = true;
                m.role = "fingering";
                f.text = Some(m);
                Command::Fingering(f)
            }
            "fingering-diagram" => {
                let holes = call.get(0, "holes").map(|a| a.text.clone());
                let direction = self.one_of(&call, "direction", &["auto", "vertical", "horizontal"]).unwrap_or_default();
                let placement = match self.one_of(&call, "placement", &["above", "below"]).as_deref() {
                    Some("above") => Placement::Above,
                    Some(_) => Placement::Below,
                    None => Placement::Auto,
                };
                Command::Fingering(Fingering { diagram: Some((holes, direction)), placement, span: self.sp(start), scope: self.scope, ..Fingering::default() })
            }
            "rh" | "lh" | "hand" => {
                let written = if name == "hand" { call.get(0, "hand").map(|a| a.text.clone()) } else { Some(name.to_string()) };
                let right = match written.as_deref() {
                    Some("right" | "r" | "rh") => true,
                    Some("left" | "l" | "lh") => false,
                    _ => {
                        self.error(start, "expected `right` or `left`").code(E0008).help("`#hand(right)`, or the shorthands `rh` and `lh`");
                        return None;
                    }
                };
                let mut notes = None;
                if let Some(a) = call.named("notes").cloned() {
                    notes = a.text.trim().parse::<u8>().ok().filter(|n| *n > 0);
                    if notes.is_none() {
                        self.arg_error(&a, "expected a number of notes, 1 or more").help("how many notes of the chord the hand takes: `<c e g>2 #rh(notes: 1)`");
                        return None;
                    }
                }
                Command::Hand { right, notes, scope: self.scope }
            }
            "pedals" => {
                let mut spec = PedalSpec { scope: self.scope, span: self.sp(start), ..PedalSpec::default() };
                if let Some(a) = call.get(0, "pedals").cloned() {
                    if !a.quoted && a.text == "auto" {
                        spec.auto = true;
                    } else {
                        match parse_pedals(&a.text) {
                            Ok(p) => spec.pedals = p,
                            Err(e) => {
                                self.arg_error(&a, e).code(E0205).help("spell pedals like notes, `#pedals(\"d cs bf | ef f g a\")`, or write `#pedals(auto)`");
                                return None;
                            }
                        }
                    }
                }
                for (key, allowed) in [("show", &["diagram", "names", "none"][..]), ("enclosure", &["none", "box", "circle"][..]), ("placement", &["between", "above", "below"][..])] {
                    if let Some(a) = call.named(key).cloned() {
                        if allowed.contains(&a.text.as_str()) {
                            let v = Some(a.text.clone());
                            match key {
                                "show" => spec.show = v,
                                "enclosure" => spec.enclosure = v,
                                _ => spec.placement = v,
                            }
                        } else {
                            self.arg_error(&a, format!("unknown `{key}` value `{}`", a.text)).help(format!("expected {}", allowed.join(", ")));
                        }
                    }
                }
                spec.text = match &call.body {
                    Some(Content::Text(t)) if !t.trim().is_empty() => Some(t.clone()),
                    _ => None,
                };
                if spec.pedals.is_empty() && !spec.auto && spec.text.is_none() {
                    self.error(start, "expected the pedals").code(E0205).help("`#pedals(\"d cs bf | ef f g a\")` for a full setting, `#pedals(\"fs\")` for a change, or `#pedals(auto)`");
                    return None;
                }
                Command::Pedals(spec)
            }
            "levers" => {
                let mut spec = LeverSpec { scope: self.scope, ..LeverSpec::default() };
                let help = "spell strings like notes, `#levers(\"c d ef f g a bf\")` for a full setting, `#levers(\"fs4\")` for one string, or write `#levers(auto)`";
                let Some(a) = call.get(0, "levers").cloned() else {
                    self.error(start, "expected the levers").code(E0205).help(help);
                    return None;
                };
                if !a.quoted && a.text == "auto" {
                    spec.auto = true;
                } else {
                    match crate::levers::parse_levers(&a.text) {
                        Ok(l) => spec.levers = l,
                        Err(e) => {
                            self.arg_error(&a, e).code(E0205).help(help);
                            return None;
                        }
                    }
                }
                spec.show = self.one_of(&call, "show", &["diamonds", "names", "none"]);
                spec.placement = self.one_of(&call, "placement", &["between", "above", "below"]);
                Command::Levers(spec)
            }
            "salzedo" => {
                let names = || crate::salzedo::HARP_SIGNS.iter().map(|s| s.name).collect::<Vec<_>>().join(", ");
                let Some(a) = call.get(0, "sign").cloned() else {
                    self.error(start, "expected the sign").code(E0008).help(format!("`#salzedo(thunder)`; the signs are {}", names()));
                    return None;
                };
                let Some(sign) = crate::salzedo::harp_sign(&a.text) else {
                    self.arg_error(&a, format!("unknown harp sign `{}`", a.text)).help(format!("expected {}", names()));
                    return None;
                };
                let place = match self.one_of(&call, "placement", &["above", "below", "between"]).as_deref() {
                    Some("above") => SignPlace::Above,
                    Some("below") => SignPlace::Below,
                    Some(_) => SignPlace::Between,
                    None => sign.place,
                };
                Command::Articulation(Articulation::Harp(sign, place))
            }
            "registration" => {
                let mut lines: Vec<String> = vec![];
                for (key, label) in ORGAN_DIVISIONS {
                    if let Some(a) = call.named(key) {
                        self.typst_markup_arg(TypstKind::Text, a);
                        lines.push(format!("*{label}* {}", organ_value(a)));
                    }
                }
                if let Some(a) = call.named("couplers") {
                    let list = organ_list(a);
                    if !list.is_empty() {
                        lines.push(list.iter().map(|c| typst_text(&coupler_text(c))).collect::<Vec<_>>().join(", "));
                    }
                }
                if lines.is_empty() {
                    self.error(start, "expected at least one division").code(E0206).help("e.g. `#registration(sw: \"Gedackt 8'\", gt: \"Principal 8'\", ped: \"Subbass 16'\")`");
                    return None;
                }
                let enclosure = self.one_of(&call, "enclosure", &["none", "box"]);
                let place = self.one_of(&call, "placement", &["auto", "staff", "system"]);
                // One block, whose baseline is its first line's. (The breaks go on
                // lines of their own, so that a comment in a value ends there.)
                let text = format!("#box[{}\n]", lines.join(&format!("\n{LINE_BREAK}\n")));
                Command::TextHere(vec![Markup { text, markup: true, placement: Placement::Above, system: Some(false), scope: self.scope, role: "registration", enclosure, place, ..Markup::default() }])
            }
            "manual" => {
                let Some(a) = call.get(0, "division").cloned() else {
                    self.error(start, "expected a division").code(E0206).help("e.g. `#manual(gt)` or `#manual(sw)`");
                    return None;
                };
                let label = ORGAN_DIVISIONS.iter().find(|(k, _)| *k == a.text).map(|(_, l)| *l);
                let text = match (&call.body, label) {
                    (Some(Content::Text(t)), _) if !t.trim().is_empty() => t.clone(),
                    (_, Some(l)) => typst_text(l),
                    (_, None) => {
                        self.arg_error(&a, format!("unknown division `{}`", a.text)).code(E0206).help(format!("expected {}, or give the text: `#manual({})[Récit]`", ORGAN_DIVISIONS.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", "), a.text));
                        return None;
                    }
                };
                let mut m = Markup { text, markup: true, placement: Placement::Above, system: Some(false), scope: self.scope, role: "manual", ..Markup::default() };
                self.organ_placement(&call, &mut m);
                Command::TextHere(vec![m])
            }
            "stops" => {
                let text = match &call.body {
                    Some(Content::Text(t)) if !t.trim().is_empty() => t.clone(),
                    _ => {
                        let mut parts: Vec<String> = vec![];
                        for s in call.named("add").map(organ_list).unwrap_or_default() {
                            parts.push(format!("\\+ {}", typst_text(&footages(&s))));
                        }
                        for s in call.named("off").map(organ_list).unwrap_or_default() {
                            parts.push(format!("− {}", typst_text(&footages(&s))));
                        }
                        if parts.is_empty() {
                            self.error(start, "expected stops to add or take off").code(E0206).help("e.g. `#stops(add: \"Trumpet 8'\", off: \"Mixture\")`, or text: `#stops[Gen. 4]`");
                            return None;
                        }
                        let mut t = parts.join(" ");
                        if let Some(d) = call.named("division").cloned() {
                            match ORGAN_DIVISIONS.iter().find(|(k, _)| *k == d.text) {
                                Some((_, l)) => t = format!("{}: {t}", typst_text(l)),
                                None => {
                                    self.arg_error(&d, format!("unknown division `{}`", d.text)).code(E0206).help(format!("expected {}", ORGAN_DIVISIONS.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ")));
                                }
                            }
                        }
                        t
                    }
                };
                let mut m = Markup { text, markup: true, placement: Placement::Above, system: Some(false), scope: self.scope, role: "stops", ..Markup::default() };
                self.organ_placement(&call, &mut m);
                Command::TextHere(vec![m])
            }
            "drawbars" => {
                let Some(a) = call.get(0, "setting").cloned() else {
                    self.error(start, "expected the drawbar setting").code(E0206).help("e.g. `#drawbars(\"88 8000 000\")`");
                    return None;
                };
                let manual = match call.named("manual").cloned() {
                    None => "upper".to_string(),
                    Some(m) if matches!(m.text.as_str(), "upper" | "lower" | "pedal") => m.text,
                    Some(m) => {
                        self.arg_error(&m, format!("unknown manual `{}`", m.text)).code(E0206).help("expected upper, lower or pedal");
                        return None;
                    }
                };
                let want = if manual == "pedal" { 2 } else { 9 };
                let compact: String = a.text.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
                let digits: Vec<u8> = compact.chars().filter_map(|c| c.to_digit(10).map(|d| d as u8)).collect();
                if digits.len() != compact.chars().count() || digits.len() != want || digits.iter().any(|d| *d > 8) {
                    let shape = if want == 9 { "nine digits 0–8, such as `\"88 8000 000\"`" } else { "two digits 0–8 for the pedal, such as `\"53\"`" };
                    self.arg_error(&a, format!("`{}` is not a drawbar setting", a.text)).code(E0206).help(format!("expected {shape}"));
                    return None;
                }
                let show = match call.named("show").cloned() {
                    Some(v) if matches!(v.text.as_str(), "diagram" | "numbers" | "both") => Some(v.text),
                    Some(v) => {
                        self.arg_error(&v, format!("unknown `show` value `{}`", v.text)).help("expected diagram, numbers or both");
                        None
                    }
                    None => None,
                };
                Command::Drawbars(DrawbarSpec { digits, manual, show, scope: self.scope, tweak: None })
            }
            "stop-jamb" => {
                let knobs = |a: &Arg, label: fn(&str) -> String| -> Vec<StopKnob> {
                    let knob = |s: String| match s.strip_prefix('+') {
                        Some(l) => StopKnob { label: label(l.trim()), drawn: true },
                        None => StopKnob { label: label(&s), drawn: false },
                    };
                    organ_list(a).into_iter().map(knob).filter(|k| !k.label.is_empty()).collect()
                };
                let mut divisions = vec![];
                for (key, _) in ORGAN_DIVISIONS {
                    let list = call.named(key).map(|a| knobs(a, footages)).unwrap_or_default();
                    if !list.is_empty() {
                        divisions.push((*key, list));
                    }
                }
                if divisions.is_empty() {
                    self.error(start, "expected the stops of at least one division").code(E0206).help("list every stop, with `+` before those drawn: `#stop-jamb(sw: \"+Gedackt 8', Oboe 8'\", ped: \"+Subbass 16'\")`");
                    return None;
                }
                let couplers = call.named("couplers").map(|a| knobs(a, coupler_text)).unwrap_or_default();
                let placement = self.one_of(&call, "placement", &["auto", "staff", "system"]);
                Command::StopJamb(StopJambSpec { divisions, couplers, placement, scope: self.scope, tweak: None })
            }
            "8va" => Command::Ottava(1),
            "8vb" => Command::Ottava(-1),
            "15ma" => Command::Ottava(2),
            "loco" => Command::Ottava(0),
            "autobeam" => {
                match call.get(0, "on").cloned() {
                    Some(a) => Command::AutoBeam(self.bool_arg(&a)?),
                    None => {
                        self.error(start, "expected `#autobeam(on)` or `#autobeam(off)`").code(E0008);
                        return None;
                    }
                }
            }
            "beamgroups" => {
                let mut groups = BeamGroups::default();
                if let Some(a) = call.get(0, "groups").cloned() {
                    groups.base = self.beam_group_list(&a, "3+3+2")?;
                }
                for value in BeamGroups::VALUES {
                    if let Some(a) = call.named(value).cloned() {
                        let list = self.beam_group_list(&a, "4")?;
                        groups.by_value.push((value.parse().ok()?, list));
                    }
                }
                if call.args.is_empty() {
                    self.error(start, "expected beat groups like `#beamgroups(3+3+2)`, `#beamgroups(8: 6, 16: 4)` or `#beamgroups(default)`").code(E0008);
                    return None;
                }
                Command::BeamGroups(groups)
            }
            "barline" => {
                let kind = match call.get(0, "kind").cloned() {
                    None => BarType::Single,
                    Some(a) => match a.text.trim() {
                        "single" | "|" => BarType::Single,
                        "double" | "||" => BarType::Double,
                        "final" | "|." => BarType::Final,
                        "dashed" | "|!" => BarType::Dashed,
                        "repeat-start" | "|:" => BarType::RepeatStart,
                        "repeat-end" | ":|" => BarType::RepeatEnd,
                        "repeat-both" | ":|:" => BarType::RepeatBoth,
                        other => {
                            let other = other.to_string();
                            self.arg_error(&a, format!("unknown barline `{other}`")).help("expected single, double, final, dashed, repeat-start, repeat-end or repeat-both");
                            BarType::Single
                        }
                    },
                };
                return Some(Item::Bar { kind, span: self.sp(start) });
            }
            "bar-number" => Command::BarNumber,
            "only" => {
                let parts = match call.named("in").cloned() {
                    Some(a) => match a.text.as_str() {
                        "parts" | "part" => true,
                        "score" => false,
                        other => {
                            let other = other.to_string();
                            self.arg_error(&a, format!("unknown output `{other}`")).help("expected score or parts");
                            return None;
                        }
                    },
                    None => {
                        self.error(start, "`#only` needs the output it applies to").code(E0112).help("`#only(in: parts)[…]` or `#only(in: score)[…]`");
                        return None;
                    }
                };
                let items = self.music_of(written, &mut call, start, "#only(in: parts)[#break]")?;
                if items.iter().any(|i| !matches!(i, Item::Cmd { .. })) {
                    self.error(start, "only commands can go in `#only[…]`").code(E0112).note("notes and rests would make the score and the parts different lengths");
                    return None;
                }
                return Some(Item::Only { parts, items, span: self.sp(start) });
            }
            "cue" => {
                let Some(pa) = call.positional(0).or_else(|| call.named("part")).cloned() else {
                    self.error(start, "`#cue` needs the part to cue").code(E0111).help("`#cue(@oboe)[R*2]`");
                    return None;
                };
                if pa.name.is_some() {
                    let t = pa.text.trim_start_matches('@').to_string();
                    self.arg_error(&pa, "expected the part to cue first").code(E0111).help(format!("write `#cue(@{t})`"));
                }
                let (part, part_span) = self.ref_arg(&pa, "#cue(@LABEL)[R*2]")?;
                let mut cue = CueSpec { part, part_span, staff: None, voice: None, overrides: vec![] };
                for a in call.args.clone() {
                    let Some(k) = a.name.clone() else { continue };
                    match k.as_str() {
                        "part" => {}
                        "staff" | "voice" => match a.text.parse::<u32>() {
                            Ok(n) if n >= 1 => {
                                if k == "staff" {
                                    cue.staff = Some(n)
                                } else {
                                    cue.voice = Some(n)
                                }
                            }
                            _ => {
                                self.arg_error(&a, format!("expected a {k} number counted from 1, e.g. `{k}: 2`"));
                            }
                        },
                        "articulations" | "ornaments" | "techniques" | "fermatas" | "dynamics" | "slurs" | "beams" | "tuplets" | "text" | "lyrics"
                        | "chord-symbols" | "grace-notes" | "lines" | "label-pitch" | "label-octave" => {
                            if let Some(b) = self.bool_arg(&a) {
                                cue.overrides.push((k, serde_json::Value::Bool(b)));
                            }
                        }
                        "octave" => match a.text.parse::<i64>() {
                            Ok(n) => cue.overrides.push((k, serde_json::Value::from(n))),
                            Err(_) => {
                                self.arg_error(&a, "expected a whole number of octaves, e.g. `octave: -1`");
                            }
                        },
                        "size" => match a.text.parse::<f64>() {
                            Ok(n) if n > 0.0 => cue.overrides.push((k, serde_json::Value::from(n))),
                            _ => {
                                self.arg_error(&a, "expected a size relative to normal notes, e.g. `size: 0.7`");
                            }
                        },
                        "label-staff-gap" | "label-gap" => match a.text.parse::<f64>() {
                            Ok(n) if n >= 0.0 => cue.overrides.push((k, serde_json::Value::from(n))),
                            _ => {
                                self.arg_error(&a, format!("expected a distance in staff spaces, e.g. `{k}: 1`"));
                            }
                        },
                        "label-placement" => match a.text.as_str() {
                            "stem" | "above" => cue.overrides.push((k, serde_json::Value::String(a.text.clone()))),
                            _ => {
                                self.arg_error(&a, format!("unknown cue label placement `{}`", a.text)).help("expected stem or above");
                            }
                        },
                        "clef-position" => match a.text.as_str() {
                            "before" | "after" => cue.overrides.push((k, serde_json::Value::String(a.text.clone()))),
                            _ => {
                                self.arg_error(&a, format!("unknown cue clef position `{}`", a.text)).help("expected before or after");
                            }
                        },
                        "end-label" => cue.overrides.push((k, serde_json::Value::String(a.text.clone()))),
                        "clef" => match a.text.as_str() {
                            "source" | "host" => cue.overrides.push((k, serde_json::Value::String(a.text.clone()))),
                            _ => {
                                self.arg_error(&a, format!("unknown cue clef `{}`", a.text)).help("expected source or host");
                            }
                        },
                        "transpose" => {
                            if crate::style::cue_transpose_valid(&a.text) {
                                cue.overrides.push((k, serde_json::Value::String(a.text.clone())));
                            } else {
                                self.arg_error(&a, format!("unknown cue transposition `{}`", a.text)).help("expected auto, host, concert, written, or an interval such as `-P8` or `M2`");
                            }
                        }
                        "label" => cue.overrides.push((k, serde_json::Value::String(a.text.clone()))),
                        _ => {}
                    }
                }
                let items = self.music_of(written, &mut call, start, "#cue(@oboe)[R*2]")?;
                return Some(Item::Cue { cue, items, span: self.sp(start) });
            }
            "cadenza" => {
                let mut spec = CadenzaSpec { pause: true, label: "cadenza".into() };
                if let Some(a) = call.named("pause").cloned() {
                    spec.pause = self.bool_arg(&a).unwrap_or(true);
                }
                if let Some(a) = call.named("label") {
                    spec.label = a.text.trim_matches('"').to_string();
                }
                let items = self.music_of(written, &mut call, start, "#cadenza[ c8 d e f g4 ]")?;
                return Some(Item::Cadenza { spec, items, span: self.sp(start) });
            }
            "bar-repeat" | "slashes" => {
                let count = |p: &mut Self, i: usize, key: &str| -> u32 {
                    match call.get(i, key).cloned() {
                        None => 1,
                        Some(a) => match a.text.parse::<u32>() {
                            Ok(n) if (1..=1000).contains(&n) => n,
                            _ => {
                                p.arg_error(&a, format!("`{key}` is a whole number, 1 or more")).help(format!("e.g. `#{written}({key}: 2)`"));
                                1
                            }
                        },
                    }
                };
                let span = self.sp(start);
                return Some(if name == "slashes" {
                    Item::Slashes { bars: count(self, 0, "bars"), span }
                } else {
                    let bars = count(self, 0, "bars");
                    // `times` is named only.
                    let times = count(self, usize::MAX, "times");
                    Item::BarRepeat { bars, times, span }
                });
            }
            "nobeam" => Command::NoBeam,
            "attacca" => Command::Attacca(self.content_text(&call, written, "text").filter(|t| !t.is_empty())),
            "segno" => Command::Segno,
            "coda" => Command::Coda,
            "ped" => Command::Pedal,
            "pedup" => Command::PedalUp,
            "break" => Command::Break,
            other => {
                // The command table lists it, but nothing here implements it.
                self.error(start, format!("internal error: `#{other}` is in the command table but not implemented")).code(E0999);
                return None;
            }
        };
        Some(self.cmd(cmd, start))
    }

    /// The options of `#markup(…)`: placement and layout options for Rastrum,
    /// the rest as Typst `text()` arguments.
    fn markup_options(&mut self, call: &Call, text: String) -> Markup {
        let mut m = Markup { text, scope: self.scope, ..Markup::default() };
        let mut args: Vec<String> = vec![];
        for a in call.args.iter().filter(|a| a.name.is_some()).cloned().collect::<Vec<_>>() {
            let k = a.name.as_deref().unwrap_or("");
            let v = a.text.as_str();
            match k {
                "placement" => match v {
                    "above" => m.placement = Placement::Above,
                    "below" => m.placement = Placement::Below,
                    "auto" => m.placement = Placement::Auto,
                    _ => {
                        self.arg_error(&a, format!("unknown placement `{v}`")).help("expected above, below or auto");
                    }
                },
                "system" => m.system = self.bool_arg(&a),
                "align" => match v {
                    "start" | "left" => m.anchor = "start",
                    "center" | "centre" | "middle" => m.anchor = "middle",
                    "end" | "right" => m.anchor = "end",
                    _ => {
                        self.arg_error(&a, format!("unknown alignment `{v}`")).help("expected start, center or end");
                    }
                },
                "size" => match parse_text_size(v) {
                    Some(sz) => m.size = Some(sz),
                    None => {
                        self.arg_error(&a, format!("expected a size like `11pt`, `4mm` or `1.2em`, found `{v}`"));
                    }
                },
                "style" => match v {
                    "italic" | "oblique" | "normal" => {
                        m.italic = Some(v != "normal");
                        args.push(format!("style: \"{v}\""));
                    }
                    _ => {
                        self.arg_error(&a, format!("unknown style `{v}`")).help("expected normal, italic or oblique");
                    }
                },
                "weight" if matches!(v, "bold" | "regular" | "normal") => {
                    m.bold = Some(v == "bold");
                    args.push(format!("weight: \"{}\"", if v == "normal" { "regular" } else { v }));
                }
                _ => {
                    // A Typst `text()` argument. Quote plain words where Typst wants a string.
                    let wants_string = matches!(k, "weight" | "font" | "lang" | "region" | "number-type");
                    let plain = !v.is_empty() && !v.starts_with(['(', '"']) && !v.starts_with(|c: char| c.is_ascii_digit());
                    let value = if a.quoted || (wants_string && plain) { typst_string(v) } else { v.to_string() };
                    self.typst_text_arg(&a, k, &value);
                    args.push(format!("{k}: {value}"));
                }
            }
        }
        m.args = args.join(", ");
        m
    }

    fn cmd(&self, cmd: Command, start: usize) -> Item {
        Item::Cmd { cmd, span: self.sp(start) }
    }

    /// `placement: above | below` of an organ mark.
    fn organ_placement(&mut self, call: &Call, m: &mut Markup) {
        if let Some(a) = call.named("placement").cloned() {
            match a.text.as_str() {
                "above" => m.placement = Placement::Above,
                "below" => m.placement = Placement::Below,
                other => {
                    self.arg_error(&a, format!("unknown placement `{other}`")).help("expected above or below");
                }
            }
        }
    }

    /// `n/d` or `a+b+…/d`.
    fn time_fraction(&mut self) -> Option<TimeSpec> {
        let mut nums = vec![];
        while let Some(n) = self.number() {
            nums.push(n);
            if !self.eat('+') {
                break;
            }
        }
        if nums.is_empty() || !self.eat('/') {
            return None;
        }
        let den = self.number()?;
        Some(if nums.len() == 1 { TimeSpec::Fraction(nums[0], den) } else { TimeSpec::Additive(nums, den) })
    }

    /// `4=120`, `4.=60`, `2 = 80-88`.
    fn metronome(&mut self) -> Option<(Duration, String)> {
        let d = self.duration()?;
        self.skip_inline_ws();
        if !self.eat('=') {
            return None;
        }
        self.skip_inline_ws();
        let s = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit() || c == '-' || c == '–' || c == '~' || c == '.') {
            self.bump();
        }
        let bpm = self.src[s..self.pos].trim_end_matches('.').to_string();
        (!bpm.is_empty()).then_some((d, bpm))
    }
}

/// One argument of a command call.
#[derive(Clone, Debug)]
struct Arg {
    name: Option<String>,
    /// Source range of the value (local to the current file).
    start: usize,
    end: usize,
    text: String,
    quoted: bool,
}

enum Content {
    Text(String),
    Music(Vec<Item>),
}

#[derive(Default)]
struct Call {
    args: Vec<Arg>,
    body: Option<Content>,
    /// `@name` after a hairpin command.
    span_id: Option<String>,
    /// The options that adjust the object, taken out of `args`.
    tweak: Tw,
    /// Options were written, if only `scale: 1`.
    options: bool,
    /// The `#let` whose options these are added to.
    preset: Option<Rc<Preset>>,
}

impl Call {
    /// A positional parameter, given by position or by name.
    fn get(&self, i: usize, name: &str) -> Option<&Arg> {
        self.named(name).or_else(|| self.positional(i))
    }
    fn positional(&self, i: usize) -> Option<&Arg> {
        self.args.iter().filter(|a| a.name.is_none()).nth(i)
    }
    fn named(&self, key: &str) -> Option<&Arg> {
        self.args.iter().find(|a| a.name.as_deref() == Some(key))
    }
}

/// The commands that `#let name = line.with(…)` works on.
pub const PRESET_COMMANDS: &[&str] = &["line", "vline", "cresc", "dim"];

/// A command with options of its own, `#let pressure = line.with(zigzag)`.
struct Preset {
    /// The command, and the name it was written by.
    command: String,
    written: String,
    tweak: Tw,
    spec: PresetSpec,
}

enum PresetSpec {
    Line(LineSpec),
    VLine(VLineSpec),
    Cresc(CrescSpec),
}

/// `11pt`, `4mm`, `1.2em` (a bare number is points).
fn parse_text_size(v: &str) -> Option<TextSize> {
    let v = v.trim();
    let num = |s: &str| s.trim().parse::<f64>().ok().filter(|n| *n > 0.0);
    if let Some(n) = v.strip_suffix("pt") {
        num(n).map(TextSize::Pt)
    } else if let Some(n) = v.strip_suffix("mm") {
        num(n).map(TextSize::Mm)
    } else if let Some(n) = v.strip_suffix("em") {
        num(n).map(TextSize::Em)
    } else {
        num(v).map(TextSize::Pt)
    }
}

/// Line bodies, `#line(dashed)`.
pub const LINE_STYLES: &[&str] = &["solid", "dashed", "dotted", "wavy", "zigzag", "double", "none"];
/// How `#cresc` and `#dim` are drawn.
pub const CRESC_FORMS: &[&str] = &["text", "hairpin"];
/// The line after *cresc.*.
pub const CRESC_STYLES: &[&str] = &["solid", "dashed", "dotted", "wavy", "zigzag", "none"];
/// The lines of a hairpin.
pub const HAIRPIN_STYLES: &[&str] = &["solid", "dashed", "dotted"];
/// Where *poco a poco* goes.
pub const POCO_PLACES: &[&str] = &["none", "start", "middle", "spread", "end"];
/// Caps at the ends of a line, `#line(end: arrow)`.
pub const LINE_CAPS: &[&str] = &["none", "arrow", "open-arrow", "hook", "hook-up", "hook-down", "bar"];
/// Caps of a vertical line, whose hooks bend toward the chord.
pub const VLINE_CAPS: &[&str] = &["none", "arrow", "open-arrow", "hook", "bar"];

/// Organ divisions: the key in `#registration(…)` and `#manual(…)`, and the
/// printed label.
pub const ORGAN_DIVISIONS: &[(&str, &str)] = &[("solo", "Solo"), ("echo", "Echo"), ("bomb", "Bomb."), ("sw", "Sw."), ("ch", "Ch."), ("pos", "Pos."), ("gt", "Gt."), ("ped", "Ped.")];

/// What stands between the lines of a registration's markup.
pub(crate) const LINE_BREAK: &str = "#linebreak()";

/// Harp pedals spelled like notes: `"d cs bf | ef f g a"`, `"fs cn"`.
/// Returns (step, alteration) pairs, C = 0.
pub fn parse_pedals(text: &str) -> Result<Vec<(u8, i8)>, String> {
    let mut out: Vec<(u8, i8)> = vec![];
    for w in text.split(|c: char| c.is_whitespace() || c == '|' || c == ',').filter(|w| !w.is_empty()) {
        let mut cs = w.chars();
        let step = match cs.next() {
            Some(c @ ('a'..='g' | 'A'..='G')) => [5u8, 6, 0, 1, 2, 3, 4][(c.to_ascii_lowercase() as u8 - b'a') as usize],
            _ => return Err(format!("`{w}` is not a pedal; the pedals are d c b e f g a")),
        };
        let alter = match cs.as_str() {
            "" => 0,
            acc => crate::pitch::parse_alter(acc).filter(|a| a.abs() <= 1).ok_or_else(|| format!("`{w}`: a harp pedal is flat, natural or sharp, not `{acc}`"))?,
        };
        if out.iter().any(|(s, _)| *s == step) {
            return Err(format!("the {} pedal is given twice", w[..1].to_ascii_uppercase()));
        }
        out.push((step, alter));
    }
    if out.is_empty() {
        return Err("no pedals given".into());
    }
    Ok(out)
}

/// Footages typeset: `8'` → 8′, `2 2/3'` → 2⅔′.
pub fn footages(s: &str) -> String {
    let s = s.replace("2 2/3'", "2⅔'").replace("1 3/5'", "1⅗'").replace("5 1/3'", "5⅓'").replace("10 2/3'", "10⅔'").replace("1 1/3'", "1⅓'").replace("1 1/7'", "1⅐'").replace("2/3'", "⅔'").replace("4/7'", "4⁄7'");
    let mut out = String::new();
    let mut prev_digit = false;
    for c in s.chars() {
        if c == '\'' && prev_digit {
            out.push('′');
        } else {
            out.push(c);
        }
        prev_digit = c.is_ascii_digit() || matches!(c, '⅔' | '⅗' | '⅓' | '⅐');
    }
    out
}

/// `Sw/Gt` → `Sw./Gt.`; anything not a division abbreviation stays.
fn coupler_text(c: &str) -> String {
    c.split('/')
        .map(|p| {
            let p = p.trim();
            let k = p.trim_end_matches('.').to_ascii_lowercase();
            ORGAN_DIVISIONS.iter().find(|(key, _)| *key == k).map(|(_, l)| l.to_string()).unwrap_or_else(|| footages(p))
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Plain text as Typst markup: a string expression, printed as it is.
fn typst_text(s: &str) -> String {
    format!("#{}", typst_string(s))
}

/// An organ value as markup: `[markup]` as it is, a string printed as written.
fn organ_value(a: &Arg) -> String {
    let t = a.text.trim();
    if !a.quoted && t.starts_with('[') && t.ends_with(']') {
        footages(&t[1..t.len() - 1])
    } else {
        typst_text(&footages(t))
    }
}

/// A list of stops or couplers: `"A, B"` or `("A", "B")`.
fn organ_list(a: &Arg) -> Vec<String> {
    let t = a.text.trim();
    let inner = if !a.quoted && t.starts_with('(') && t.ends_with(')') { &t[1..t.len() - 1] } else { t };
    inner.split(',').map(|x| x.trim().trim_matches('"').trim().to_string()).filter(|x| !x.is_empty()).collect()
}

/// A Typst string literal.
fn typst_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn articulation_named(name: &str) -> Option<Articulation> {
    Some(match name {
        "staccato" => Articulation::Staccato,
        "tenuto" => Articulation::Tenuto,
        "marcato" => Articulation::Marcato,
        "accent" => Articulation::Accent,
        "staccatissimo" => Articulation::Staccatissimo,
        "fermata" => Articulation::Fermata,
        "trill" => Articulation::Trill,
        "turn" => Articulation::Turn,
        "mordent" => Articulation::Mordent,
        "prall" => Articulation::Prall,
        "upbow" => Articulation::UpBow,
        "downbow" => Articulation::DownBow,
        "bellows-open" => Articulation::BellowsOpen,
        "bellows-close" => Articulation::BellowsClose,
        "harmonic" => Articulation::Harmonic,
        "open" => Articulation::Open,
        "stopped" => Articulation::Stopped,
        "snap" => Articulation::Snap,
        "breath" => Articulation::Breath,
        "retake" => Articulation::Retake,
        "caesura" => Articulation::Caesura,
        _ => return None,
    })
}

#[derive(Default)]
struct PartBody {
    staves: Vec<StaffDef>,
    implicit: StaffDef,
    implicit_voice: Vec<Item>,
    /// For each item of `implicit_voice`, the number of staves written before it.
    implicit_after: Vec<usize>,
}

/// True if `w` is a note name with accidentals only (`f`, `bf`, `cn`), so
/// never a bare command.
/// Length of a fingering sign at the start of `s`, or 0: digits (`3`,
/// `135`), `t` or `T` with any digits (`t`, `t1`), or one of the letters `h`,
/// `R`, `L`; a harmonica's hole with its breath (`4b`, `4d''`, `6bo`, `5ds`); an
/// accordion's chord button (`M`, `m`, `dim`) or a finger on its counter-bass row
/// (`c3`). It must end the word (`-tr` is not a fingering).
fn finger_sign_len(s: &str) -> usize {
    let b = s.as_bytes();
    let n = match b.first() {
        Some(c) if c.is_ascii_digit() => {
            let n = b.iter().take_while(|c| c.is_ascii_digit()).count();
            match b.get(n) {
                Some(b'b' | b'd') => {
                    let bends = b[n + 1..].iter().take_while(|c| **c == b'\'').count();
                    let mut n = n + 1 + bends;
                    for sign in [b'o', b's'] {
                        n += (b.get(n) == Some(&sign)) as usize;
                    }
                    n
                }
                _ => n,
            }
        }
        Some(b'm' | b'M') => 1,
        Some(b'd') if s.starts_with("dim") => 3,
        Some(b'c') if b.get(1).is_some_and(|c| (b'1'..=b'5').contains(c)) => 2,
        Some(b't' | b'T') => 1 + b[1..].iter().take_while(|c| c.is_ascii_digit()).count(),
        Some(b'h' | b'R' | b'L') => 1,
        _ => return 0,
    };
    match b.get(n) {
        // `-1x4`: the next finger of a chord.
        Some(b'x') if extended_finger(&s[n..]) => n,
        Some(c) if c.is_ascii_alphanumeric() || *c == b'.' => 0,
        _ => n,
    }
}

/// `s` starts with an extended finger, `x2`.
fn extended_finger(s: &str) -> bool {
    s.strip_prefix('x').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()) && finger_sign_len(r) > 0)
}

/// `s` starts with a fingering sign, after the `/` of a shift and the `x` of
/// an extension if it has them.
fn finger_ahead(s: &str) -> bool {
    let s = s.strip_prefix('/').unwrap_or(s);
    extended_finger(s) || finger_sign_len(s) > 0
}

/// Length of a run of plucking fingers at the start of `s`, or 0: the
/// letters `p i m a c` (and `e`, `x` for the little finger), or digits 1–5.
fn pluck_len(s: &str) -> usize {
    let b = s.as_bytes();
    let n = b.iter().take_while(|c| matches!(c, b'p' | b'i' | b'm' | b'a' | b'c' | b'e' | b'x' | b'1'..=b'5')).count();
    match b.get(n) {
        Some(c) if c.is_ascii_alphanumeric() => 0,
        _ => n,
    }
}

fn is_pitch_word(w: &str) -> bool {
    w.starts_with(|c| matches!(c, 'a'..='g')) && (w.len() == 1 || crate::pitch::is_accidental(&w[1..]))
}

fn default_tuplet_den(num: u32) -> u32 {
    // Largest power of two below `num` (3→2, 5→4, 6→4, 7→4, 9→8); 2→3 (duplet in compound time).
    if num == 2 {
        return 3;
    }
    let mut d = 1;
    while d * 2 < num {
        d *= 2;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(src: &str) -> Vec<Item> {
        let (doc, diags, _) = parse(src);
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        doc.parts[0].staves[0].voices[0].clone()
    }

    fn markups(items: &[Item]) -> Vec<Markup> {
        items.iter().filter_map(|i| match i { Item::Cmd { cmd: Command::Markup(m), .. } => Some(m.clone()), _ => None }).collect()
    }

    fn error_messages(src: &str) -> Vec<String> {
        let (_, diags, _) = parse(src);
        diags.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect()
    }

    #[test]
    fn accidentals_are_letters() {
        let alters = |src: &str| -> Vec<Option<i8>> {
            let (doc, d, _) = parse(src);
            assert!(d.iter().all(|d| !d.is_error()), "{src}: {d:?}");
            doc.parts[0].staves[0].voices[0].iter().filter_map(|i| if let Item::Note { pitch, .. } = i { Some(pitch.alter) } else { None }).collect()
        };
        assert_eq!(alters("#part(violin)[ c cs css csss | f ff fff ffff | bf an fs!8 ff?' | cs4 ff-ff ff4-fff ]"), [None, Some(1), Some(2), Some(3), None, Some(-1), Some(-2), Some(-3), Some(-1), Some(0), Some(1), Some(-1), Some(1), Some(-1), Some(-1)]);
        // `ff` is a dynamic in a line of dynamics, and a spacer needs a space.
        let (doc, d, _) = parse("#part(violin)[ #dynamics[ s2 ff | s1-ff ] c s4 ]");
        assert!(d.is_empty(), "{d:?}");
        assert!(format!("{doc:?}").matches("Dynamic(\"ff\")").count() == 2);
        // Four are too many, and sharps do not mix with flats.
        for bad in ["cssss", "bffff", "c####", "csf", "cns", "cat", "fsx", "cs#", "efb"] {
            assert!(!error_messages(&format!("#part(violin)[ {bad}4 ]")).is_empty(), "{bad}");
        }
    }

    #[test]
    fn both_spellings_of_accidentals_are_read() {
        for (letters, signs) in [
            ("#key(Bf, major) #part(violin)[ fs4 bf eff fss' | <c ef!>2 cs-p ds? | csss bfff cn4 cs8 ]", "#key(Bb, major) #part(violin)[ f#4 bb ebb fx' | <c eb!>2 c#-p d#? | cx# bbbb cn4 c#8 ]"),
            ("#part(harp)[ #pedals(\"d cs bf | e f g a\") c4 #trill(upper: f) d #mordent(lower: ss) ]", "#part(harp)[ #pedals(\"d c# bb | e f g a\") c4 #trill(upper: b) d #mordent(lower: x) ]"),
            ("#set levers(tuning: \"af\") #part(lever-harp)[ #levers(\"ef5 fs\") c4 ]", "#set levers(tuning: \"ab\") #part(lever-harp)[ #levers(\"eb5 f#\") c4 ]"),
            ("#part(guitar)[ #tuning(strings: \"Ef2 Af2 Df3 Gf3 Bf3 Fs4\") c4 ]", "#part(guitar)[ #tuning(strings: \"Eb2 Ab2 Db3 Gb3 Bb3 F#4\") c4 ]"),
        ] {
            let svg = |src: &str| crate::engrave(src, &Default::default()).unwrap_or_else(|d| panic!("{src}: {d:?}")).to_combined_svg(8.0, 8.0);
            let bare = |s: String| s.split("data-").map(|p| p.split_once('"').and_then(|(_, r)| r.split_once('"')).map_or(p, |(_, r)| r).to_string()).collect::<String>();
            assert_eq!(bare(svg(letters)), bare(svg(signs)), "{signs}");
        }
    }

    #[test]
    fn the_old_string_letter_shows_the_new_one() {
        for src in ["ebs4", "c's3", "c4s3", "2s4", "xs5", "<c's3 e>4"] {
            let e = error_messages(&format!("#part(guitar)[ {src} ]"));
            assert!(e.len() == 1 && e[0].contains("written with `v`"), "{src}: {e:?}");
        }
        assert!(error_messages("#part(guitar)[ c-v3 ]")[0].contains("goes right after the note"));
    }

    #[test]
    fn options_or_a_slur() {
        let kinds = |src: &str| {
            notes(&format!("#part(violin)[ {src} ]"))
                .iter()
                .map(|i| match i {
                    Item::Note { .. } => "note",
                    Item::SlurStart { .. } => "(",
                    Item::SlurEnd { .. } => ")",
                    Item::Cmd { cmd: Command::TweakNext(_), .. } => "tweak",
                    Item::Cmd { cmd: Command::Adjust { .. }, .. } => "adjust",
                    _ => "mark",
                })
                .collect::<Vec<_>>()
        };
        for src in ["c4 #accent ( d)", "c4 accent ( d)", "c4 #accent (d)"] {
            assert_eq!(kinds(src), ["note", "mark", "(", "note", ")"], "{src}");
        }
        assert_eq!(kinds("c4 #accent(scale: 1.2) d"), ["note", "tweak", "mark", "note"]);
        assert_eq!(kinds("c4 #fermata(long) ( d)"), ["note", "tweak", "mark", "(", "note", ")"]);
        assert_eq!(kinds("#accent[ c4 d ] e"), ["note", "mark", "note", "mark", "note"]);
        assert_eq!(kinds("c4 #note(color: red)[ d #rest(dy: 1)[r] ] #note(dx: 1)[#stem(length: 5)[d] e]"), ["note", "note", "adjust", "mark", "adjust", "note", "adjust", "adjust", "note", "adjust"]);
    }

    #[test]
    fn option_errors() {
        let one = |src: &str| {
            let e = error_messages(&format!("#part(violin)[ {src} ]"));
            assert_eq!(e.len(), 1, "{src}: {e:?}");
            e[0].clone()
        };
        assert!(one("c4 #prall(scale: big)").contains("`big` is not a value of `scale`"));
        assert!(one("#note(rotate: 20)[c4]").contains("20"));
        assert!(one("#note()[c4]").contains("`#note` needs an option"));
        assert!(one("c4 #prall(colour: red)").contains("colour"));
        // Parentheses and brackets that touch a command are its options and
        // its content, never a slur or a beam, and a bare command has none.
        for src in ["c8 fermata[ d e]", "c8 fermata[d e]", "c8 ped[ d e]"] {
            assert!(one(src).contains("without `#` cannot have brackets"), "{src}");
        }
        for src in ["c8 fermata( d e)", "c8 fermata(d e)", "c8 ped( d e)"] {
            assert!(one(src).contains("without `#` cannot have parentheses"), "{src}");
        }
        for (src, what) in [("c8 #fermata( d e)", "`#fermata` and `(`"), ("c8 #ped[ d e]", "`#ped` and `[`"), ("c8 #accent(color: red)( d e)", "`#accent` and `(`"), ("c8 #nobeam( d e)", "`#nobeam` and `(`"), ("c8-#finger[1]( d e)", "`-#finger` and `(`"), ("c8^#text[x]( d e)", "`^#text` and `(`")] {
            assert!(one(src).contains(&format!("missing space between {what}")), "{src}");
        }
        // On notes and their shorthands they touch, as before.
        for src in ["c8( d e)", "c8[ d e]", "c8-p( d e)", "c8-1( d e)", "[c8 (d fermata) e fermata]"] {
            notes(&format!("#part(violin)[ {src} ]"));
        }
        assert!(one("c8 fermata[ d e]").contains("`#fermata[ … ]`"));
        let beam = |src: &str| notes(&format!("#part(violin)[ {src} ]")).iter().position(|i| matches!(i, Item::BeamStart { postfix: false }));
        assert_eq!([beam("c8 fermata [d e]"), beam("c8 fermata [ d e]"), beam("c8 #fermata [d e]")], [Some(2); 3]);
        assert_eq!(beam("c8 #fermata[ d e ]"), None);
    }

    /// A part of a note is adjusted round the note; after it, it is an error
    /// that says how to write it.
    #[test]
    fn parts_of_notes_go_round_them() {
        let fixed = |src: &str| {
            let src = format!("#part(violin)[ {src} ]");
            let (_, diags, _) = parse(&src);
            let e: Vec<_> = diags.iter().filter(|d| d.is_error()).collect();
            assert_eq!(e.len(), 1, "{src}: {e:?}");
            assert!(e[0].message.contains("in brackets"), "{src}: {e:?}");
            let Some(s) = e[0].suggestions.first() else { return e[0].full_text() };
            let new = format!("{}{}{}", &src[..s.start], s.replacement, &src[s.end..]);
            notes(&new);
            new["#part(violin)[ ".len()..new.len() - 2].to_string()
        };
        for (src, new) in [
            ("d4 e #note(scale: 0.7) f", "d4 #note(scale: 0.7)[e] f"),
            ("d4 fs-p #accidental(brackets: true)", "d4 #accidental(brackets: true)[fs-p]"),
            ("g8. #dots(dx: 0.3) a16", "#dots(dx: 0.3)[g8.] a16"),
            ("r4 #rest(dy: -1)", "#rest(dy: -1)[r4]"),
            ("c4 #notehead(x) d", "#notehead(x)[c4] d"),
            ("c4 #stem(length: 6) d", "#stem(length: 6)[c4] d"),
            ("<c g'>4 #head(diamond)", "#head(diamond)[<c g'>4]"),
            ("<c g' #notehead(diamond)>4", "<c #notehead(diamond)[g']>4"),
            ("<c ef #accidental(dx: -0.5) g>4", "<c #accidental(dx: -0.5)[ef] g>4"),
        ] {
            assert_eq!(fixed(src), new);
        }
        // Nothing sure to suggest.
        for src in ["#note(color: red) c4", "c4 #rest(dy: 1)", "[c8 d] #note(color: red)", "c8 #beam(color: red) d", "c8 #flag"] {
            assert!(fixed(src).contains("write `#"), "{src}");
        }
        // In a chord, round one note or more, one in another, with what is on
        // the note inside or after it.
        let items = notes("#part(violin)[ <c #notehead(x)[e-3 #accidental(dx: -1)[gs]~] #head(color: red)[#head(plus, color: blue)[b]]-4>4 ]");
        let [Item::Chord { pitches, .. }] = &items[..] else { panic!("{items:?}") };
        let got: Vec<_> = pitches.iter().map(|p| (p.look.shape.as_deref(), p.look.color.as_deref(), p.acc.is_some(), p.tie.is_some(), p.fingering.len())).collect();
        assert_eq!(got, [(None, None, false, false, 0), (Some("x"), None, false, false, 1), (Some("x"), None, true, true, 0), (Some("plus"), Some("blue"), false, false, 1)]);
        for src in ["<c #note(color: red)[e] g>4", "<#note(color: red)[c] e>4", "<c #p>4"] {
            let e = error_messages(&format!("#part(violin)[ {src} ]"));
            assert!(e.len() == 1 && e[0].contains("cannot go inside a chord"), "{src}: {e:?}");
        }
        // `#tie` goes where `~` does, spaced as commands are.
        let items = notes("#part(violin)[ <c #tie e-3 #tie(dashed) #notehead(x)[g #tie(color: red)] b~ #tie(dotted)>4 ]");
        let [Item::Chord { pitches, .. }] = &items[..] else { panic!("{items:?}") };
        let got: Vec<_> = pitches.iter().map(|p| (p.tie.is_some(), p.tie_tweak.as_ref().map(|t| (t.opt("style"), t.color.is_some())))).collect();
        assert_eq!(got, [(true, None), (true, Some((Some("dashed"), false))), (true, Some((None, true))), (true, Some((Some("dotted"), false)))]);
        for (src, e) in [("<#tie c e>4", "no note before it"), ("<c#tie e>4", "missing space"), ("<c #tie(wavy) e>4", "not a value")] {
            let got = error_messages(&format!("#part(violin)[ {src} ]"));
            assert!(got.len() == 1 && got[0].contains(e), "{src}: {got:?}");
        }
        assert!(error_messages("#part(violin)[ <c #notehead(x)[e>4 ]")[0].contains("expected `]`"));
        // Content with nothing of the kind in it.
        let warned = |src: &str| parse(&format!("#part(violin)[ {src} ]")).1.iter().any(|d| d.message.contains("in the brackets of"));
        assert!(warned("#rest(dy: 1)[c4]") && warned("#note(color: red)[]") && warned("#notehead(x)[r4]"));
        assert!(!warned("#rest(dy: 1)[c4 r]") && !warned("#note(color: red)[#grace[d16] r4]"));
    }

    /// The ways a stem's direction was written, and what is written now.
    #[test]
    fn old_stem_directions() {
        for (old, new) in [
            ("#stem(up) c4 d", "#set note(stem: up) c4 d"),
            ("c4 #stem(direction: auto) d", "c4 #set note(stem: auto) d"),
            ("#stem( down )[ c4 d ] e", "#note(stem: down)[ c4 d ] e"),
            ("#stem(up, length: 5)[c4] d", "#note(stem: up)[#stem(length: 5)[c4]] d"),
            ("#stem(length: 5, direction: up)[c4] d", "#note(stem: up)[#stem(length: 5)[c4]] d"),
            ("c4 #stemup d", "c4 #set note(stem: up) d"),
            ("c4 stemdown d", "c4 #set note(stem: down) d"),
            ("c4 #oneVoice d", "c4 #set note(stem: auto) d"),
        ] {
            let src = format!("#part(violin)[ {old} ]");
            let (_, d, _) = parse(&src);
            assert_eq!(d.len(), 1, "{old}: {d:?}");
            let s = &d[0].suggestions[0];
            let fixed = format!("{}{}{}", &src[..s.start], s.replacement, &src[s.end..]);
            assert_eq!(fixed, format!("#part(violin)[ {new} ]"));
            assert!(parse(&fixed).1.is_empty(), "{fixed}: {:?}", parse(&fixed).1);
        }
        let errors = |m: &str| parse(&format!("#part(violin)[ {m} ]")).1.iter().map(|d| d.full_text()).collect::<Vec<_>>().join("\n");
        assert!(errors("#set note(stem: sideways) c4").contains("expected `up`, `down` or `auto`"));
        assert!(errors("#note(stem: sideways)[c4]").contains("is not a value of `stem`"));
        assert!(errors("c4 #stem(up, length: 5) d").contains("#note(stem: up)[c4]"));
    }

    #[test]
    fn bare_durations() {
        let items = notes("#part(violin)[ a4 8 8.~ 16* 8[ b ] ]");
        let kinds: Vec<_> = items
            .iter()
            .map(|i| match i {
                Item::Note { .. } => "note".to_string(),
                Item::Repeat { dur, arts, .. } => format!("repeat {:?} {}", dur.map(|d| (d.log, d.dots)), arts.len()),
                Item::Tie { .. } => "tie".into(),
                Item::BeamStart { postfix } => format!("beam {postfix}"),
                Item::BeamEnd => "end".into(),
                _ => "other".into(),
            })
            .collect();
        assert_eq!(kinds, ["note", "repeat Some((4, 0)) 0", "repeat Some((4, 1)) 0", "tie", "repeat Some((5, 0)) 1", "repeat Some((4, 0)) 0", "beam true", "note", "end"]);
        // The old tuplet shorthand and numbers that are no note value stay errors.
        assert!(error_messages("#part(violin)[ a4 3[ c8 d e ] ]").iter().any(|m| m.contains("tuplet")));
        assert!(error_messages("#part(violin)[ a4 4{ c8 d e } ]").iter().any(|m| m.contains("tuplet")));
        assert!(!error_messages("#part(violin)[ a4 3 ]").is_empty());
        // A tab note's duration is still the number after it.
        let items = notes("#tab[ 2v4 8 8 ]");
        assert!(matches!(&items[..], [Item::Note { dur: Some(d), .. }, Item::Repeat { .. }] if d.log == 4));
    }

    #[test]
    fn text_shorthands() {
        let items = notes(r#"#part(violin)[ c4^"dolce" d__"pizz." e-"*sub.* p" f^ ]"#);
        let m = markups(&items);
        assert_eq!(m.len(), 3);
        assert_eq!((m[0].text.as_str(), m[0].placement), ("dolce", Placement::Above));
        let two = markups(&notes(r#"#part(violin)[ <c e>4^"a"_"b" r4-"c" c8[ d]^"d" e4-f^"e" f^"f"-p g_#markup[g]-< a-! ]"#));
        assert_eq!(two.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["a", "b", "c", "d", "e", "f", "g"]);
        assert_eq!((m[1].text.as_str(), m[1].placement), ("pizz.", Placement::Below));
        assert_eq!((m[2].text.as_str(), m[2].placement), ("*sub.* p", Placement::Auto));
        // `d_` (before its text) and `f^` are still tenuto and marcato.
        let arts: Vec<_> = items.iter().filter_map(|i| match i { Item::Note { arts, .. } if !arts.is_empty() => Some(arts[0]), _ => None }).collect();
        assert_eq!(arts, vec![Articulation::Tenuto, Articulation::Marcato]);
    }

    #[test]
    fn text_keeps_typst_escapes() {
        let m = markups(&notes(r#"#part(violin)[ c4^"a \"b\" *c*" d #markup[x \] #text(fill: red)[y]]  ]"#));
        // Quoted text is plain; bracketed text is Typst markup, escapes kept.
        assert_eq!((m[0].text.as_str(), m[0].markup), (r#"a "b" *c*"#, false));
        assert_eq!((m[1].text.as_str(), m[1].markup), (r"x \] #text(fill: red)[y]", true));
    }

    #[test]
    fn markup_options() {
        let items = notes(r#"#part(violin)[ c4 #markup(placement: below, system: true, align: center, size: 9pt, style: normal, weight: "bold", fill: red, font: Libertinus Serif)[solo] d_#markup(tracking: 1pt)[x] ]"#);
        let m = markups(&items);
        assert_eq!(m[0].placement, Placement::Below);
        assert_eq!(m[0].system, Some(true));
        assert_eq!(m[0].anchor, "middle");
        assert_eq!(m[0].size, Some(TextSize::Pt(9.0)));
        assert_eq!((m[0].italic, m[0].bold), (Some(false), Some(true)));
        assert_eq!(m[0].args, r#"style: "normal", weight: "bold", fill: red, font: "Libertinus Serif""#);
        assert_eq!((m[1].placement, m[1].args.as_str()), (Placement::Below, "tracking: 1pt"));
    }

    #[test]
    fn text_errors() {
        let e = error_messages(r#"#part(violin)[ c4 ^"dolce" d_"x"e f^#markup(placement: below)[y] f #markup(size: big)[z] #markup("w") #textbelow[pizz.] ]"#);
        let want = [
            r#"remove the space: `c4^"dolce"`"#,
            r#"add a space: `d_"x" e`"#,
            "`^` and `placement:` disagree",
            "expected a size like",
            "text goes in brackets, not parentheses; help: write `#markup[w]`",
            r#"there is no `#textbelow`; help: text goes below with `_"pizz."`"#,
        ];
        for w in want {
            assert!(e.iter().any(|m| m.contains(w)), "no error containing {w:?} in {e:?}");
        }
    }

    #[test]
    fn basic_notes() {
        let items = notes("#part(violin)[ c4 d8. ef16 fs2 bf, a'' ]");
        assert_eq!(items.len(), 6);
        match &items[2] {
            Item::Note { pitch, dur, .. } => {
                assert_eq!(pitch.step, 2);
                assert_eq!(pitch.alter, Some(-1));
                assert_eq!(dur.unwrap().log, 5);
            }
            _ => panic!(),
        }
        match &items[4] {
            Item::Note { pitch, .. } => assert_eq!((pitch.step, pitch.alter, pitch.octave_marks), (6, Some(-1), -1)),
            _ => panic!(),
        }
    }

    #[test]
    fn articulations_and_double_accidentals() {
        let items = notes("#part(flute)[ css4*> dff8_^ ]");
        match &items[0] {
            Item::Note { pitch, arts, .. } => {
                assert_eq!(pitch.alter, Some(2));
                assert_eq!(arts, &vec![Articulation::Staccato, Articulation::Accent]);
            }
            _ => panic!(),
        }
        match &items[1] {
            Item::Note { pitch, arts, .. } => {
                assert_eq!(pitch.alter, Some(-2));
                assert_eq!(arts, &vec![Articulation::Tenuto, Articulation::Marcato]);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn structure() {
        let src = r#"
            #set info(title: [Test])
            #key(d, major)
            #meter(3/4)
            #let motif = [ d8 e fs ]
            #part(piano, name: "Piano")[
              #staff[ #motif <d fs a>4 | ]
              #staff[ d,2. | ]
            ]
            #part(soprano)[ a4( b) c | #lyrics[ Glo- ri- a ] ]
            #part(drums)[ hh8 hh sn4 bd ]
        "#;
        let (doc, diags, _) = parse(src);
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        assert_eq!(doc.header[0].1, "Test");
        assert_eq!(doc.globals.len(), 2);
        assert_eq!(doc.parts.len(), 3);
        assert_eq!(doc.parts[0].staves.len(), 2);
        assert_eq!(doc.parts[0].staves[0].voices[0].len(), 5);
        assert_eq!(doc.parts[1].staves[0].lyrics[0].syllables.len(), 3);
        match &doc.parts[2].staves[0].voices[0][2] {
            Item::Note { pitch, .. } => assert_eq!(pitch.drum.as_deref(), Some("sn")),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn structural_commands() {
        let src = r#"
            #set info(title: [Suite \[No. 2\]])
            #part(violin1, name: "Violin I", short: "Vln. I")[ c8[ d] e[ f] | #staff[ g1 ] ]
            #part(viola, "Viola", "Vla.")[ c1 ]
            #part(cello)[ #voices[ c8[ d e f] g2 ][ c1 ] ]
        "#;
        let (doc, diags, _) = parse(src);
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        assert_eq!(doc.header[0].1, r"Suite \[No. 2\]");
        assert_eq!(doc.parts[0].name.as_deref(), Some("Violin I"));
        assert_eq!(doc.parts[0].short_name.as_deref(), Some("Vln. I"));
        // Beams inside a part body do not close it.
        assert_eq!(doc.parts[0].staves.len(), 2);
        assert_eq!(doc.parts[1].short_name.as_deref(), Some("Vla."));
        assert_eq!(doc.parts[2].staves.len(), 1);
        assert!(matches!(&doc.parts[2].staves[0].voices[0][0], Item::Voices { voices, .. } if voices.len() == 2));
    }

    #[test]
    fn old_structural_spellings_show_the_command() {
        let cases = [
            ("title \"Minuet\"\n#part(flute)[ c1 ]", "#set info(title: \"Minuet\")"),
            ("part <violin1> \"Violin I\" \"Vln. I\" { c1 }", "#part(violin1, name: \"Violin I\", short: \"Vln. I\")[ … ]"),
            ("let m = { c4 }\n#part(flute)[ c1 ]", "#let m = [ … ]"),
            ("global { s1 }\n#part(flute)[ c1 ]", "#global[ … ]"),
            ("style { page.size: a5 }\n#part(flute)[ c1 ]", "#set group(setting: value)"),
            ("include \"a.ras\"", "#include \"a.ras\""),
            ("movement <adagio> \"Adagio\" { }", "#movement(adagio, title: \"Adagio\")[ … ]"),
            ("#part(piano)[ staff { c1 } ]", "#staff[ … ]"),
            ("#part(flute)[ c1 ]\nparts(part: flute) { }", "#set part(@flute, …)"),
            ("#part(flute) { c1 }", "#part[ … ]"),
        ];
        for (src, hint) in cases {
            let (_, diags, _) = parse(src);
            let errors: Vec<_> = diags.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect();
            assert!(errors.iter().any(|m| m.contains(hint)), "{src}: {errors:?}");
            assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        }
        // Structural commands in the wrong place.
        let (_, diags, _) = parse("#part(flute)[ c4 #part(oboe)[ c1 ] ]");
        assert!(diags.iter().any(|d| d.full_text().contains("`#part` cannot go in music; help: it goes at the top level")), "{diags:?}");
        let (_, diags, _) = parse("#let staff = [ c4 ]");
        assert!(diags.iter().any(|d| d.full_text().contains("`staff` is a built-in command")), "{diags:?}");
    }

    #[test]
    fn clef_at_top_level_starts_the_sketch_part() {
        let (doc, diags, _) = parse("#clef(bass)\nc d e f\n#set notes(notehead-scale: 1.1)\ng a b c");
        assert!(!diags.iter().any(|d| d.is_error()), "{diags:?}");
        assert_eq!(doc.parts.len(), 1, "one sketch part, continued after the set rule");
        let p = &doc.parts[0];
        assert!(p.implicit);
        assert_eq!(p.instrument, "sketch-bass");
        assert!(matches!(p.staves[0].voices[0].first(), Some(Item::Cmd { cmd: Command::Clef(c), .. }) if c == "bass"));
        let (doc, _, _) = parse("c d e f");
        assert_eq!(doc.parts[0].instrument, "sketch");
    }

    #[test]
    fn top_level_music_next_to_parts_is_an_error() {
        for src in ["#clef(bass)\n#part(flute)[ c d ]", "#part(flute)[ c d ]\nc d e f"] {
            let (_, diags, _) = parse(src);
            let e = diags.iter().find(|d| d.is_error()).unwrap_or_else(|| panic!("no error for {src:?}"));
            assert_eq!(e.code, "E0007");
            assert!(e.full_text().contains("file that has parts") && e.full_text().contains("sketch part only in a file with no `#part` blocks"), "{e:?}");
        }
        let (_, diags, _) = parse("#movement[ #clef(bass) c d ]\n#movement[ #part(flute)[ c d ] ]");
        assert!(!diags.iter().any(|d| d.is_error()), "each movement is checked on its own: {diags:?}");
    }

    #[test]
    fn backslash_variable_is_an_error_with_hint() {
        let (_, diags, _) = parse("#let m = [ c4 ]\n#part(violin)[ \\m ]");
        assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains("#m")), "{diags:?}");
    }

    #[test]
    fn tempo_parentheses() {
        let (doc, _, _) = parse("#tempo(4=112, parens: true)[Allegretto]\n#tempo(4=120)[Allegro]\n#part(flute)[ c1 ]");
        let t: Vec<bool> = doc
            .globals
            .iter()
            .filter_map(|g| match g {
                Item::Cmd { cmd: Command::Tempo(t), .. } => Some(t.paren),
                _ => None,
            })
            .collect();
        assert_eq!(t, vec![true, false]);
    }

    #[test]
    fn style_blocks() {
        let src = "#set beams(thickness: 0.6)\n#set bar-numbers(show: interval, interval: 4)\n#set page(size: 210mm x 297mm)\n#set condense(groups: [[\"Horn 1\", \"Horn 3\"]])\n#part(flute)[ c1 ]";
        let (doc, diags, _) = parse(src);
        assert!(diags.is_empty(), "{diags:?}");
        let keys: Vec<&str> = doc.style.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, vec!["beams.thickness", "bar-numbers.show", "bar-numbers.interval", "page.size", "condense.groups"]);
        assert_eq!(doc.style[3].value, serde_json::json!("210mm x 297mm"));
        assert_eq!(doc.style[4].value, serde_json::json!([["Horn 1", "Horn 3"]]));
    }

    #[test]
    fn includes_in_every_context() {
        let files: HashMap<&str, &str> = HashMap::from([
            ("parts/horn.ras", "#part(horn)[ #include \"horn-music.ras\" ]"),
            ("parts/horn-music.ras", "c4 d e f | g1"),
            ("lyrics/v1.txt", "Glo- ri- a"),
            ("house.ras", "#set beams(thickness: 0.6)"),
        ]);
        let loader = |p: &str| files.get(p).map(|s| s.to_string()).ok_or_else(|| "not found".to_string());
        let src = "#include \"house.ras\"\n#include \"parts/horn.ras\"\n#part(soprano)[ c4 d e | #lyrics[#include \"lyrics/v1.txt\"] ]";
        let (doc, diags, sources) = parse_project(src, &loader);
        assert!(diags.is_empty(), "{diags:?}");
        assert_eq!(doc.style.len(), 1);
        assert_eq!(doc.parts.len(), 2);
        assert_eq!(doc.parts[0].staves[0].voices[0].len(), 6);
        assert_eq!(doc.parts[1].staves[0].lyrics[0].syllables.len(), 3);
        assert_eq!(sources.files.len(), 5);
    }

    #[test]
    fn texts_attach_to_barlines() {
        let bars = |m: &str| -> Vec<Option<bool>> {
            let src = format!("#part(violin)[ {m} ]");
            assert_eq!(error_messages(&src), Vec::<String>::new(), "{src}");
            notes(&src).iter().filter_map(|i| if let Item::Cmd { cmd: Command::Markup(m), .. } = i { Some(m.bar.map(|b| b.start)) } else { None }).collect()
        };
        for bar in ["|", "||", "|.", "|!", ":|", ":|:"] {
            for text in ["#markup[a]", "#text(color: red)[a]", "^#markup[a]", "_\"a\"", "-\"a\"", " #markup[a]"] {
                assert_eq!(bars(&format!("c1 {bar}{text} d")), [Some(false)], "{bar}{text}");
            }
        }
        assert_eq!(bars("c1 |:^\"a\"_\"b\" d"), [Some(true); 2]);
        assert_eq!(bars("c1^\"a\" | d^\"b\" #markup[c]"), [None; 3]);
        assert_eq!(bars("c1 #barline(double) #markup[a] d"), [Some(false)]);
        // Other commands still need their space, and a text its barline.
        assert!(!error_messages("#part(violin)[ c1 |:#mark[A] d ]").is_empty());
        assert!(!error_messages("#part(violin)[ c1 | ^\"a\" d ]").is_empty());
    }

    #[test]
    fn bare_durations_in_spacer_lines() {
        // In a dynamics, chords or global line a duration is a spacer and
        // `*n` is n bars of spacer; `S` is a full-bar spacer anywhere.
        let (doc, diags, _) = parse("#global[ 1^\"Allegro\" *2 S*2 | 2 2 ] #part(violin)[ #dynamics[ 2-p 2-< | 1-f | *3 | S S ] c1 | c1 ] #chords[ C 1 | F 2 G 2 | 1*2 ]");
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        let shape = |items: &[Item]| -> Vec<String> {
            items
                .iter()
                .filter_map(|i| match i {
                    Item::Skip { dur, count, .. } => Some(format!("s{}*{count}", dur.map_or(0, |d| d.log))),
                    Item::MeasureSkip { count, .. } => Some(format!("S*{count}")),
                    Item::Repeat { .. } => Some("repeat".into()),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(shape(&doc.global_music), ["s1*1", "S*2", "S*2", "s2*1", "s2*1"]);
        assert_eq!(shape(&doc.system_chords), ["s1*1", "s2*1", "s2*1", "s1*2"]);
        let Item::DynamicsLine { items, .. } = &doc.parts[0].staves[0].voices[0][0] else { panic!() };
        assert_eq!(shape(items), ["s2*1", "s2*1", "s1*1", "S*3", "S*1", "S*1"]);
        // In a part a duration on its own still repeats the last note.
        let (doc, _, _) = parse("#part(violin)[ c4 4 S ]");
        assert_eq!(shape(&doc.parts[0].staves[0].voices[0]), ["repeat", "S*1"]);
    }

    #[test]
    fn include_errors_name_the_file() {
        let files: HashMap<&str, &str> = HashMap::from([("a.ras", "#part(flute)[ c4 #bogus ]")]);
        let loader = |p: &str| files.get(p).map(|s| s.to_string()).ok_or_else(|| "not found".to_string());
        let (_, diags, _) = parse_project("#include \"a.ras\"\n#include \"missing.ras\"", &loader);
        assert_eq!(diags.len(), 2, "{diags:?}");
        assert_eq!(diags[0].file, "a.ras");
        assert_eq!((diags[0].line, diags[0].column), (1, 18));
        assert!(diags[1].message.contains("missing.ras"));
    }

    #[test]
    fn beam_groups_by_note_value() {
        let groups = |src: &str| notes(&format!("#part(flute)[ {src} c4 ]")).into_iter().find_map(|i| match i {
            Item::Cmd { cmd: Command::BeamGroups(g), .. } => Some((g.base, g.by_value)),
            _ => None,
        });
        assert_eq!(groups("#beamgroups(16: 4, 8: 6)"), Some((vec![], vec![(8, vec![6]), (16, vec![4])])));
        assert_eq!(groups("#beamgroups(6, 16 :2+2, 32: default)"), Some((vec![6], vec![(16, vec![2, 2]), (32, vec![])])));
        let error = |src: &str, m: &str| {
            let found = error_messages(&format!("#part(flute)[ {src} c4 ]"));
            assert!(found.iter().any(|e| e.contains(m)), "{src}: {found:?}");
        };
        error("#beamgroups(4: 2)", "no option `4`");
        error("#beamgroups(16: x)", "expected beat groups");
        error("#beamgroups(16: 0)", "expected beat groups");
        error("#beamgroups()", "expected beat groups");
    }

    #[test]
    fn skip_multiplier_and_beam_commands() {
        let items = notes("#part(flute)[ s1*8 c8 d nobeam #autobeam(off) #beamgroups(3+3+2) ]");
        assert!(matches!(items[0], Item::Skip { count: 8, .. }));
        assert!(items.iter().any(|i| matches!(i, Item::Cmd { cmd: Command::BeamGroups(g), .. } if g.base == [3, 3, 2])));
    }

    #[test]
    fn commands_need_space_from_notes() {
        let (_, diags, _) = parse("#part(flute)[ c4#p d4#< e f#text[x] | #mark[A]g1 ]");
        let errs: Vec<String> = diags.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect();
        for want in ["add a space: `c4 #p`", "add a space: `d4 #<`", "add a space: `f #text[x]`", "for a sharp, write `s` or `#` right after the note and then a space: `fs #text[x]`", "add a space: `#mark[A] g1`"] {
            assert!(errs.iter().any(|m| m.contains(want)), "{want}: {errs:?}");
        }
        assert_eq!(errs.len(), 4, "{errs:?}");
        let (_, diags, _) = parse("#part(flute)[ c4 #p#< d ]");
        let errs: Vec<String> = diags.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect();
        assert_eq!(errs, ["missing space between two commands, `#p` and `#<`; help: add a space: `#p #<`"]);
        let (_, diags, _) = parse("#part(flute)[ c4-p#< d ]");
        let errs: Vec<String> = diags.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect();
        assert_eq!(errs, ["missing space between two commands, `c4-p` and `#<`; help: add a space: `c4-p #<`"]);
    }

    #[test]
    fn spaced_commands_parse() {
        // Brackets need no space.
        let items = notes("#part(flute)[ fs4-p-< g fs!>-! [a8-p( b)] #tuplet(3)[mark c8 d e] ]");
        let n = items.iter().filter(|i| matches!(i, Item::Note { .. })).count();
        assert_eq!(n, 5);
        assert!(matches!(items.last(), Some(Item::Tuplet { items, .. }) if items.len() == 4));
    }

    #[test]
    fn tuplets_tab_groups_and_style_dictionaries() {
        let (doc, diags, _) = parse("#set beams(thickness: 0.6, max-slope: 1) #set bar-numbers(show: all)\n#part(guitar)[ #tuplet(3)[ c8 d[ e] ] #tuplet(5:4)[ c16 d e f g ] #tab[ 3v5 2v4 ] ]");
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        let keys: Vec<_> = doc.style.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["beams.thickness", "beams.max-slope", "bar-numbers.show"]);
        let items = &doc.parts[0].staves[0].voices[0];
        assert!(matches!(&items[0], Item::Tuplet { num: 3, den: 2, items, .. } if items.len() == 5));
        assert!(matches!(&items[1], Item::Tuplet { num: 5, den: 4, .. }));
        assert_eq!(items.len(), 4);
        for (src, hint) in [
            ("#part(flute)[ 3{ c8 d e } ]", "#tuplet(3)[ … ]"),
            ("#part(guitar)[ tab { 3v5 } ]", "#tab[ 3v5 8 2v4 ]"),
            ("#style[ beams.thickness: 0.6; page.size: a5 ]", "#set beams(thickness: 0.6) #set page(paper: \"a5\")"),
            ("#title[Suite]\n#part(flute)[ c1 ]", "#set info(title: [Suite])"),
            ("#part(flute)[ { c4 } ]", "braces do not group music"),
        ] {
            let (_, diags, _) = parse(src);
            let errors: Vec<_> = diags.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect();
            assert!(errors.len() == 1 && errors[0].contains(hint), "{src}: {errors:?}");
        }
    }

    #[test]
    fn text_is_content_not_an_option() {
        // Parentheses hold only options; text goes in brackets.
        for (src, want) in [
            ("#part(violin)[ #mark(\"B\") c1 ]", "`#mark[B]`"),
            ("#part(violin)[ #mark(label: \"B\") c1 ]", "`#mark[B]`"),
            ("#part(violin)[ #tempo(text: \"Allegro\") c1 ]", "`#tempo[Allegro]`"),
            ("#part(violin)[ #tempo(\"Allegro\") c1 ]", "`#tempo[Allegro]`"),
            ("#part(violin)[ c1 |. #attacca(\"subito\") ]", "`#attacca[subito]`"),
            ("#part(violin)[ #volta(\"1.–3.\") c1 ]", "`#volta[1.–3.]`"),
        ] {
            let (_, diags, _) = parse(src);
            assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains(want)), "{src}: {diags:?}");
        }
        for src in ["#part(violin)[ #mark(enclosure: circle)[B] #tempo(4=60)[Largo] #volta(2) c1 |. #attacca[subito] ]"] {
            let (_, diags, _) = parse(src);
            assert!(diags.iter().all(|d| !d.is_error()), "{src}: {diags:?}");
        }
    }

    #[test]
    fn voices_blocks() {
        // One block per voice, touching; music without `#voices` is one voice.
        let (doc, diags, _) = parse("#part(violin)[ c4 d e f | #voices[ e4 f g a ][ c4 d e c ] | c1 ]");
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        let v = &doc.parts[0].staves[0].voices;
        assert_eq!(v.len(), 1);
        assert!(v[0].iter().any(|i| matches!(i, Item::Voices { voices, .. } if voices.len() == 2)));
        let (doc, diags, _) = parse("#part(piano)[ #staff[\n  #voices[\n    e2 f\n  ][\n    c2 d\n  ][ g,1 ]\n] ]");
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        assert!(matches!(&doc.parts[0].staves[0].voices[0][0], Item::Voices { voices, .. } if voices.len() == 3));
        // A block may be a dynamics line.
        let (doc, diags, _) = parse("#part(violin)[ #voices[ c1 | d1 ][ #dynamics(place: above)[ s2 s2-< | s1-f ] ] | e1 ]");
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        assert!(matches!(&doc.parts[0].staves[0].voices[0][0], Item::Voices { voices, .. } if matches!(voices[1][0], Item::DynamicsLine { place: DynPlace::Above, .. })));
        for (src, want) in [
            ("#part(violin)[ #voice[ e1 ] #voice[ c1 ] ]", "`#voices[ e2 f ][ c2 d ]`"),
            ("#part(violin)[ #voices c1 ]", "expected the voices in brackets"),
        ] {
            let (_, diags, _) = parse(src);
            assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains(want)), "{src}: {diags:?}");
        }
    }

    #[test]
    fn chords_line() {
        // In music: a line of chord symbols on spacers, like a dynamics line.
        let (doc, diags, _) = parse(r#"#part(violin)[ #chords(place: below)[ "C" s2 "G7" s2 ] c1 ]"#);
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        let v = &doc.parts[0].staves[0].voices;
        assert!(matches!(&v[0][0], Item::ChordsLine { place: Some(false), items, .. } if matches!(&items[0], Item::ChordSymbol(s, _) if s == "C")));
        // At the top level: the system-wide line.
        let (doc, diags, _) = parse(r#"#chords[ "C" s1 | "F" s1 ] #part(violin)[ c1 | f1 ]"#);
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        assert!(matches!(&doc.system_chords[0], Item::ChordSymbol(s, _) if s == "C"));
        assert_eq!(doc.system_chords.iter().filter(|i| matches!(i, Item::ChordSymbol(..))).count(), 2);
        // A variable may hold chord symbols.
        let (_, diags, _) = parse(r#"#let ch = [ "C" s1 ] #part(violin)[ #chords[ #ch ] c1 ]"#);
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        // A quoted string in ordinary music, a note in a chords line, and
        // `place` on the system-wide line are errors.
        for src in [r#"#part(violin)[ "C" c1 ]"#, r#"#part(violin)[ #chords[ "C" c1 ] ]"#, r#"#chords(place: above)[ "C" s1 ] #part(violin)[ c1 ]"#] {
            let (_, diags, _) = parse(src);
            assert!(diags.iter().any(|d| d.is_error() && d.code == "E0117"), "{src}: {diags:?}");
        }
    }

    #[test]
    fn bare_chord_symbols() {
        fn symbols(src: &str) -> Vec<String> {
            let (doc, diags, _) = parse(src);
            assert!(diags.iter().all(|d| !d.is_error()), "{src}: {diags:?}");
            doc.system_chords.iter().filter_map(|i| if let Item::ChordSymbol(s, _) = i { Some(s.clone()) } else { None }).collect()
        }
        let tail = " #part(violin)[ c1 | c1 | c1 | c1 ]";
        assert_eq!(
            symbols(&format!("#chords[ Cmaj7 s2 Bb7(#9,#11)/F s2 | D|C s1 | (G7) s2 N.C. s2 | \"Am7\" s2 C7(b9, #11) s2 ]{tail}")),
            ["Cmaj7", "Bb7(#9,#11)/F", "D|C", "(G7)", "N.C.", "Am7", "C7(b9, #11)"]
        );
        // A word after a space that completes the symbol.
        assert_eq!(
            symbols(&format!("#chords[ F ped s1 | G bass s1 | C dorian s2 Eb melodic minor s2 | C s4 Dm s4 E s2 ]{tail}")),
            ["F ped", "G bass", "C dorian", "Eb melodic minor", "C", "Dm", "E"]
        );
        // No space before a bar line or the closing bracket.
        assert_eq!(symbols(&format!("#chords[ s2 C7 s2| F s1]{tail}")), ["C7", "F"]);
        // A variable used in a chords line.
        let (_, diags, _) = parse("#let ch = [ C s1 | G7 s1 ] #part(violin)[ #chords[ #ch ] c1 | c1 ]");
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        // Outside a chords line, a capital letter is still an error.
        let (_, diags, _) = parse("#part(violin)[ C1 ]");
        assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains("#chords[ C1 s1 ]")), "{diags:?}");
    }

    #[test]
    fn numerals_and_figured_bass_lines() {
        fn symbols(items: &[Item]) -> Vec<(SymbolKind, String)> {
            items
                .iter()
                .filter_map(|i| match i {
                    Item::Symbol { kind, text, .. } => Some((*kind, text.clone())),
                    Item::ChordSymbol(s, _) => Some((SymbolKind::Chords, s.clone())),
                    _ => None,
                })
                .collect()
        }
        let texts = |v: Vec<(SymbolKind, String)>| v.into_iter().map(|s| s.1).collect::<Vec<_>>();
        let ok = |src: &str| {
            let (doc, diags, _) = parse(src);
            assert!(diags.iter().all(|d| !d.is_error()), "{src}: {diags:?}");
            doc
        };
        let tail = "#part(cello)[ c1 | c1 | c1 | c1 ]";
        let doc = ok(&format!("#numerals[ G: I 2 V6/5 2 | #ivo7/V 2 bVI 2 | vi|G: ii 2 (V7) s2| \"T\" 2 Ger+6 2 ] {tail}"));
        assert_eq!(texts(symbols(&doc.system_numerals)), ["G: I", "V6/5", "#ivo7/V", "bVI", "vi|G: ii", "(V7)", "T", "Ger+6"]);
        let doc = ok(&format!("#figured-bass[ <6>2 <6 4> 2 | <#>2 <- 3>2 | <b6 [5]>1 | \"tasto solo\" 1 ] {tail}"));
        assert_eq!(texts(symbols(&doc.system_figures)), ["6", "6 4", "#", "- 3", "b6 [5]", "tasto solo"]);

        // In a staff, a line or a mark on a note.
        let doc = ok("#part(cello)[ #numerals(place: above)[ I 1 ] c1 #numeral[V7/V] | c1 #figures[6 4] ]");
        let v = &doc.parts[0].staves[0].voices[0];
        assert!(matches!(&v[0], Item::ChordsLine { kind: SymbolKind::Numerals, place: Some(true), .. }), "{v:?}");

        // A variable holds them, and a numeral is not mistaken for one.
        ok("#let bass = [ <6>s2 <7>s2 ] #let an = [ I s2 V7 s2 ] #part(cello)[ #figured-bass[ #bass ] #numerals[ #an ] c1 ]");
        // Chords of notes in a variable stay notes.
        let doc = ok("#let ch = [ <c e>2 <b d>2 ] #part(cello)[ #ch ]");
        assert!(symbols(&doc.parts[0].staves[0].voices[0]).is_empty());

        for (src, want) in [
            ("#part(cello)[ #numerals[ I c1 ] ]", "E0117"),
            ("#part(cello)[ #figured-bass[ <6> c1 ] ]", "E0117"),
            ("#numerals(place: above)[ I 1 ] #part(cello)[ c1 ]", "E0117"),
            ("#figured-bass(plac: above)[ <6>1 ] #part(cello)[ c1 ]", "E0008"),
        ] {
            let (_, diags, _) = parse(src);
            assert!(diags.iter().any(|d| d.is_error() && d.code == want), "{src}: {diags:?}");
        }
    }

    #[test]
    fn texts_that_touch_a_dynamic() {
        let music = |m: &str| {
            let (d, e, _) = parse(&format!("#part(violin)[ {m} ]"));
            assert!(e.is_empty(), "{m}: {e:?}");
            let mut items = d.parts[0].staves[0].voices[0].clone();
            items.retain(|i| !matches!(i, Item::Note { .. }));
            let spans = regex_free(format!("{items:?}"));
            spans
        };
        // Without the places in the source.
        fn regex_free(s: String) -> String {
            let mut out = String::new();
            let mut rest = s.as_str();
            while let Some(i) = rest.find("span: Span") {
                out.push_str(&rest[..i]);
                rest = &rest[i..];
                rest = &rest[rest.find('}').unwrap() + 1..];
            }
            out + rest
        }
        for (short, long) in [
            (r#"c4-"più"f d"#, r#"c4 #dynamic(before: "più")[f] d"#),
            (r#"c4-p"dolce" d"#, r#"c4 #dynamic(after: "dolce")[p] d"#),
            (r#"c4-"più"p#[*dolce*]< d"#, r#"c4 #dynamic(before: "più", after: [*dolce*])[p] #dynamic[<] d"#),
            (r#"c4-< d-!#[_a [b] \]_]f^"x" e"#, r#"c4-< d-! #dynamic(before: [_a [b] \]_])[f]^"x" e"#),
            (r#"c4-p"a">@x d-!@x"#, r#"c4 #dynamic(after: "a")[p] #dynamic[>]@x d-!@x"#),
            (r#"c4 #dynamic(dashed)[<@a] d-!@a"#, r#"c4 #dynamic(style: dashed)[<]@a d-!@a"#),
        ] {
            assert_eq!(music(short), music(long), "{short}");
        }
        // On its own in a line of dynamics.
        music(r#"#dynamics[ "più"p 2 < 2 | f"subito" 1 ] c1 | c"#);
        // Options on the short form: an error with the long form as its fix.
        for (old, new) in [
            ("#p(parentheses: true)", "#dynamic(parentheses: true)[p]"),
            (r#"#<(along: "molto")"#, r#"#dynamic(along: "molto")[<]"#),
            ("#<(a)", "#<@a"),
        ] {
            let (_, e, _) = parse(&format!("#part(violin)[ c4 {old} d-!@a e-! f ]"));
            let text = format!("{:?}", e[0]);
            assert!(text.contains("takes no options") && text.contains(&format!("{new:?}")), "{old}: {text}");
        }
        for bad in ["c4 #dynamic(dashed)[p<] d", "c4 #dynamic(along: \"x\")[p] d", "c4 #dynamic[!] d", "c4 #dynamic d"] {
            assert!(!parse(&format!("#part(violin)[ {bad} ]")).1.is_empty(), "{bad}");
        }
    }

    #[test]
    fn dynamics_line() {
        // Marks where the notes have no onset: spacers that run beside the music.
        let line = |i: &Item| matches!(i, Item::DynamicsLine { .. });
        // Inline, from where it is written.
        let (doc, diags, _) = parse("#part(violin)[ c1 #dynamics(place: above)[ s2 s2-< | s1-f ] | d1 ]");
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        let v = &doc.parts[0].staves[0].voices;
        assert_eq!(v.len(), 1);
        assert!(matches!(&v[0][1], Item::DynamicsLine { place: DynPlace::Above, items, .. } if matches!(items[0], Item::Skip { .. })));
        // Written first: from the start of the staff.
        let (doc, diags, _) = parse("#part(piano)[ #staff[ #dynamics[ s2 s-p ] c1 ] #staff[ c,1 ] ]");
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        let v = &doc.parts[0].staves[0].voices;
        assert_eq!(v.len(), 1);
        assert!(line(&v[0][0]) && matches!(v[0][1], Item::Note { .. }));
        for (src, want) in [
            ("#part(violin)[ c1 #dynamics[ s2 c2-< ] ]", "holds spacers, not notes"),
            ("#part(piano)[ #staff[ c1 ] #chords[ C s1 ] ]", "inside the `#staff[ … ]`"),
            ("#part(violin)[ c1 #dynamics(place: left)[ s1-p ] ]", "`above`, `below` or `auto`"),
            ("#part(violin)[ c1 #dynamics(above)[ s1-p ] ]", "name the option: `#dynamics(place: above)"),
            ("#part(violin)[ #dynamics[ s1 #dynamics[ s1-p ] ] c1 ]", "do not nest"),
        ] {
            let (_, diags, _) = parse(src);
            assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains(want)), "{src}: {diags:?}");
        }
    }

    #[test]
    fn dynamics_line_beside_staves() {
        // (staff, place) of each line, for a part of three staves.
        let lines = |body: &str| -> Vec<(usize, DynPlace)> {
            let (doc, diags, _) = parse(&format!("#part(organ)[ {body} ]"));
            assert!(diags.is_empty(), "{body}: {diags:?}");
            let staves = doc.parts[0].staves.iter().enumerate();
            staves.flat_map(|(k, s)| s.voices[0].iter().filter_map(move |i| if let Item::DynamicsLine { place, .. } = i { Some((k, *place)) } else { None })).collect()
        };
        let (st, dy) = ("#staff[ c1 ]", "#dynamics[ 1-p ]");
        assert_eq!(lines(&format!("{dy} {st} {st} {st}")), [(0, DynPlace::Between)]);
        assert_eq!(lines(&format!("{st} {dy} {st} {st}")), [(0, DynPlace::Between)]);
        assert_eq!(lines(&format!("{st} {st} {dy} {st}")), [(1, DynPlace::Between)]);
        assert_eq!(lines(&format!("{st} {st} {st} {dy}")), [(0, DynPlace::Between)]);
        assert_eq!(lines(&format!("{st} {dy} {st} {dy} {st}")), [(0, DynPlace::Between), (1, DynPlace::Between)]);
        assert_eq!(lines(&format!("{st} #dynamics(place: above)[ 1-p ] {st}")), [(0, DynPlace::Above)]);
        assert_eq!(lines(&format!("#dynamics(place: below)[ 1-p ] {st} {st}")), [(1, DynPlace::Below)]);
        // One staff: nothing to go between.
        assert_eq!(lines(&format!("{dy} {st}")), [(0, DynPlace::Auto)]);
    }

    #[test]
    fn texts_beside_marks() {
        let errors = |o: &str| parse(&format!("#part(violin)[ c4 #dynamic({o})[<] d e f-! ]")).1.into_iter().map(|d| format!("{d:?}")).collect::<Vec<_>>();
        for ok in ["along: \"molto\"", "along: [*molto*]", "along: (25%: \"a, b)\", 50: [x (y], 99.5% : \"c\",)", "before: \"a\", after: [b]", "before: none"] {
            assert!(errors(ok).is_empty(), "{ok}: {:?}", errors(ok));
        }
        for bad in ["along: molto", "along: (molto)", "along: (120%: \"a\")", "along: (10%: a)", "before: poco", "along: (10% \"a\")"] {
            assert_eq!(errors(bad).len(), 1, "{bad}: {:?}", errors(bad));
        }
    }

    #[test]
    fn cresc_and_dim_are_written_out() {
        let spans = |src: &str| -> Vec<(bool, Option<String>, Option<CrescSpec>)> {
            notes(src)
                .into_iter()
                .filter_map(|i| match i {
                    Item::Cmd { cmd: Command::Cresc { cresc, id, spec }, .. } => Some((cresc, id, Some(*spec))),
                    Item::Cmd { cmd: Command::HairpinCresc(id), .. } => Some((true, id, None)),
                    Item::Cmd { cmd: Command::HairpinDim(id), .. } => Some((false, id, None)),
                    _ => None,
                })
                .collect()
        };
        // `<` and `>` stay plain hairpins; `#cresc` and `#dim` carry their look.
        let h = spans("#part(violin)[ c4-< d #< e #> f-p ]");
        assert!(h.iter().all(|h| h.2.is_none()), "{h:?}");
        let h = spans("#part(violin)[ c4 #cresc d #dim@a e #decresc f-p ]");
        assert_eq!(h.len(), 3);
        assert!(h[0].0 && !h[1].0 && !h[2].0);
        assert_eq!(h[1].1.as_deref(), Some("a"));
        assert_eq!(h[2].2.as_ref().unwrap().word, "decresc");
        // Form and style in either order; poco, texts and dashes.
        let h = spans("#part(violin)[ c4 #cresc(dotted, hairpin, parentheses: true) d #dim(poco: true, middle: \"molto\", middle-at: 30%, dash-gap: 0.8, text: none) e-p ]");
        let a = h[0].2.as_ref().unwrap();
        assert_eq!((a.form.as_deref(), a.style.as_deref(), a.parentheses), (Some("hairpin"), Some("dotted"), Some(true)));
        let b = h[1].2.as_ref().unwrap();
        assert_eq!((b.poco.as_deref(), b.middle_at.as_deref(), b.dash_gap.as_deref()), (Some("start"), Some("30"), Some("0.8")));
        assert_eq!(b.text, Some(LineText::default()));
        // A hairpin with options is a styled one.
        let h = spans("#part(violin)[ c4 #dynamic(dashed, color: red)[<] d #>@a e-f ]");
        assert_eq!(h[0].2.as_ref().unwrap().form.as_deref(), Some("hairpin"));
        assert_eq!(h[0].2.as_ref().unwrap().style.as_deref(), Some("dashed"));
        assert_eq!((h[1].1.as_deref(), h[1].2.is_none()), (Some("a"), true));
        for (src, want) in [
            ("#part(violin)[ c4 #cresc(hairpin, wavy) d e-f ]", "a hairpin can't be `wavy`"),
            ("#part(violin)[ c4 #cresc(poco: often) d e-f ]", "is not a `poco`"),
            ("#part(violin)[ c4 #cresc(middle-at: 150%) d e-f ]", "percentage"),
            ("#part(violin)[ c4 #dynamic(wavy: 1)[<] d e-f ]", "no option"),
        ] {
            let (_, diags, _) = parse(src);
            assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains(want)), "{src}: {diags:?}");
        }
    }

    #[test]
    fn dynamic_hairpin_shorthands() {
        let cmds = |src: &str| -> Vec<String> {
            notes(src).iter().filter_map(|i| if let Item::Cmd { cmd, .. } = i { Some(format!("{cmd:?}")) } else { None }).collect()
        };
        assert_eq!(cmds("#part(violin)[ c4-p< d e f-!f ]"), ["Dynamic(\"p\")", "HairpinCresc(None)", "HairpinEnd(None)", "Dynamic(\"f\")"]);
        assert_eq!(cmds("#part(violin)[ c4-mf>@a d-!pp@a ]"), ["Dynamic(\"mf\")", "HairpinDim(Some(\"a\"))", "HairpinEnd(Some(\"a\"))", "Dynamic(\"pp\")"]);
        // All three at once: `-!f>` is `-!f->`, in every spelling.
        let turn = ["HairpinCresc(None)", "HairpinEnd(None)", "Dynamic(\"f\")", "HairpinDim(None)"];
        for src in ["c4-< d-!f-> e", "c4-< d-!f> e", "c4-< d #!f> e"] {
            assert_eq!(cmds(&format!("#part(violin)[ {src} ]")), turn, "{src}");
        }
        assert_eq!(cmds("#part(violin)[ c4-<@a d-!mp<@a ]")[1..], ["HairpinEnd(Some(\"a\"))", "Dynamic(\"mp\")", "HairpinCresc(Some(\"a\"))"]);
        // `#f!` points to `-!f`.
        let (_, diags, _) = parse("#part(violin)[ c4-< d #f! ]");
        assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains("write `-!f`")), "{diags:?}");
        // No hairpin-first form: `#<f` is a hairpin glued to the note f.
        let (_, diags, _) = parse("#part(violin)[ c4-< d #<f ]");
        assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains("add a space: `#< f`")), "{diags:?}");
        // Attached and `#` spellings are the same; a lone `f` is always the note F.
        assert_eq!(cmds("#part(violin)[ a4-fp< b c d | e2-! ]"), ["Dynamic(\"fp\")", "HairpinCresc(None)", "HairpinEnd(None)"]);
        assert_eq!(cmds("#part(violin)[ a4-p #< b-f #! ]"), ["Dynamic(\"p\")", "HairpinCresc(None)", "Dynamic(\"f\")", "HairpinEnd(None)"]);
        assert_eq!(notes("#part(violin)[ a4 f g ]").len(), 3);
        assert_eq!(cmds("#part(violin)[ c4-f-< d e f-ff ]"), ["Dynamic(\"f\")", "HairpinCresc(None)", "Dynamic(\"ff\")"]);
        let (doc, diags, _) = parse("#part(drums)[ hh4-p bd-< sn ]");
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        assert_eq!(doc.parts[0].staves[0].voices[0].len(), 5);
        for (src, want) in [("#part(violin)[ c4 p d ]", "`c4-p`"), ("#part(violin)[ c4 ! ]", "`c4-!`"), ("#part(violin)[ c4-x ]", "expected a dynamic, a hairpin or a bowing after `-`")] {
            let (_, diags, _) = parse(src);
            assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains(want)), "{src}: {diags:?}");
        }
        // Commands without arguments or content drop `#`, like symbols in Typst math.
        assert_eq!(cmds("#part(violin)[ c4 fermata d mark e #mark[B] f segno ]").len(), 4);
        assert_eq!(notes("#part(violin)[ c4 fermata bf ]").iter().filter(|i| matches!(i, Item::Note { .. })).count(), 2);
        let (_, diags, _) = parse("#part(violin)[ c4 mark[B] d ]");
        assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains("needs its `#`; help: write the command with `#`, as in Typst: `#mark[B]`")), "{diags:?}");
        let (doc, diags, _) = parse("#part(triangle)[ open4 x ]");
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        assert_eq!(doc.parts[0].staves[0].voices[0].len(), 2);
        // Not a dynamic after `#!` or `#<`: the usual error for a glued note.
        let (_, diags, _) = parse("#part(violin)[ c4 #<d e ]");
        assert!(diags.iter().any(|d| d.is_error() && d.full_text().contains("add a space: `#< d`")), "{diags:?}");
    }
}

#[cfg(test)]
mod tab_tests {
    use crate::ast::Item;

    fn notes(src: &str) -> Vec<(Option<Option<u8>>, Option<u8>, Option<u8>)> {
        let (doc, diags, _) = crate::parser::parse(src);
        assert!(diags.iter().all(|d| !d.is_error()), "{:?}", diags.iter().map(|d| d.full_text()).collect::<Vec<_>>());
        doc.parts[0].staves[0].voices[0]
            .iter()
            .filter_map(|i| match i {
                Item::Note { pitch, dur, .. } => Some((pitch.tab, pitch.string, dur.map(|d| d.log))),
                Item::Skip { dur, .. } => Some((None, None, dur.map(|d| d.log + 100))),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn tab_notes_and_durations() {
        // `2v4 8`: an eighth on fret 2, string 4; `0v3 1v2` carry it on.
        assert_eq!(notes("#part(guitar)[ 2v4 8 0v3 1v2 ]"), vec![(Some(Some(2)), Some(4), Some(4)), (Some(Some(0)), Some(3), None), (Some(Some(1)), Some(2), None)]);
        // A dead note with a dotted quarter.
        assert_eq!(notes("#part(guitar)[ xv5 4. ]"), vec![(Some(None), Some(5), Some(3))]);
        // `c4v3`: a pitched note on string 3; `c4 s4` is a note and a spacer.
        assert_eq!(notes("#part(guitar)[ c4v3 ]"), vec![(None, Some(3), Some(3))]);
        assert_eq!(notes("#part(guitar)[ cv3 c4v2 ]"), vec![(None, Some(3), None), (None, Some(2), Some(3))]);
        assert_eq!(notes("#part(guitar)[ cs4 ]"), vec![(None, None, Some(3))]);
        assert_eq!(notes("#part(guitar)[ c4 s4 ]"), vec![(None, None, Some(3)), (None, None, Some(103))]);
    }
}

/// A notehead written on a pitch, over an earlier one on the same pitch.
/// At a command that goes inside a chord, round some of its notes:
/// `<c #accidental(dx: -0.3)[ef] g>`.
fn starts_chord_part(s: &str) -> bool {
    let name = s.strip_prefix('#').map(|s| &s[..s.find(|c| !is_ident_char(c)).unwrap_or(s.len())]);
    matches!(name, Some("notehead" | "head" | "accidental" | "note" | "tie"))
}

/// An accidental in an argument, by name or by its sign: `flat`, `f`, `♭`.
fn accidental_word(s: &str) -> Option<&str> {
    Some(match s {
        "flat" => "f",
        "sharp" => "s",
        "natural" => "n",
        "double-sharp" => "ss",
        "double-flat" => "ff",
        s => s,
    })
}

/// The choices in the `values` of a parameter: `up | down | auto`.
fn choices(values: &str) -> impl Iterator<Item = &str> {
    values.split('|').map(str::trim)
}

/// The value of an option read into an adjustment, checked against its
/// `values`; `None` for `auto`, where that is the same as not written. The error says what was expected.
fn own_value(p: &commands::Param, v: &str) -> Result<Option<String>, String> {
    match p.values {
        "bool" => match v {
            "true" | "on" | "yes" => Ok(Some("true".into())),
            "false" | "off" | "no" => Ok(Some("false".into())),
            _ => Err("`true` or `false`".into()),
        },
        "number" => match v.parse::<f64>() {
            Ok(n) if n > 0.0 && n <= 100.0 => Ok(Some(n.to_string())),
            _ => Err(format!("a number of staff spaces, e.g. `{}: 1.5`", p.name)),
        },
        values => {
            // The signs of the accidentals, as `#trill` takes them.
            let v = match v {
                "f" | "b" | "♭" => "flat",
                "s" | "#" | "♯" => "sharp",
                "n" | "♮" => "natural",
                "ss" | "x" | "##" | "𝄪" => "double-sharp",
                "ff" | "bb" | "𝄫" => "double-flat",
                v => v,
            };
            match v {
                // (A note's stem can go back to the usual side, under a set rule.)
                "auto" if p.name != "stem" && choices(values).any(|c| c == "auto") => Ok(None),
                v if choices(values).any(|c| c == v) => Ok(Some(v.to_string())),
                _ => Err(choices(values).map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", ")),
            }
        }
    }
}

/// A chords line with each of its symbols adjusted by `outer` as well.
fn each_symbol(line: Vec<Item>, outer: &Tweak) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::with_capacity(line.len() * 2);
    for item in line {
        match item {
            Item::Tuplet { num, den, unit, items, span } => out.push(Item::Tuplet { num, den, unit, items: each_symbol(items, outer), span }),
            Item::ChordSymbol(_, span) | Item::Symbol { span, .. } => {
                if let Some(Item::Cmd { cmd: Command::TweakNext(own), .. }) = out.last_mut() {
                    **own = std::mem::take(&mut **own).within(outer);
                } else {
                    out.push(Item::Cmd { cmd: Command::TweakNext(Box::new(outer.clone())), span });
                }
                out.push(item);
            }
            item => out.push(item),
        }
    }
    out
}

/// Whether [`on_each`] marks anything in `music`, its grace notes included.
fn any_marked(music: &[Item], notes: bool, rests: bool) -> bool {
    let inside = |items: &Vec<Item>| any_marked(items, notes, rests);
    music.iter().any(|i| match i {
        Item::Note { .. } | Item::Chord { .. } | Item::Slash { .. } | Item::Slashes { .. } => notes,
        Item::Rest { .. } | Item::MeasureRest { .. } | Item::BarRepeat { .. } => rests,
        Item::Repeat { .. } => true,
        Item::Tuplet { items, .. } | Item::Grace { items, .. } | Item::Cue { items, .. } | Item::Ossia { items, .. } | Item::Cadenza { items, .. } => inside(items),
        Item::Voices { voices: v, .. } | Item::Divisi { divisions: v, .. } => v.iter().any(inside),
        _ => false,
    })
}

/// `music` with `mark` after each of its notes and slashes (`notes`) and
/// rests (`rests`), also in the blocks inside it.
fn on_each(music: Vec<Item>, notes: bool, rests: bool, graces: bool, mark: &[Item]) -> Vec<Item> {
    let inside = |items: Vec<Item>| on_each(items, notes, rests, graces, mark);
    let mut out = Vec::with_capacity(music.len() * 2);
    let mut music = music.into_iter().peekable();
    while let Some(item) = music.next() {
        let marked = match &item {
            Item::Note { .. } | Item::Chord { .. } | Item::Slash { .. } | Item::Slashes { .. } => notes,
            Item::Rest { .. } | Item::MeasureRest { .. } | Item::BarRepeat { .. } => rests,
            Item::Repeat { .. } => true,
            _ => false,
        };
        out.push(match item {
            Item::Tuplet { num, den, unit, items, span } => Item::Tuplet { num, den, unit, items: inside(items), span },
            Item::Grace { items, slash } if graces => Item::Grace { items: inside(items), slash },
            Item::Cue { cue, items, span } => Item::Cue { cue, items: inside(items), span },
            Item::Ossia { spec, items, span } => Item::Ossia { spec, items: inside(items), span },
            Item::Cadenza { spec, items, span } => Item::Cadenza { spec, items: inside(items), span },
            Item::Voices { voices, span } => Item::Voices { voices: voices.into_iter().map(inside).collect(), span },
            Item::Divisi { spec, divisions, span } => Item::Divisi { spec, divisions: divisions.into_iter().map(inside).collect(), span },
            item => item,
        });
        if !marked {
            continue;
        }
        // After what is written on the note itself, which wins.
        while music.peek().is_some_and(|i| matches!(i, Item::Cmd { cmd, .. } if !matches!(cmd, Command::TweakNext(_)))) {
            out.extend(music.next());
        }
        out.extend(mark.iter().cloned());
    }
    out
}
