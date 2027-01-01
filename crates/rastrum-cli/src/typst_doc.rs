//! The scores in a Typst document: Rastrum written in it (```` ```rastrum ````
//! blocks, and strings and raw text given to the package's functions), the
//! `.ras` files it reads for them, and the documents it is made of.

use std::collections::HashMap;
use std::ops::Range;

use typst_syntax::ast::{Ident, ImportItem, ModuleImport, Str};
use typst_syntax::{LinkedNode, SyntaxKind};

/// The functions of the package that take a score first.
const FUNCTIONS: &[&str] = &[
    "score",
    "score-document",
    "part-scores",
    "engrave",
    "engrave-measured",
    "check",
    "diagnose",
    "musicxml",
    "midi",
    "music-font-request",
    "load-includes",
    "part-labels",
    "movement-titles",
];

/// Rastrum written in a document.
#[derive(Clone, Debug, PartialEq)]
pub struct Snippet {
    /// Between the quotes or backticks.
    pub at: Range<usize>,
    /// Typst's escapes in it, if it is a string.
    escapes: Vec<Range<usize>>,
    string: bool,
}

/// What a document has.
#[derive(Debug, Default)]
pub struct Found {
    pub snippets: Vec<Snippet>,
    /// The files that are read for a score, as they are written.
    pub reads: Vec<String>,
    /// The documents it includes and imports.
    pub documents: Vec<String>,
}

pub fn find(text: &str) -> Found {
    let root = typst_syntax::parse(text);
    let root = LinkedNode::new(&root);
    let mut names = Names::default();
    names.collect(&root);
    let mut found = Found::default();
    visit(&root, &names, &mut found);
    found.snippets.sort_by_key(|s| s.at.start);
    found.snippets.dedup();
    found
}

/// The names a document gives to things.
#[derive(Default)]
struct Names<'a> {
    /// What variables are set to, each time they are.
    lets: HashMap<&'a str, Vec<LinkedNode<'a>>>,
    /// `s` in `#import "…rastrum…": score as s`, and the function it is.
    renamed: HashMap<&'a str, &'a str>,
    /// The document imports the package, or a copy of it.
    rastrum: bool,
}

impl<'a> Names<'a> {
    fn collect(&mut self, node: &LinkedNode<'a>) {
        match node.kind() {
            SyntaxKind::LetBinding => {
                let mut parts = node.children().filter(|c| is_expr(c.kind()));
                if let (Some(name), Some(value)) = (parts.next().and_then(|n| n.get().cast::<Ident>()), parts.next()) {
                    self.lets.entry(name.as_str()).or_default().push(value);
                }
            }
            SyntaxKind::ModuleImport => {
                let Some(import) = node.get().cast::<ModuleImport>() else { return };
                if node.children().find_map(|c| c.get().cast::<Str>()).is_some_and(|s| s.get().contains("rastrum")) {
                    self.rastrum = true;
                    if let Some(typst_syntax::ast::Imports::Items(items)) = import.imports() {
                        for i in items.iter() {
                            if let ImportItem::Renamed(r) = i {
                                self.renamed.insert(r.new_name().as_str(), r.original_name().as_str());
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        node.children().for_each(|c| self.collect(&c));
    }
}

fn is_expr(kind: SyntaxKind) -> bool {
    !kind.is_trivia() && !kind.is_keyword() && !matches!(kind, SyntaxKind::Eq | SyntaxKind::LeftParen | SyntaxKind::RightParen | SyntaxKind::Comma)
}

/// The function a call names, without the module it is in, and its first
/// argument that has no name.
fn call<'a>(node: &LinkedNode<'a>) -> Option<(&'a str, LinkedNode<'a>)> {
    let callee = node.children().next()?;
    let name = match callee.kind() {
        SyntaxKind::Ident => callee.get().cast::<Ident>()?,
        SyntaxKind::FieldAccess => callee.children().last()?.get().cast::<Ident>()?,
        _ => return None,
    };
    let args = node.children().find(|c| c.kind() == SyntaxKind::Args)?;
    let first = args.children().find(|c| is_expr(c.kind()) && !matches!(c.kind(), SyntaxKind::Named | SyntaxKind::Spread))?;
    Some((name.as_str(), first))
}

fn visit(node: &LinkedNode, names: &Names, out: &mut Found) {
    match node.kind() {
        SyntaxKind::Raw => {
            let lang = node.children().find(|c| c.kind() == SyntaxKind::RawLang);
            if lang.is_some_and(|l| matches!(l.leaf_text().as_str(), "rastrum" | "ras")) {
                out.snippets.extend(snippet(node));
            }
        }
        SyntaxKind::FuncCall if names.rastrum => {
            if let Some((name, source)) = call(node) {
                if FUNCTIONS.contains(names.renamed.get(name).unwrap_or(&name)) {
                    score(&source, names, 0, out);
                }
            }
        }
        SyntaxKind::ModuleImport | SyntaxKind::ModuleInclude => {
            let path = node.children().find_map(|c| c.get().cast::<Str>()).map(|s| s.get().to_string());
            out.documents.extend(path.filter(|p| !p.starts_with('@')));
        }
        _ => {}
    }
    node.children().for_each(|c| visit(&c, names, out));
}

/// The source of a score: written here, in a variable, or read from a file.
fn score(source: &LinkedNode, names: &Names, depth: usize, out: &mut Found) {
    match source.kind() {
        SyntaxKind::Str | SyntaxKind::Raw => out.snippets.extend(snippet(source)),
        SyntaxKind::Ident if depth < 8 => {
            let values = names.lets.get(source.leaf_text().as_str());
            values.into_iter().flatten().for_each(|v| score(v, names, depth + 1, out));
        }
        SyntaxKind::FuncCall => {
            if let Some(("read", path)) = call(source) {
                out.reads.extend(path.get().cast::<Str>().map(|s| s.get().to_string()));
            }
        }
        _ => {}
    }
}

fn snippet(node: &LinkedNode) -> Option<Snippet> {
    let at = node.range();
    if node.kind() == SyntaxKind::Raw {
        let fences: Vec<_> = node.children().filter(|c| matches!(c.kind(), SyntaxKind::RawDelim | SyntaxKind::RawLang)).map(|c| c.range()).collect();
        let (close, open) = fences.split_last()?;
        return Some(Snippet { at: open.last()?.end..close.start, escapes: vec![], string: false });
    }
    let text = node.leaf_text();
    let mut escapes = vec![];
    let mut i = 1;
    while let Some(j) = text.get(i..text.len() - 1)?.find('\\').map(|j| i + j) {
        let c = text[j + 1..].chars().next()?;
        i = j + 1 + c.len_utf8();
        if text[j + 1..].starts_with("u{") {
            i = j + text[j..].find('}')? + 1;
        }
        escapes.push(at.start + j..at.start + i);
    }
    Some(Snippet { at: at.start + 1..at.end - 1, escapes, string: true })
}

impl Snippet {
    /// The snippet as a score, with each byte where it is in the document:
    /// what is around it is blank, and so is what an escape has too many.
    pub fn source(&self, text: &str) -> String {
        let blank = |s: &str| -> String { s.bytes().map(|b| if b == b'\n' { '\n' } else { ' ' }).collect() };
        let mut out = blank(&text[..self.at.start]);
        let mut from = self.at.start;
        let mut quoted = false;
        for e in &self.escapes {
            out.push_str(&text[from..e.start]);
            let (c, known) = unescape(&text[e.clone()]);
            let pad = " ".repeat(e.len() - c.len());
            // A quote keeps its blank outside the string.
            let closes = c == "\"" && quoted && !out.trim_end_matches(' ').ends_with('\\');
            quoted ^= known && c == "\"" && !out.trim_end_matches(' ').ends_with('\\');
            out.push_str(&if closes { c + &pad } else { pad + &c });
            from = e.end;
        }
        out.push_str(&text[from..self.at.end]);
        out.push_str(&blank(&text[self.at.end..]));
        out
    }

    /// Where to put `replacement` in the document for these bytes of
    /// [`Snippet::source`], and how it is written there.
    pub fn place(&self, at: Range<usize>, replacement: &str) -> (Range<usize>, String) {
        let cut = |i: usize| self.escapes.iter().find(|e| e.start < i && i < e.end);
        let at = cut(at.start).map_or(at.start, |e| e.start)..cut(at.end).map_or(at.end, |e| e.end);
        (at, if self.string { replacement.replace('\\', "\\\\").replace('"', "\\\"") } else { replacement.to_string() })
    }
}

/// What an escape in a Typst string stands for, and whether it is one.
fn unescape(e: &str) -> (String, bool) {
    let c = match &e[1..] {
        "n" => Some('\n'),
        "r" => Some('\r'),
        "t" => Some('\t'),
        "\\" => Some('\\'),
        "\"" => Some('"'),
        u => u.strip_prefix("u{").and_then(|u| u.strip_suffix('}')).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32),
    };
    c.map_or_else(|| (e.to_string(), false), |c| (c.to_string(), true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippets(text: &str) -> Vec<String> {
        find(text).snippets.iter().map(|s| s.source(text).trim().to_string()).collect()
    }

    #[test]
    fn finds_the_scores_of_a_document() {
        let doc = r#####"
#import "@preview/rastrum:0.2.0": score, engrave as draw, rastrum-blocks
#import "@preview/rastrum:0.2.0"
#show: rastrum-blocks
```rastrum
one
```
Text `inline`, and ```ras two```. ```typst #score("not this") ```
#score(style: (a: 1), "three")
#score(``` four```)
#let src = "five"
#let other = ("no", 1)
#rastrum.score-document(src, paper: "a4")
#draw(read("six.ras"), loader: p => read(p))
#let data = read("seven.ras")
#score(data)
#text("no") #image("no.png")
// #score("no")
#include "chapter.typ"
#import "lib/tools.typ": *
"#####;
        assert_eq!(snippets(doc), ["one", "two", "three", "four", "five"]);
        let found = find(doc);
        assert_eq!(found.reads, ["six.ras", "seven.ras"]);
        assert_eq!(found.documents, ["chapter.typ", "lib/tools.typ"]);
        // Another package's `score`.
        assert!(snippets("#import \"@preview/games:1.0.0\": score\n#score(\"3-1\")").is_empty());
    }

    #[test]
    fn a_snippet_keeps_its_places() {
        let doc = "é #import \"rastrum.typ\": score\n#score(\"#part(violin)[ \\\"a\\\" c4\\n d\\u{5b} ]\") after";
        let s = &find(doc).snippets[0];
        let source = s.source(doc);
        assert_eq!(source.len(), doc.len());
        assert_eq!(source.trim(), "#part(violin)[  \"a\"  c4 \n d     [ ]");
        assert_eq!((source.find("c4"), source.find("violin")), (doc.find("c4"), doc.find("violin")));
        // From the closing quote: all of its escape goes.
        let q = source.rfind('"').unwrap();
        assert_eq!(s.place(q..q + 1, "x\"\\"), (q..q + 2, "x\\\"\\\\".to_string()));
    }
}
