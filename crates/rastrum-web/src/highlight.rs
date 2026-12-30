//! Colouring with the grammar every other editor uses: the Sublime syntax
//! generated from the TextMate grammar (`typst/rastrum/rastrum.sublime-syntax`),
//! so a new command is coloured here once it is in that grammar.

use std::sync::LazyLock;

use serde_json::{json, Value};
use syntect::parsing::{ParseState, ScopeStack, SyntaxDefinition, SyntaxSet, SyntaxSetBuilder};

const GRAMMAR: &str = include_str!("../../../typst/rastrum/rastrum.sublime-syntax");

static SYNTAX: LazyLock<SyntaxSet> = LazyLock::new(|| {
    let mut b = SyntaxSetBuilder::new();
    b.add(SyntaxDefinition::load_from_str(GRAMMAR, true, None).expect("the generated grammar loads"));
    b.build()
});

/// The page's class for each group of scopes, grouped as in the book's code
/// themes (`docs/templates/*.tmTheme`). The longest that fits decides.
const CLASSES: &[(&str, &[&str])] = &[
    ("comment", &["comment", "punctuation.definition.comment"]),
    ("keyword", &["keyword", "storage", "entity.name.tag", "markup.heading", "entity.name.section", "support.function", "entity.name.function", "variable.function"]),
    ("operator", &["keyword.operator"]),
    ("type", &["entity.name.type", "support.type", "support.class", "entity.other.attribute-name", "variable.other.member", "entity.name.label", "support.constant", "variable.parameter"]),
    ("number", &["constant.numeric", "constant.language", "constant.character", "constant.other"]),
    ("string", &["string", "markup.raw", "markup.inline.raw"]),
    ("invalid", &["invalid"]),
];

fn class(stack: &ScopeStack) -> &'static str {
    let fits = |scope: &str, prefix: &str| scope.strip_prefix(prefix).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    stack
        .as_slice()
        .iter()
        .rev()
        .find_map(|s| {
            let scope = s.build_string();
            let all = CLASSES.iter().flat_map(|(class, prefixes)| prefixes.iter().map(move |p| (*class, *p)));
            all.filter(|(_, p)| fits(&scope, p)).max_by_key(|(_, p)| p.len()).map(|(class, _)| class)
        })
        .unwrap_or("")
}

#[derive(Clone, PartialEq)]
struct State {
    parse: ParseState,
    scopes: ScopeStack,
}

struct Line {
    text: String,
    /// The state the line was read from.
    from: State,
    to: State,
    /// UTF-16 lengths and classes.
    tokens: Vec<(usize, &'static str)>,
}

/// The colours of a text, kept line by line.
#[derive(Default)]
pub struct Highlighter {
    lines: Vec<Line>,
}

impl Highlighter {
    /// Read a text. Gives the lines that changed: `at`, how many lines there
    /// the `lines` replace (`old`), and their tokens, as `[length, class]`; and
    /// `had`, how many lines there were, by which the page can tell that this
    /// is a new engine that has not read the text before.
    pub fn update(&mut self, text: &str) -> Value {
        let new: Vec<&str> = text.split('\n').collect();
        let same = self.lines.iter().zip(&new).take_while(|(l, t)| l.text == **t).count();
        let rest = self.lines.len().min(new.len()) - same;
        let mut tail = self.lines.iter().rev().zip(new.iter().rev()).take(rest).take_while(|(l, t)| l.text == **t).count();
        let mut read: Vec<Line> = vec![];
        let mut state = match same.checked_sub(1) {
            Some(i) => self.lines[i].to.clone(),
            None => State { parse: ParseState::new(&SYNTAX.syntaxes()[0]), scopes: ScopeStack::new() },
        };
        for (i, text) in new.iter().enumerate().skip(same) {
            // The lines after an edit are as they were, once one is read
            // from the same state as before.
            if i >= new.len() - tail {
                if self.lines[self.lines.len() - tail].from == state {
                    break;
                }
                tail -= 1;
            }
            let line = parse(state, text);
            state = line.to.clone();
            read.push(line);
        }
        let old = self.lines.len() - tail - same;
        let lines: Vec<Value> = read.iter().map(|l| json!(l.tokens)).collect();
        let had = self.lines.len();
        self.lines.splice(same..same + old, read);
        json!({ "had": had, "at": same, "old": old, "lines": lines })
    }
}

fn parse(from: State, text: &str) -> Line {
    let State { mut parse, mut scopes } = from.clone();
    let ops = parse.parse_line(&format!("{text}\n"), &SYNTAX).unwrap_or_default();
    let mut tokens: Vec<(usize, &'static str)> = vec![];
    let mut push = |part: &str, class: &'static str| {
        let len = part.encode_utf16().count();
        match tokens.last_mut() {
            _ if len == 0 => {}
            Some((l, last)) if *last == class => *l += len,
            _ => tokens.push((len, class)),
        }
    };
    let mut at = 0;
    for (i, op) in ops {
        let i = i.min(text.len()).max(at);
        push(&text[at..i], class(&scopes));
        at = i;
        let _ = scopes.apply(&op);
    }
    push(&text[at..], class(&scopes));
    Line { text: text.to_string(), from, to: State { parse, scopes }, tokens }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> Vec<(String, String)> {
        let v = Highlighter::default().update(text);
        let mut units = text.chars();
        v["lines"][0].as_array().unwrap().iter().map(|t| (units.by_ref().take(t[0].as_u64().unwrap() as usize).collect(), t[1].as_str().unwrap().into())).collect()
    }

    #[test]
    fn colours_as_the_book_does() {
        let t = shown("#part(flute)[ c4 | ] // end");
        for (text, class) in [("#part", "keyword"), ("c", "type"), ("4", "number"), ("|", "operator"), ("// end", "comment")] {
            assert!(t.iter().any(|(s, c)| s.trim() == text && c == class), "{text} in {t:?}");
        }
    }

    /// Whatever is edited, applying the changes gives what reading the whole
    /// text gives.
    #[test]
    fn changes_add_up() {
        let texts = ["", "#part(flute)[\n c4\n d\n]", "/*\n#part(flute)[\n c4\n d\n]", "/*\n#part(flute)[\n c4 */\n d\n]", "#part(flute)[\n c4\n d\n]", "#part(flute)[\n c4\n c4\n c4\n d\n]", "#part(flute)[\n c4\n c4\n d\n]", "x", ""];
        let mut h = Highlighter::default();
        let mut kept: Vec<Value> = vec![];
        for text in texts {
            let v = h.update(text);
            let (at, old) = (v["at"].as_u64().unwrap() as usize, v["old"].as_u64().unwrap() as usize);
            kept.splice(at..at + old, v["lines"].as_array().unwrap().iter().cloned());
            assert_eq!(json!(kept), Highlighter::default().update(text)["lines"], "{text}");
        }
    }

    #[test]
    fn an_edit_reads_one_line() {
        let mut h = Highlighter::default();
        h.update("#part(flute)[\n c4\n d\n e\n]");
        let v = h.update("#part(flute)[\n c4\n d8\n e\n]");
        assert_eq!((&v["at"], &v["old"], v["lines"].as_array().unwrap().len()), (&json!(2), &json!(1), 1));
    }
}
