//! Hand-written recursive-descent parser for Rastrum source.
//!
//! ```text
//! title "Minuet"
//! composer "J. S. Bach"
//! key g major
//! time 3/4
//!
//! part violin {
//!   d'4 g,8 a b c | d4 g, g |
//! }
//! ```

use std::collections::HashMap;

use crate::ast::*;
use crate::instruments;
use crate::pitch::Mode;
use crate::Diagnostic;

pub const HEADER_KEYS: &[&str] = &[
    "title", "subtitle", "composer", "arranger", "lyricist", "poet", "opus", "copyright",
    "dedication", "piece", "instrument", "date", "source", "tagline",
];

pub const DYNAMICS: &[&str] = &[
    "pppppp", "ppppp", "pppp", "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "ffff", "fffff",
    "ffffff", "sf", "sfz", "sffz", "sfp", "sfpp", "fp", "fz", "rf", "rfz", "sfzp", "n", "pf",
];

pub fn parse(src: &str) -> (Document, Vec<Diagnostic>) {
    let mut p = Parser { src, pos: 0, diags: Vec::new(), vars: HashMap::new(), drum_lines: None };
    let doc = p.document();
    (doc, p.diags)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    diags: Vec<Diagnostic>,
    vars: HashMap<String, Vec<Item>>,
    /// Some(lines) while parsing a percussion part.
    drum_lines: Option<u8>,
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

impl<'a> Parser<'a> {
    // ── scanning helpers ───────────────────────────────────────────────
    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }
    fn peek_at(&self, n: usize) -> Option<char> {
        self.src[self.pos..].chars().nth(n)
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
        if self.src[self.pos..].starts_with(s) {
            self.pos += s.len();
            true
        } else {
            false
        }
    }
    fn at_eof(&self) -> bool {
        self.pos >= self.src.len()
    }
    fn error(&mut self, start: usize, msg: impl Into<String>) {
        let end = self.pos.max(start + 1).min(self.src.len().max(start));
        self.diags.push(Diagnostic::error(self.src, Span { start, end }, msg));
    }
    fn warn(&mut self, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::warning(self.src, span, msg));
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
                            self.error(start, "unterminated block comment");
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
            if is_ident_char(c) || c == '^' && self.src[start..self.pos].starts_with("treble") || c == '+' {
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
                    self.error(start, "unterminated string");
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

    // ── document level ─────────────────────────────────────────────────
    fn document(&mut self) -> Document {
        let mut doc = Document::default();
        loop {
            self.skip_ws();
            if self.at_eof() {
                break;
            }
            let start = self.pos;
            let backslash = self.eat('\\');
            let word = self.ident();
            if word.is_empty() {
                // Music at the top level without a part: treat as an implicit part.
                if !backslash && self.looks_like_music() {
                    let items = self.music_seq(None);
                    doc.parts.push(PartDef {
                        instrument: "voice".into(),
                        name: Some(String::new()),
                        short_name: None,
                        staves: vec![StaffDef { voices: vec![items], lyrics: vec![], span: Span { start, end: self.pos } }],
                        span: Span { start, end: self.pos },
                    });
                    continue;
                }
                self.bump();
                self.error(start, "unexpected character at top level");
                continue;
            }
            match word.as_str() {
                w if HEADER_KEYS.contains(&w) => {
                    self.skip_ws();
                    match self.string() {
                        Some(s) => doc.header.push((word.clone(), s)),
                        None => self.error(start, format!("expected a quoted string after `{word}`")),
                    }
                }
                "part" => {
                    if let Some(p) = self.part(start) {
                        doc.parts.push(p);
                    }
                }
                "let" => self.let_binding(start),
                "key" | "time" | "tempo" | "partial" | "transpose" | "clef" => {
                    if let Some(cmd) = self.command_args(&word, start) {
                        doc.globals.push(Item::Cmd { cmd, span: Span { start, end: self.pos } });
                    }
                }
                _ => {
                    // Possibly bare music at top level starting with a note name.
                    self.pos = start;
                    if self.looks_like_music() {
                        let items = self.music_seq(None);
                        doc.parts.push(PartDef {
                            instrument: "voice".into(),
                            name: Some(String::new()),
                            short_name: None,
                            staves: vec![StaffDef { voices: vec![items], lyrics: vec![], span: Span { start, end: self.pos } }],
                            span: Span { start, end: self.pos },
                        });
                    } else {
                        self.pos = start + word.len() + backslash as usize;
                        self.error(start, format!("unknown top-level keyword `{word}` (expected part, let, key, time, tempo or a header field like title)"));
                    }
                }
            }
        }
        doc
    }

    fn looks_like_music(&self) -> bool {
        let rest = &self.src[self.pos..];
        let mut chars = rest.chars();
        match chars.next() {
            Some(c) if "abcdefgrR<|(".contains(c) => {
                let next = chars.next();
                c == '<' || c == '|' || c == '(' || next.map_or(true, |n| !n.is_ascii_alphabetic() || matches!(n, 'b' | 'x'))
            }
            _ => false,
        }
    }

    fn let_binding(&mut self, start: usize) {
        self.skip_ws();
        let name = self.ident();
        self.skip_ws();
        if name.is_empty() || !self.eat('=') {
            self.error(start, "expected `let name = { … }`");
            return;
        }
        self.skip_ws();
        if !self.eat('{') {
            self.error(start, "expected `{` after `let name =`");
            return;
        }
        let items = self.music_seq(Some('}'));
        self.vars.insert(name, items);
    }

    fn part(&mut self, start: usize) -> Option<PartDef> {
        self.skip_ws();
        let instrument = self.ident();
        if instrument.is_empty() {
            self.error(start, "expected an instrument after `part`, e.g. `part violin { … }`");
            return None;
        }
        let inst = instruments::lookup(&instrument);
        if inst.is_none() {
            self.warn(
                Span { start, end: self.pos },
                format!("unknown instrument `{instrument}`; using a treble-clef staff (run `rastrum instruments` for the list)"),
            );
        }
        self.drum_lines = inst.filter(|i| i.percussion).map(|i| i.staff_lines);
        self.skip_ws();
        let name = self.string();
        self.skip_ws();
        let short_name = self.string();
        self.skip_ws();
        if !self.eat('{') {
            self.error(start, "expected `{` to open the part body");
            return None;
        }
        let mut staves: Vec<StaffDef> = Vec::new();
        let mut implicit = StaffDef::default();
        let mut implicit_voice: Vec<Item> = Vec::new();
        loop {
            self.skip_ws();
            if self.at_eof() {
                self.error(start, "unterminated part (missing `}`)");
                break;
            }
            if self.eat('}') {
                break;
            }
            let s = self.pos;
            let word = self.peek_word();
            match word.as_str() {
                "staff" => {
                    self.pos += 5;
                    staves.push(self.staff(s));
                }
                "voice" => {
                    self.pos += 5;
                    self.skip_ws();
                    if self.eat('{') {
                        implicit.voices.push(self.music_seq(Some('}')));
                    } else {
                        self.error(s, "expected `{` after `voice`");
                    }
                }
                "lyrics" => {
                    self.pos += 6;
                    implicit.lyrics.push(self.lyrics(s));
                }
                _ => {
                    let items = self.music_seq_until_block();
                    implicit_voice.extend(items);
                }
            }
        }
        if !implicit_voice.is_empty() {
            implicit.voices.insert(0, implicit_voice);
        }
        if !implicit.voices.is_empty() {
            implicit.span = Span { start, end: self.pos };
            staves.insert(0, implicit);
        } else if !implicit.lyrics.is_empty() {
            if let Some(first) = staves.first_mut() {
                first.lyrics.extend(implicit.lyrics);
            }
        }
        self.drum_lines = None;
        Some(PartDef { instrument, name, short_name, staves, span: Span { start, end: self.pos } })
    }

    fn peek_word(&self) -> String {
        let rest = &self.src[self.pos..];
        let end = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
        let w = &rest[..end];
        // Only treat as a block keyword when followed by `{`.
        let after = rest[end..].trim_start();
        if after.starts_with('{') { w.to_string() } else { String::new() }
    }

    fn staff(&mut self, start: usize) -> StaffDef {
        let mut st = StaffDef::default();
        self.skip_ws();
        if !self.eat('{') {
            self.error(start, "expected `{` after `staff`");
            return st;
        }
        let mut implicit: Vec<Item> = Vec::new();
        loop {
            self.skip_ws();
            if self.at_eof() {
                self.error(start, "unterminated staff (missing `}`)");
                break;
            }
            if self.eat('}') {
                break;
            }
            let s = self.pos;
            match self.peek_word().as_str() {
                "voice" => {
                    self.pos += 5;
                    self.skip_ws();
                    self.eat('{');
                    st.voices.push(self.music_seq(Some('}')));
                }
                "lyrics" => {
                    self.pos += 6;
                    st.lyrics.push(self.lyrics(s));
                }
                _ => implicit.extend(self.music_seq_until_block()),
            }
        }
        if !implicit.is_empty() {
            st.voices.insert(0, implicit);
        }
        st.span = Span { start, end: self.pos };
        st
    }

    fn lyrics(&mut self, start: usize) -> Vec<Syllable> {
        self.skip_ws();
        if !self.eat('{') {
            self.error(start, "expected `{` after `lyrics`");
            return vec![];
        }
        let mut out = Vec::new();
        loop {
            self.skip_ws();
            if self.at_eof() {
                self.error(start, "unterminated lyrics (missing `}`)");
                break;
            }
            if self.eat('}') {
                break;
            }
            let text = if self.peek() == Some('"') {
                self.string().unwrap_or_default()
            } else {
                let s = self.pos;
                while matches!(self.peek(), Some(c) if !c.is_whitespace() && c != '}') {
                    self.bump();
                }
                self.src[s..self.pos].to_string()
            };
            if text == "|" || text == "||" || text == "|." {
                continue;
            }
            if text == "_" || text == "__" {
                out.push(Syllable { text: String::new(), hyphen: false, skip: true });
            } else if text == "--" || text == "-" {
                if let Some(last) = out.last_mut() {
                    last.hyphen = true;
                }
            } else if let Some(t) = text.strip_suffix('-') {
                out.push(Syllable { text: t.replace('~', " "), hyphen: true, skip: false });
            } else {
                out.push(Syllable { text: text.replace('~', " "), hyphen: false, skip: false });
            }
        }
        out
    }

    // ── music ──────────────────────────────────────────────────────────
    /// Parse music until a `staff`/`voice`/`lyrics` block keyword or a closing brace.
    fn music_seq_until_block(&mut self) -> Vec<Item> {
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.at_eof() || self.peek() == Some('}') {
                break;
            }
            if matches!(self.peek_word().as_str(), "staff" | "voice" | "lyrics") {
                break;
            }
            let before = self.pos;
            self.music_item(&mut items);
            if self.pos == before {
                self.bump();
            }
        }
        items
    }

    /// Parse music items until `close` (consumed) or EOF.
    fn music_seq(&mut self, close: Option<char>) -> Vec<Item> {
        let start = self.pos;
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.at_eof() {
                if close.is_some() {
                    self.error(start, "missing closing `}`");
                }
                break;
            }
            if let Some(c) = close {
                if self.eat(c) {
                    break;
                }
            }
            if close.is_none() {
                // Top-level implicit music stops at a top-level keyword.
                let rest = &self.src[self.pos..];
                if ["part ", "title ", "composer ", "let "].iter().any(|k| rest.starts_with(k)) {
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
        match c {
            '|' | ':' => {
                if let Some(kind) = self.barline() {
                    items.push(Item::Bar { kind, span: Span { start, end: self.pos } });
                } else {
                    self.bump();
                    self.error(start, "unexpected `:`");
                }
            }
            '<' => {
                self.bump();
                let mut pitches = Vec::new();
                loop {
                    self.skip_ws();
                    if self.eat('>') {
                        break;
                    }
                    if self.at_eof() {
                        self.error(start, "unterminated chord (missing `>`)");
                        break;
                    }
                    let ps = self.pos;
                    match self.pitch() {
                        Some(p) => pitches.push(p),
                        None => {
                            self.bump();
                            self.error(ps, "expected a pitch inside chord `< … >`");
                        }
                    }
                }
                let dur = self.duration();
                let arts = self.articulations();
                items.push(Item::Chord { pitches, dur, arts, span: Span { start, end: self.pos } });
            }
            '(' => {
                let postfix = self.attached_to_previous(start);
                self.bump();
                let id = self.span_id();
                items.push(Item::SlurStart { postfix, id });
            }
            ')' => {
                self.bump();
                let id = self.span_id();
                items.push(Item::SlurEnd { id });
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
                items.push(Item::Tie);
            }
            '"' => {
                let s = self.string().unwrap_or_default();
                items.push(Item::ChordSymbol(s));
            }
            '{' => {
                self.bump();
                let inner = self.music_seq(Some('}'));
                items.extend(inner);
            }
            '\\' => self.command(items),
            '0'..='9' => {
                // Tuplet: 3{ … }, 3:2{ … } or 3/2{ … }
                let num = self.number().unwrap_or(3);
                let den = if self.eat(':') || self.eat('/') { self.number() } else { None };
                self.skip_ws();
                if !self.eat('{') {
                    self.error(start, "a number in music starts a tuplet: write `3{ c8 d e }` or `5:4{ … }`");
                    return;
                }
                let inner = self.music_seq(Some('}'));
                let den = den.unwrap_or_else(|| default_tuplet_den(num));
                items.push(Item::Tuplet { num, den, items: inner, span: Span { start, end: self.pos } });
            }
            'r' | 's' | 'R' if !self.next_is_word_char(1) || self.is_dur_digit(1) || self.peek_at(1) == Some('*') => {
                self.bump();
                match c {
                    'R' => {
                        let _ = self.duration();
                        let count = if self.eat('*') { self.number().unwrap_or(1) } else { 1 };
                        items.push(Item::MeasureRest { count, span: Span { start, end: self.pos } });
                    }
                    'r' => {
                        let dur = self.duration();
                        let arts = self.articulations();
                        items.push(Item::Rest { dur, arts, span: Span { start, end: self.pos } });
                    }
                    _ => {
                        let dur = self.duration();
                        items.push(Item::Skip { dur, span: Span { start, end: self.pos } });
                    }
                }
            }
            c if c.is_ascii_alphabetic() => {
                match self.pitch() {
                    Some(pitch) => {
                        let dur = self.duration();
                        let arts = self.articulations();
                        items.push(Item::Note { pitch, dur, arts, span: Span { start, end: self.pos } });
                    }
                    None => {
                        let w = self.ident();
                        if w.is_empty() {
                            self.bump();
                        }
                        let hint = if self.drum_lines.is_some() {
                            "unknown drum name"
                        } else {
                            "expected a note (a–g), rest (r), or command (\\…)"
                        };
                        self.error(start, format!("{hint}: `{w}`"));
                    }
                }
            }
            _ => {
                self.bump();
                self.error(start, format!("unexpected character `{c}`"));
            }
        }
    }

    /// Optional span name after a slur/hairpin token: `@name`.
    fn span_id(&mut self) -> Option<String> {
        if self.peek() == Some('@') {
            self.bump();
            let id = self.ident();
            if id.is_empty() {
                let p = self.pos;
                self.error(p.saturating_sub(1), "expected a name after `@`, e.g. `(@a` or `\\<@a`");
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
    fn pitch(&mut self) -> Option<PitchSpec> {
        let start = self.pos;
        if let Some(lines) = self.drum_lines {
            // Drum names are alphabetic words (plus '-').
            let mut end = self.pos;
            for (i, ch) in self.src[self.pos..].char_indices() {
                if ch.is_ascii_alphabetic() || ch == '-' {
                    end = self.pos + i + ch.len_utf8();
                } else {
                    break;
                }
            }
            let word = &self.src[self.pos..end];
            if instruments::lookup_drum(word, lines).is_some() {
                self.pos = end;
                return Some(PitchSpec {
                    step: 0,
                    alter: 0,
                    octave_marks: 0,
                    force_accidental: false,
                    cautionary: false,
                    drum: Some(word.to_string()),
                    span: Span { start, end },
                });
            }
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
        let mut alter = 0i8;
        let mut force = false;
        loop {
            match self.peek() {
                Some('#') => alter += 1,
                Some('x') => alter += 2,
                Some('b') => alter -= 1,
                Some('n') => force = true,
                _ => break,
            }
            self.bump();
        }
        if self.next_is_word_char(0) {
            // e.g. `cat` – not a pitch.
            self.pos = start;
            return None;
        }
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
        Some(PitchSpec {
            step,
            alter,
            octave_marks,
            force_accidental: force,
            cautionary,
            drum: None,
            span: Span { start, end: self.pos },
        })
    }

    fn duration(&mut self) -> Option<Duration> {
        let start = self.pos;
        let n = self.number()?;
        let Some(log) = Duration::denominator_to_log(n) else {
            self.error(start, format!("invalid duration `{n}` (use 1, 2, 4, 8, 16, 32, 64, 128 or 0 for a breve)"));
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

    fn command(&mut self, items: &mut Vec<Item>) {
        let start = self.pos;
        self.bump(); // backslash
        let push = |items: &mut Vec<Item>, cmd: Command, end: usize| {
            items.push(Item::Cmd { cmd, span: Span { start, end } });
        };
        match self.peek() {
            Some('<') => {
                self.bump();
                let id = self.span_id();
                push(items, Command::HairpinCresc(id), self.pos);
                return;
            }
            Some('>') => {
                self.bump();
                let id = self.span_id();
                push(items, Command::HairpinDim(id), self.pos);
                return;
            }
            Some('!') => {
                self.bump();
                let id = self.span_id();
                push(items, Command::HairpinEnd(id), self.pos);
                return;
            }
            _ => {}
        }
        let name = self.ident();
        if name.is_empty() {
            self.error(start, "expected a command name after `\\`");
            return;
        }
        if DYNAMICS.contains(&name.as_str()) {
            push(items, Command::Dynamic(name), self.pos);
            return;
        }
        let art = match name.as_str() {
            "staccato" => Some(Articulation::Staccato),
            "tenuto" => Some(Articulation::Tenuto),
            "marcato" => Some(Articulation::Marcato),
            "accent" => Some(Articulation::Accent),
            "staccatissimo" => Some(Articulation::Staccatissimo),
            "fermata" => Some(Articulation::Fermata),
            "trill" | "tr" => Some(Articulation::Trill),
            "turn" => Some(Articulation::Turn),
            "mordent" => Some(Articulation::Mordent),
            "prall" => Some(Articulation::Prall),
            "upbow" => Some(Articulation::UpBow),
            "downbow" => Some(Articulation::DownBow),
            "harmonic" | "flageolet" => Some(Articulation::Harmonic),
            "open" => Some(Articulation::Open),
            "stopped" => Some(Articulation::Stopped),
            "snap" | "snappizz" => Some(Articulation::Snap),
            "breath" | "breathe" => Some(Articulation::Breath),
            "caesura" => Some(Articulation::Caesura),
            _ => None,
        };
        if let Some(a) = art {
            push(items, Command::Articulation(a), self.pos);
            return;
        }
        match name.as_str() {
            "tuplet" | "times" => {
                self.skip_ws();
                let num = self.number().unwrap_or(3);
                let den = if self.eat('/') || self.eat(':') { self.number() } else { None }
                    .unwrap_or_else(|| default_tuplet_den(num));
                self.skip_ws();
                if !self.eat('{') {
                    self.error(start, "expected `{` after \\tuplet n/m");
                    return;
                }
                let inner = self.music_seq(Some('}'));
                items.push(Item::Tuplet { num, den, items: inner, span: Span { start, end: self.pos } });
            }
            "grace" | "acciaccatura" | "appoggiatura" | "slashed-grace" => {
                self.skip_ws();
                let inner = if self.eat('{') {
                    self.music_seq(Some('}'))
                } else {
                    let mut v = Vec::new();
                    self.music_item(&mut v);
                    v
                };
                items.push(Item::Grace { items: inner, slash: name == "acciaccatura" || name == "slashed-grace" });
            }
            _ => {
                if let Some(cmd) = self.command_args(&name, start) {
                    if let Command::Var(v) = &cmd {
                        match self.vars.get(v) {
                            Some(body) => items.extend(body.clone()),
                            None => self.error(start, format!("unknown command or variable `\\{v}`")),
                        }
                    } else {
                        push(items, cmd, self.pos);
                    }
                }
            }
        }
    }

    /// Parse the arguments of a named directive. Shared by top-level and in-music use.
    fn command_args(&mut self, name: &str, start: usize) -> Option<Command> {
        let cmd = match name {
            "key" => {
                self.skip_ws();
                let ps = self.pos;
                if self.eat_str("none") || self.eat_str("open") || self.eat_str("atonal") {
                    return Some(Command::KeyNone);
                }
                let saved = self.drum_lines.take();
                let tonic = self.pitch();
                self.drum_lines = saved;
                let Some(tonic) = tonic else {
                    self.error(ps, "expected a key, e.g. `key d major` or `key f# minor`");
                    return None;
                };
                self.skip_ws();
                let ms = self.pos;
                let mode_word = self.ident();
                let mode = if mode_word.is_empty() {
                    Mode::Major
                } else {
                    match Mode::parse(&mode_word) {
                        Some(m) => m,
                        None => {
                            self.pos = ms;
                            self.error(ms, format!("unknown mode `{mode_word}` (major, minor, dorian, phrygian, lydian, mixolydian, locrian)"));
                            Mode::Major
                        }
                    }
                };
                Command::Key { tonic, mode }
            }
            "time" => {
                self.skip_ws();
                let ts = self.pos;
                if self.eat_str("common") || (self.peek() == Some('C') && self.peek_at(1) != Some('|') && { self.bump(); true }) {
                    Command::Time(TimeSpec::Common)
                } else if self.eat_str("cut") || self.eat_str("C|") {
                    Command::Time(TimeSpec::Cut)
                } else {
                    let mut nums = vec![];
                    loop {
                        match self.number() {
                            Some(n) => nums.push(n),
                            None => break,
                        }
                        if !self.eat('+') {
                            break;
                        }
                    }
                    if nums.is_empty() || !self.eat('/') {
                        self.error(ts, "expected a time signature like `3/4`, `6/8`, `2+3/8`, `common` or `cut`");
                        return None;
                    }
                    let Some(den) = self.number() else {
                        self.error(ts, "expected a denominator in the time signature");
                        return None;
                    };
                    if nums.len() == 1 {
                        Command::Time(TimeSpec::Fraction(nums[0], den))
                    } else {
                        Command::Time(TimeSpec::Additive(nums, den))
                    }
                }
            }
            "clef" => {
                self.skip_ws();
                let s = self.pos;
                let c = if self.peek() == Some('"') { self.string().unwrap_or_default() } else { self.ident() };
                if crate::instruments::ClefKind::parse(&c).is_none() {
                    self.error(s, format!("unknown clef `{c}` (treble, bass, alto, tenor, treble_8, bass_8, percussion, …)"));
                    return None;
                }
                Command::Clef(c)
            }
            "tempo" => {
                self.skip_ws();
                let text = self.string();
                self.skip_ws();
                let save = self.pos;
                let mut beat = None;
                let mut bpm = None;
                if let Some(d) = self.duration() {
                    self.skip_ws();
                    if self.eat('=') {
                        self.skip_ws();
                        let s = self.pos;
                        while matches!(self.peek(), Some(c) if c.is_ascii_digit() || c == '-' || c == '–' || c == '~') {
                            self.bump();
                        }
                        beat = Some(d);
                        bpm = Some(self.src[s..self.pos].to_string());
                    } else {
                        self.pos = save;
                    }
                }
                if text.is_none() && beat.is_none() {
                    self.error(start, "expected `tempo \"Allegro\"`, `tempo 4=120` or both");
                    return None;
                }
                Command::Tempo(TempoSpec { text, beat, bpm })
            }
            "partial" | "pickup" | "anacrusis" => {
                self.skip_ws();
                match self.duration() {
                    Some(d) => Command::Partial(d),
                    None => {
                        self.error(start, "expected a duration after \\partial, e.g. `\\partial 4`");
                        return None;
                    }
                }
            }
            "transpose" => {
                self.skip_ws();
                let w = self.ident();
                if w != "written" && w != "concert" {
                    self.error(start, "expected `transpose written` or `transpose concert`");
                    return None;
                }
                Command::Transpose(w)
            }
            "text" | "markup" | "above" => {
                self.skip_ws();
                Command::TextAbove(self.string().unwrap_or_default())
            }
            "textbelow" | "below" | "expr" => {
                self.skip_ws();
                Command::TextBelow(self.string().unwrap_or_default())
            }
            "mark" | "rehearsal" => {
                self.skip_ws();
                Command::Rehearsal(self.string())
            }
            "volta" | "ending" => {
                self.skip_ws();
                let s = if self.peek() == Some('"') {
                    self.string().unwrap_or_default()
                } else {
                    let n = self.number().map(|n| format!("{n}.")).unwrap_or_default();
                    n
                };
                Command::Volta(s)
            }
            "ottava" | "8va" | "8vb" | "15ma" | "loco" => {
                let n = match name {
                    "8va" => 1,
                    "8vb" => -1,
                    "15ma" => 2,
                    "loco" => 0,
                    _ => {
                        self.skip_ws();
                        let neg = self.eat('-');
                        let v = self.number().unwrap_or(0) as i8;
                        if neg { -v } else { v }
                    }
                };
                Command::Ottava(n)
            }
            "segno" => Command::Segno,
            "coda" => Command::Coda,
            "ped" | "pedal" | "sustainOn" => Command::Pedal,
            "pedup" | "unped" | "sustainOff" => Command::PedalUp,
            "break" | "linebreak" => Command::Break,
            "stemup" | "voiceOne" => Command::StemUp,
            "stemdown" | "voiceTwo" => Command::StemDown,
            "stemauto" | "oneVoice" => Command::StemAuto,
            "cresc" => Command::HairpinCresc(self.span_id()),
            "dim" | "decresc" => Command::HairpinDim(self.span_id()),
            other => Command::Var(other.to_string()),
        };
        Some(cmd)
    }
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
        let (doc, diags) = parse(src);
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        doc.parts[0].staves[0].voices[0].clone()
    }

    #[test]
    fn basic_notes() {
        let items = notes("part violin { c4 d8. eb16 f#2 bb, a'' }");
        assert_eq!(items.len(), 6);
        match &items[2] {
            Item::Note { pitch, dur, .. } => {
                assert_eq!(pitch.step, 2);
                assert_eq!(pitch.alter, -1);
                assert_eq!(dur.unwrap().log, 5);
            }
            _ => panic!(),
        }
        match &items[4] {
            Item::Note { pitch, .. } => {
                assert_eq!((pitch.step, pitch.alter, pitch.octave_marks), (6, -1, -1));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn articulations_and_double_accidentals() {
        let items = notes("part flute { cx4*> dbb8_^ }");
        match &items[0] {
            Item::Note { pitch, arts, .. } => {
                assert_eq!(pitch.alter, 2);
                assert_eq!(arts, &vec![Articulation::Staccato, Articulation::Accent]);
            }
            _ => panic!(),
        }
        match &items[1] {
            Item::Note { pitch, arts, .. } => {
                assert_eq!(pitch.alter, -2);
                assert_eq!(arts, &vec![Articulation::Tenuto, Articulation::Marcato]);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn structure() {
        let src = r#"
            title "Test"
            key d major
            time 3/4
            let motif = { d8 e f# }
            part piano "Piano" {
              staff { \motif <d f# a>4 | }
              staff { d,2. | }
            }
            part soprano { a4( b) c | lyrics { Glo- ri- a } }
            part drums { hh8 hh sn4 bd }
        "#;
        let (doc, diags) = parse(src);
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        assert_eq!(doc.header[0].1, "Test");
        assert_eq!(doc.globals.len(), 2);
        assert_eq!(doc.parts.len(), 3);
        assert_eq!(doc.parts[0].staves.len(), 2);
        assert_eq!(doc.parts[0].staves[0].voices[0].len(), 5);
        assert_eq!(doc.parts[1].staves[0].lyrics[0].len(), 3);
        match &doc.parts[2].staves[0].voices[0][2] {
            Item::Note { pitch, .. } => assert_eq!(pitch.drum.as_deref(), Some("sn")),
            other => panic!("{other:?}"),
        }
    }
}
