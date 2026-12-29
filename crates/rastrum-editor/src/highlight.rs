//! Highlighting with the grammar every other editor uses: the Sublime syntax
//! generated from the TextMate grammar (`typst/rastrum/rastrum.sublime-syntax`),
//! so a new command is highlighted here once it is in that grammar.

use std::io::Cursor;
use std::ops::Range;
use std::sync::LazyLock;

use syntect::highlighting::{Color, Theme, ThemeSet};
use syntect::parsing::{ParseState, ScopeStack, SyntaxDefinition, SyntaxSet, SyntaxSetBuilder};

use crate::buffer::Touched;

const GRAMMAR: &str = include_str!("../../../typst/rastrum/rastrum.sublime-syntax");

static SYNTAX: LazyLock<SyntaxSet> = LazyLock::new(|| {
    let mut b = SyntaxSetBuilder::new();
    b.add(SyntaxDefinition::load_from_str(GRAMMAR, true, None).expect("the generated grammar loads"));
    b.build()
});

/// The code themes of the book (`docs/templates`), light and dark, so that code
/// looks the same in both.
pub static THEMES: LazyLock<[Theme; 2]> = LazyLock::new(|| {
    [include_bytes!("../../../docs/templates/rastrum-light.tmTheme").as_slice(), include_bytes!("../../../docs/templates/rastrum-dark.tmTheme")]
        .map(|t| ThemeSet::load_from_reader(&mut Cursor::new(t)).expect("the book's code themes load"))
});

static COLOURS: LazyLock<[syntect::highlighting::Highlighter<'static>; 2]> = LazyLock::new(|| {
    let [light, dark] = &*THEMES;
    [light, dark].map(syntect::highlighting::Highlighter::new)
});

/// The colour of a stretch of text in each theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ink {
    light: Color,
    dark: Color,
}

impl Ink {
    pub fn color(self, dark: bool) -> iced::Color {
        rgb(if dark { self.dark } else { self.light })
    }
}

/// A colour of a theme file.
pub fn rgb(c: Color) -> iced::Color {
    iced::Color::from_rgb8(c.r, c.g, c.b)
}

fn ink(stack: &ScopeStack) -> Ink {
    let [light, dark] = COLOURS.each_ref().map(|h| h.style_for_stack(stack.as_slice()).foreground);
    Ink { light, dark }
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
    tokens: Vec<(Range<usize>, Ink)>,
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

    pub fn tokens(&self, line: usize) -> &[(Range<usize>, Ink)] {
        self.lines.get(line).and_then(Option::as_ref).map_or(&[], |l| &l.tokens)
    }
}

fn parse(from: State, text: &str) -> Line {
    let State { mut parse, mut scopes } = from.clone();
    let whole = format!("{text}\n");
    let ops = parse.parse_line(&whole, &SYNTAX).unwrap_or_default();
    let mut tokens: Vec<(Range<usize>, Ink)> = vec![];
    let mut at = 0;
    let mut push = |r: Range<usize>, t: Ink| {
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
        push(at..i, ink(&scopes));
        at = at.max(i);
        let _ = scopes.apply(&op);
    }
    push(at..text.len(), ink(&scopes));
    Line { from, to: State { parse, scopes }, tokens }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::Buffer;

    fn shown(b: &Buffer, h: &Highlighter, line: usize) -> Vec<(String, Ink)> {
        h.tokens(line).iter().map(|(r, t)| (b.line(line)[r.clone()].to_string(), *t)).collect()
    }

    fn light(hex: u32) -> impl Fn(&Ink) -> bool {
        move |i| i.light == Color { r: (hex >> 16) as u8, g: (hex >> 8) as u8, b: hex as u8, a: 255 }
    }

    #[test]
    fn colours_music_and_commands_as_the_book_does() {
        let b = Buffer::new("#part(flute)[ c4 | ] // end");
        let mut h = Highlighter::new(1, false);
        h.read(0, |i| b.line(i));
        let t = shown(&b, &h, 0);
        for (want, color) in [("#part", 0x22659A), ("c", 0x3F6478), ("4", 0x7A5C17), ("|", 0x686B70), ("// end", 0x686B70)] {
            assert!(t.iter().any(|(s, i)| s.trim() == want && light(color)(i)), "{want} in {t:?}");
        }
    }

    #[test]
    fn an_edit_reaches_the_lines_after_it() {
        let mut b = Buffer::new("#part(flute)[\n c4\n d\n]");
        let mut h = Highlighter::new(4, false);
        let comment = |h: &Highlighter| h.tokens(2).iter().all(|(_, i)| light(0x686B70)(i));
        h.read(3, |i| b.line(i));
        assert!(!comment(&h));
        // Open a comment above.
        b.replace(0..0, "/*\n");
        b.take_touched().iter().for_each(|t| h.touch(t));
        h.read(9, |i| b.line(i));
        assert_eq!(shown(&b, &h, 3).len(), 1);
        assert!(comment(&h));
        b.undo();
        b.take_touched().iter().for_each(|t| h.touch(t));
        h.read(9, |i| b.line(i));
        assert!(!comment(&h));
    }
}
