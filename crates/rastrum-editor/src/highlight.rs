//! Highlighting with the grammar every other editor uses: the Sublime syntax
//! generated from the TextMate grammar (`typst/rastrum/rastrum.sublime-syntax`),
//! so a new command is highlighted here once it is in that grammar.

use std::ops::Range;
use std::sync::LazyLock;

use syntect::parsing::{ParseState, ScopeStack, SyntaxDefinition, SyntaxSet, SyntaxSetBuilder};

use crate::buffer::Touched;

const GRAMMAR: &str = include_str!("../../../typst/rastrum/rastrum.sublime-syntax");

static SYNTAX: LazyLock<SyntaxSet> = LazyLock::new(|| {
    let mut b = SyntaxSetBuilder::new();
    b.add(SyntaxDefinition::load_from_str(GRAMMAR, true, None).expect("the generated grammar loads"));
    b.build()
});

/// What a stretch of text is, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Token {
    Text,
    Comment,
    /// Structure: `#part`, `#set`.
    Keyword,
    Command,
    Pitch,
    Number,
    Operator,
    Barline,
    Str,
    Name,
    Option,
    Dynamic,
    Punctuation,
    Invalid,
}

/// The first prefix that fits the innermost scope wins.
const SCOPES: &[(&str, Token)] = &[
    ("comment", Token::Comment),
    ("invalid", Token::Invalid),
    ("keyword.control", Token::Keyword),
    ("keyword.operator.barline", Token::Barline),
    ("keyword", Token::Operator),
    ("support.function.command", Token::Command),
    ("support.function", Token::Dynamic),
    ("support.constant", Token::Number),
    ("variable.parameter.pitch", Token::Pitch),
    ("variable.parameter.option", Token::Option),
    ("variable.language", Token::Pitch),
    ("variable", Token::Name),
    ("constant.character.accidental", Token::Pitch),
    ("constant", Token::Number),
    ("string", Token::Str),
    ("entity", Token::Name),
    ("punctuation.definition.string", Token::Str),
    ("punctuation", Token::Punctuation),
];

fn token(stack: &ScopeStack) -> Token {
    for scope in stack.as_slice().iter().rev() {
        let name = scope.build_string();
        if let Some((_, t)) = SCOPES.iter().find(|(p, _)| name.starts_with(p)) {
            return *t;
        }
    }
    Token::Text
}

#[derive(Clone, PartialEq)]
struct State {
    parse: ParseState,
    scopes: ScopeStack,
}

struct Line {
    /// The state the line was read from.
    from: State,
    to: State,
    tokens: Vec<(Range<usize>, Token)>,
}

/// The highlighting of one text, kept line by line.
#[derive(Default)]
pub struct Highlighter {
    lines: Vec<Option<Line>>,
    /// Lines before this one are up to date.
    clean: usize,
    plain: bool,
}

impl Highlighter {
    /// `plain`: not Rastrum, so nothing is coloured.
    pub fn new(lines: usize, plain: bool) -> Highlighter {
        Highlighter { lines: (0..lines).map(|_| None).collect(), clean: 0, plain }
    }

    /// The text changed: read those lines again.
    pub fn touch(&mut self, t: &Touched) {
        self.lines.splice(t.lines.clone(), (0..t.new).map(|_| None));
        self.clean = self.clean.min(t.lines.start);
    }

    /// Bring the lines up to `last` up to date.
    pub fn read<'a>(&mut self, last: usize, line: impl Fn(usize) -> &'a str) {
        if self.plain {
            return;
        }
        let last = (last + 1).min(self.lines.len());
        while self.clean < last {
            let i = self.clean;
            let from = match i.checked_sub(1).and_then(|p| self.lines[p].as_ref()) {
                Some(p) => p.to.clone(),
                None => State { parse: ParseState::new(&SYNTAX.syntaxes()[0]), scopes: ScopeStack::new() },
            };
            // An edit rarely changes how the lines after it are read.
            if !self.lines[i].as_ref().is_some_and(|l| l.from == from) {
                self.lines[i] = Some(parse(from, line(i)));
            }
            self.clean += 1;
        }
    }

    pub fn tokens(&self, line: usize) -> &[(Range<usize>, Token)] {
        self.lines.get(line).and_then(Option::as_ref).map_or(&[], |l| &l.tokens)
    }
}

fn parse(from: State, text: &str) -> Line {
    let State { mut parse, mut scopes } = from.clone();
    let whole = format!("{text}\n");
    let ops = parse.parse_line(&whole, &SYNTAX).unwrap_or_default();
    let mut tokens: Vec<(Range<usize>, Token)> = vec![];
    let mut at = 0;
    let mut push = |r: Range<usize>, t: Token| {
        if r.is_empty() {
            return;
        }
        match tokens.last_mut() {
            Some((l, last)) if *last == t => l.end = r.end,
            _ => tokens.push((r, t)),
        }
    };
    for (i, op) in ops {
        let i = i.min(text.len());
        push(at..i, token(&scopes));
        at = at.max(i);
        let _ = scopes.apply(&op);
    }
    push(at..text.len(), token(&scopes));
    Line { from, to: State { parse, scopes }, tokens }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::Buffer;

    fn shown(b: &Buffer, h: &Highlighter, line: usize) -> Vec<(String, Token)> {
        h.tokens(line).iter().map(|(r, t)| (b.line(line)[r.clone()].to_string(), *t)).collect()
    }

    #[test]
    fn colours_music_and_commands() {
        let b = Buffer::new("#part(flute)[ c4 | ] // end");
        let mut h = Highlighter::new(1, false);
        h.read(0, |i| b.line(i));
        let t = shown(&b, &h, 0);
        for want in [("#part", Token::Keyword), ("c", Token::Pitch), ("4", Token::Number), ("|", Token::Barline), ("// end", Token::Comment)] {
            assert!(t.iter().any(|(s, k)| s.trim() == want.0 && *k == want.1), "{want:?} in {t:?}");
        }
    }

    #[test]
    fn an_edit_reaches_the_lines_after_it() {
        let mut b = Buffer::new("#part(flute)[\n c4\n d\n]");
        let mut h = Highlighter::new(4, false);
        h.read(3, |i| b.line(i));
        assert!(shown(&b, &h, 2).iter().any(|(_, t)| *t == Token::Pitch));
        // Open a comment above.
        b.replace(0..0, "/*\n");
        b.take_touched().iter().for_each(|t| h.touch(t));
        h.read(9, |i| b.line(i));
        assert_eq!(shown(&b, &h, 3), [(" d".to_string(), Token::Comment)]);
        b.undo();
        b.take_touched().iter().for_each(|t| h.touch(t));
        h.read(9, |i| b.line(i));
        assert!(shown(&b, &h, 2).iter().any(|(_, t)| *t == Token::Pitch));
    }
}
