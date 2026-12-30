//! Typst written in a score: ```` ```typst … ``` ```` blocks, as a Typst document
//! holds ```` ```rastrum … ``` ```` ones.
//!
//! A block between the parts and movements is typeset where it is written
//! (a preface, performance notes, a legend), and what it defines with `#let`
//! and `#import` can be used in all the Typst code of the score: markup, show
//! rules and header fields. The host evaluates the blocks; the engraver says
//! where each goes ([`TypstOut`]) and gives the definitions as code that
//! returns them ([`definitions`]).

use std::collections::BTreeMap;
use std::ops::Range;

use serde::Serialize;
use typst_syntax::ast::{AstNode, Expr, Imports, LetBinding, ModuleImport, SetRule};
use typst_syntax::{SyntaxKind, SyntaxNode};

use crate::ast::{Document, TypstBlock};
use crate::render::{InlineGlyphs, Output};

/// A block's fences and what is between them, as byte ranges.
#[derive(Clone, Debug, PartialEq)]
pub struct Fence {
    /// The opening backticks and the language.
    pub open: Range<usize>,
    pub code: Range<usize>,
    /// After the closing backticks, or the end of the text without them.
    pub end: usize,
    pub closed: bool,
    /// The language: `typst`, `typ`, or what else is written.
    pub lang: Range<usize>,
}

impl Fence {
    /// Whether the block says it is Typst.
    pub fn is_typst(&self, text: &str) -> bool {
        matches!(&text[self.lang.clone()], "typst" | "typ")
    }
}

/// The raw block that starts at `at`: three backticks or more, a language, and
/// the text up to as many backticks.
pub fn fence_at(text: &str, at: usize) -> Option<Fence> {
    let rest = text.get(at..)?;
    let ticks = rest.bytes().take_while(|b| *b == b'`').count();
    if ticks < 3 {
        return None;
    }
    let lang = rest[ticks..].bytes().take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')).count();
    let start = at + ticks;
    let from = start + lang;
    let close = text[from..].find(&rest[..ticks]).map(|i| from + i);
    let code = from..close.unwrap_or(text.len());
    Some(Fence { open: at..from, end: close.map_or(text.len(), |c| c + ticks), closed: close.is_some(), code, lang: start..from })
}

/// What a block of Typst holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Contents {
    /// Its `let` and `import` statements at the top level, without `#`.
    pub definitions: Vec<String>,
    /// Code that evaluates to a dictionary of what they define; empty if
    /// there are none.
    pub defs: String,
    /// It has more than definitions and rules: something to typeset.
    pub shows: bool,
    /// It breaks pages or sets up its own (`#pagebreak()`, `#set page(…)`).
    pub pages: bool,
    /// The code without its `#set page(…)` rules, if it has any: for a score
    /// that is not on pages of its own.
    pub flow: Option<String>,
}

/// Read a block's code.
pub fn contents(code: &str) -> Contents {
    let root = typst_syntax::parse(code);
    let mut c = Contents::default();
    // Entries of the dictionary: each name once, as the last definition of a
    // name is the one that counts anyway.
    let mut names: Vec<String> = vec![];
    let mut modules = 0;
    let name = |n: &str, names: &mut Vec<String>| {
        let entry = format!("({n}: {n})");
        if !names.contains(&entry) {
            names.push(entry);
        }
    };
    let mut flow = String::new();
    for node in root.children() {
        if node.kind() == SyntaxKind::SetRule && has_pages(node) {
            flow.truncate(flow.trim_end_matches('#').len());
            c.flow = Some(String::new());
        } else {
            flow.push_str(&node.full_text());
        }
    }
    c.flow = c.flow.map(|_| flow);
    for node in root.children() {
        match node.kind() {
            SyntaxKind::LetBinding => {
                let Some(b) = node.cast::<LetBinding>() else { continue };
                b.kind().bindings().iter().for_each(|n| name(n.as_str(), &mut names));
                c.definitions.push(node.full_text().to_string());
            }
            SyntaxKind::ModuleImport => {
                let Some(i) = node.cast::<ModuleImport>() else { continue };
                c.definitions.push(node.full_text().to_string());
                if let Some(n) = i.new_name() {
                    name(n.as_str(), &mut names);
                }
                match i.imports() {
                    Some(Imports::Items(items)) => items.iter().for_each(|n| name(n.bound_name().as_str(), &mut names)),
                    Some(Imports::Wildcard) => {
                        names.push(format!("dictionary(__rastrum-module-{modules})"));
                        modules += 1;
                    }
                    None if i.new_name().is_none() => {
                        if let Ok(n) = i.bare_name() {
                            name(&n, &mut names);
                        }
                    }
                    None => {}
                }
            }
            SyntaxKind::SetRule | SyntaxKind::ShowRule | SyntaxKind::Hash | SyntaxKind::Semicolon | SyntaxKind::Space | SyntaxKind::Parbreak | SyntaxKind::LineComment | SyntaxKind::BlockComment => {
                c.pages |= has_pages(node);
            }
            _ => {
                c.shows = true;
                c.pages |= has_pages(node);
            }
        }
    }
    if !names.is_empty() {
        let mut k = 0;
        for node in root.children().filter(|n| n.kind() == SyntaxKind::LetBinding || n.kind() == SyntaxKind::ModuleImport) {
            c.defs.push_str(&node.full_text());
            c.defs.push('\n');
            // What `import "x.typ": *` brings is only known to Typst.
            if let Some(i) = node.cast::<ModuleImport>().filter(|i| matches!(i.imports(), Some(Imports::Wildcard))) {
                c.defs.push_str(&format!("import {} as __rastrum-module-{k}\n", i.source().to_untyped().full_text()));
                k += 1;
            }
        }
        c.defs.push_str(&format!("(:) + {}", names.join(" + ")));
    }
    c
}

/// Whether a node calls `pagebreak()` or `page(…)`, or has `set page(…)`.
fn has_pages(node: &SyntaxNode) -> bool {
    let page = |e: Expr| matches!(e, Expr::Ident(i) if matches!(i.as_str(), "page" | "pagebreak"));
    match node.kind() {
        SyntaxKind::SetRule if node.cast::<SetRule>().is_some_and(|s| page(s.target())) => return true,
        SyntaxKind::FuncCall if node.cast::<typst_syntax::ast::FuncCall>().is_some_and(|f| page(f.callee())) => return true,
        // (A function runs where it is called.)
        SyntaxKind::Closure => return false,
        _ => {}
    }
    node.children().any(has_pages)
}

/// The definitions of a block as Typst code: a dictionary of them.
pub fn definitions(code: &str) -> String {
    contents(code).defs
}

/// Where a block's content goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    /// Above the heading of a movement.
    Before,
    /// Above the music: of a movement, under its heading, or of the score,
    /// under the title block.
    Start,
    /// Below the music of a movement or the score.
    End,
}

/// A block of Typst for the host to evaluate.
#[derive(Clone, Debug, Serialize)]
pub struct TypstOut {
    /// The code, as Typst markup.
    pub code: String,
    /// The folder of the file it is in, from the main file's (empty for the
    /// same): what its paths are relative to.
    pub dir: String,
    /// Code that evaluates to a dictionary of what the block defines for the
    /// Typst code after it and that of the score.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub defs: String,
    /// Where its content goes; none if there is nothing to show here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// The number of the movement that `place` is about, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub movement: Option<usize>,
    /// It breaks pages, so it goes on pages of its own.
    pub pages: bool,
    /// The code to use where the score is not on pages of its own, if that is
    /// another: without `#set page(…)`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
    /// The dynamics its text names (`#mf`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub dynamics: BTreeMap<String, InlineGlyphs>,
}

/// The blocks of a project, in the order they are evaluated: those of the
/// whole work, then those in its movements, whose definitions stay in them.
pub(crate) fn blocks(doc: &Document) -> Vec<TypstBlock> {
    let own = doc.typst.iter().cloned();
    let inner = doc.movements.iter().enumerate().flat_map(|(i, m)| m.doc.typst.iter().map(move |b| TypstBlock { movement: Some(i), ..b.clone() }));
    own.chain(inner).collect()
}

/// Put the blocks in an engraving: each with the place it has among the
/// movements engraved.
pub(crate) fn place(blocks: &[TypstBlock], total: usize, out: &mut Output) {
    let engraved = |n: usize| out.movements.iter().any(|m| m.number == n);
    let hidden = out.style.layout.template == "blank";
    let placed = |b: &TypstBlock| -> Option<(Place, Option<usize>)> {
        let own = if b.after_parts { Place::End } else { Place::Start };
        let at = match b.movement {
            Some(i) => (own, Some(i + 1)),
            None if total == 0 => (own, None),
            // It goes with the movement after it, or with the last.
            None if b.movements_before < total => (Place::Before, Some(b.movements_before + 1)),
            None => (Place::End, Some(total)),
        };
        (b.contents.shows && !hidden && at.1.is_none_or(engraved)).then_some(at)
    };
    let engrave = |b: &TypstBlock, at: Option<(Place, Option<usize>)>, defs: bool| TypstOut {
        dynamics: at.map(|_| crate::layout::dynamics_in(&b.code, out.style.dynamics.scale)).unwrap_or_default(),
        code: b.code.clone(),
        dir: b.dir.clone(),
        defs: if defs && b.movement.is_none() { b.contents.defs.clone() } else { String::new() },
        place: at.map(|a| a.0),
        movement: at.and_then(|a| a.1),
        pages: b.contents.pages,
        flow: at.and_then(|_| b.contents.flow.clone()),
    };
    // What is under the last movement's music comes after what that movement
    // has there; what it defines can be used in all of them.
    let (mut all, mut last) = (vec![], vec![]);
    for b in blocks {
        let at = placed(b);
        if b.movement.is_none() && matches!(at, Some((Place::End, Some(_)))) {
            all.push(engrave(b, None, true));
            last.push(engrave(b, at, false));
        } else {
            all.push(engrave(b, at, true));
        }
    }
    all.extend(last);
    all.retain(|b| b.place.is_some() || !b.defs.is_empty());
    out.typst = all;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engrave, Options};

    #[test]
    fn fences() {
        let t = "x ```typst a ``` y";
        let f = fence_at(t, 2).unwrap();
        assert!(f.is_typst(t) && f.closed);
        assert_eq!((&t[f.code.clone()], &t[f.end..]), (" a ", " y"));
        // More backticks hold fewer.
        let t = "````typ a ```ras c4``` b````";
        let f = fence_at(t, 0).unwrap();
        assert_eq!((&t[f.code.clone()], f.end), (" a ```ras c4``` b", t.len()));
        assert!(!fence_at("```typst a", 0).unwrap().closed);
        assert!(!fence_at("```python```", 0).unwrap().is_typst("```python```"));
        assert_eq!(fence_at("`a`", 0), None);
    }

    #[test]
    fn what_blocks_define() {
        let c = contents("#let a = 1\n#let f(x) = [#x]\n#let (b, c) = (1, 2)\n#set text(red)");
        assert_eq!(c.defs, "let a = 1\nlet f(x) = [#x]\nlet (b, c) = (1, 2)\n(:) + (a: a) + (f: f) + (b: b) + (c: c)");
        assert!(!c.shows && !c.pages);
        let c = contents("#import \"a.typ\": x, y as z\n#import \"b.typ\": *\n#import \"c.typ\"\n#import \"@preview/cetz:0.3.0\" as draw");
        assert_eq!(
            c.defs,
            "import \"a.typ\": x, y as z\nimport \"b.typ\": *\nimport \"b.typ\" as __rastrum-module-0\nimport \"c.typ\"\nimport \"@preview/cetz:0.3.0\" as draw\n(:) + (x: x) + (z: z) + dictionary(__rastrum-module-0) + (c: c) + (draw: draw)"
        );
        // One entry for a name defined twice.
        assert!(contents("#let a = 1\n#let a = 2").defs.ends_with("\n(:) + (a: a)"));
        // Only what is at the top level.
        assert_eq!(contents("Text #[#let a = 1]"), Contents { shows: true, ..Default::default() });
    }

    #[test]
    fn blocks_with_pages() {
        for (code, pages) in [("= Notes\n#pagebreak()", true), ("#set page(columns: 2)\nx", true), ("#page[x]", true), ("#let f() = pagebreak()\nx", false), ("a page", false)] {
            assert_eq!(contents(code).pages, pages, "{code}");
        }
        assert_eq!(contents("a #set page(width: 1cm)\nb").flow.as_deref(), Some("a \nb"));
        assert_eq!(contents("a #set text(red)\nb").flow, None);
    }

    fn places(src: &str, opts: &Options) -> Vec<(String, Option<Place>, Option<usize>)> {
        engrave(src, opts).unwrap_or_else(|e| panic!("{e:?}")).typst.into_iter().map(|b| (b.code, b.place, b.movement)).collect()
    }

    #[test]
    fn blocks_go_where_they_are_written() {
        let b = |c: &str, p: Place, m: Option<usize>| (c.to_string(), Some(p), m);
        let src = "```typst above```\n#part(flute)[ c1 ]\n```typst below```";
        assert_eq!(places(src, &Options::default()), [b("above", Place::Start, None), b("below", Place::End, None)]);
        // A sketch without parts ends at a block, and goes on after it.
        assert_eq!(places("c4 d e f\n```typst below```", &Options::default()), [b("below", Place::End, None)]);

        let work = "```typst #let a = 1\nfront```\n#movement(x)[ ```typst intro``` #part(flute)[ c1 ] ```typst outro``` ]\n```typst between```\n#movement(y)[ #part(flute)[ c1 ] ]\n```typst last```";
        let all = [b("#let a = 1\nfront", Place::Before, Some(1)), b("between", Place::Before, Some(2)), b("intro", Place::Start, Some(1)), b("outro", Place::End, Some(1)), b("last", Place::End, Some(2))];
        assert_eq!(places(work, &Options::default()), all);
        // On its own, a movement keeps what goes with it, and every definition.
        let second = Options { movements: Some(vec!["y".into()]), ..Default::default() };
        assert_eq!(places(work, &second), [("#let a = 1\nfront".to_string(), None, None), b("between", Place::Before, Some(2)), b("last", Place::End, Some(2))]);
        // The blank template is staves alone.
        let blank = Options { template: Some("blank".into()), ..Default::default() };
        assert_eq!(places(src, &blank), []);
    }

    #[test]
    fn a_block_in_music_is_markup() {
        let out = engrave("#part(flute)[ c4^```typst *dolce* #p``` d ```typst _x_``` e f ]", &Options::default()).unwrap();
        let texts: Vec<(&str, bool)> = out.systems[0].texts.iter().filter(|t| t.role == "expression").map(|t| (t.text.as_str(), t.markup)).collect();
        assert_eq!(texts, [("*dolce* #p", true), ("_x_", true)]);
        assert!(out.typst.is_empty());
    }

    #[test]
    fn mistakes_in_blocks() {
        let errors = |src: &str| engrave(src, &Options::default()).unwrap_err().iter().map(|d| d.full_text()).collect::<Vec<_>>().join("\n");
        assert!(errors("```typst = Notes\n#part(flute)[ c1 ]").contains("unclosed Typst block"));
        assert!(errors("```python x```\n#part(flute)[ c1 ]").contains("typst"));
        assert!(errors("#part(flute)[ c4 ```x``` ]").contains("typst"));
    }
}
