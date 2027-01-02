//! Mistakes in a score's Typst code, found before Typst evaluates it.
//!
//! A Typst package cannot catch an error from `eval`: Typst would report a
//! mistake in a score's markup inside the package. So the plugin parses the
//! Typst code itself, with Typst's own parser, and reports what is certain to
//! fail at its place in the score (E0204): syntax errors, and names that
//! nothing defines. Other mistakes (a wrong type, an argument a function does
//! not take) only show when the code runs.
//!
//! Anything reported here stops the compilation, so when in doubt a mistake
//! is left for Typst to find.

use std::collections::HashSet;
use std::ops::Range;

use rastrum_core::commands::DYNAMICS;
use rastrum_core::source::{Sources, TypstKind, TypstSource};
use rastrum_core::{Diagnostic, Output};
use typst_syntax::{LinkedNode, Source, SyntaxKind};

/// The Typst version whose syntax the plugin knows, `typst-syntax`'s. Other
/// versions may accept other code, so theirs is not checked.
const TYPST: [u32; 2] = [0, 15];

/// What the package tells the plugin about the Typst it runs in: `typst` in
/// the options.
#[derive(Default, serde::Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Host {
    /// Typst's version (`(0, 15, 1)`).
    version: Vec<u32>,
    /// The names Typst's standard library defines.
    names: HashSet<String>,
    /// The names of the document's own (`scope:`) that the score's Typst code
    /// may use, if they are known.
    scope: Option<HashSet<String>>,
    /// Whether the header fields are typeset.
    header: Option<bool>,
}

impl Host {
    /// The host the options describe, if its syntax is the plugin's.
    pub fn of(opts: &serde_json::Value) -> Option<Host> {
        let host: Host = serde_json::from_value(opts.get("typst")?.clone()).ok()?;
        host.version.starts_with(&TYPST).then_some(host)
    }

    /// Whether Typst code of this kind can use `name`.
    fn defines(&self, kind: TypstKind, name: &str) -> bool {
        if self.names.is_empty() || name == "std" || self.names.contains(name) {
            return true;
        }
        match kind {
            TypstKind::Text | TypstKind::Block if DYNAMICS.contains(&name) => true,
            TypstKind::Text if name == "glyph" => true,
            // (Few scores have markup that uses the document's names, and more
            // have a name misspelt.)
            TypstKind::Text | TypstKind::Block | TypstKind::Argument => self.scope.as_ref().is_some_and(|s| s.contains(name)),
            TypstKind::Header | TypstKind::Rule => self.scope.as_ref().is_none_or(|s| s.contains(name)),
        }
    }
}

/// The mistakes in all the Typst code of a score, or, with its engraving, in
/// the code that this engraving has Typst evaluate.
pub fn check(sources: &Sources, host: &Host, engraved: Option<&Output>) -> Vec<Diagnostic> {
    let used = engraved.map(|out| Used::new(out, host.header.unwrap_or(true)));
    let mut out: Vec<Diagnostic> = vec![];
    for t in &sources.typst {
        if used.as_ref().is_some_and(|u| !u.has(t)) {
            continue;
        }
        // The definitions of the score's blocks, written before it.
        let prelude: String = sources.definitions_for(t).iter().flat_map(|d| &d.statements).map(|s| format!("#{s}\n")).collect();
        for (range, message, hints) in errors(t, host, &prelude) {
            let d = t.error(sources, range, message, hints);
            // A file included twice is read twice.
            if !out.iter().any(|o| (&o.file, o.start, o.end, &o.message) == (&d.file, d.start, d.end, &d.message)) {
                out.push(d);
            }
        }
    }
    out
}

/// The Typst code of an engraving.
struct Used<'a> {
    texts: HashSet<&'a str>,
    blocks: HashSet<&'a str>,
    header: Vec<&'a str>,
    /// `text()` arguments of texts and of set rules.
    args: HashSet<&'a str>,
    /// Transforms of show rules.
    shows: HashSet<&'a str>,
}

impl<'a> Used<'a> {
    fn new(out: &'a Output, header: bool) -> Used<'a> {
        let texts = || out.systems.iter().flat_map(|s| &s.texts);
        // `score` shows the headings of a work even without its header.
        let movements = || out.movements.iter().filter(|_| header || out.movements.len() > 1);
        let fields: Vec<_> = out.header.iter().filter(|_| header).map(|f| (0, f)).chain(movements().flat_map(|m| m.header.iter().map(|f| (m.scope, f)))).collect();
        // A rule is evaluated for the texts in its scope that it applies to.
        let places: HashSet<(u32, &str)> =
            texts().map(|t| (t.scope, t.role)).chain(fields.iter().map(|(scope, (k, _))| (*scope, k.as_str()))).chain(movements().map(|m| (m.scope, "movement-heading"))).collect();
        let rules = || places.iter().flat_map(|&(scope, role)| out.scopes.get(scope as usize).into_iter().flatten().filter(move |r| r.applies(role)));
        let is_set = |r: &&rastrum_core::rules::RuleOut| r.kind == rastrum_core::ast::RuleKind::Set;
        Used {
            texts: texts().filter(|t| t.markup && !rastrum_core::ast::SymbolKind::is_role(t.role)).map(|t| t.text.trim()).collect(),
            blocks: out.typst.iter().map(|b| b.code.as_str()).collect(),
            header: fields.iter().filter_map(|(_, (_, v))| v.as_str()).collect(),
            args: texts().map(|t| t.args.as_str()).filter(|a| !a.is_empty()).chain(rules().filter(is_set).map(|r| r.body.as_str())).collect(),
            shows: rules().filter(|r| !is_set(r)).map(|r| r.body.as_str()).collect(),
        }
    }

    fn has(&self, t: &TypstSource) -> bool {
        match t.kind {
            TypstKind::Text => self.texts.contains(t.code.as_str()),
            // What a block defines is evaluated wherever its content goes.
            TypstKind::Block => self.blocks.contains(t.code.as_str()),
            TypstKind::Header => self.header.iter().any(|h| h.trim() == t.code),
            TypstKind::Argument => {
                let arg = format!("{}{}", t.before.trim_start_matches("#text("), t.code);
                // Arguments are joined with commas.
                self.args.iter().any(|a| a.match_indices(&arg).any(|(i, _)| (i == 0 || a[..i].ends_with(", ")) && matches!(a[i + arg.len()..].chars().next(), None | Some(','))))
            }
            TypstKind::Rule => self.shows.contains(t.code.as_str()),
        }
    }
}

type Error = (Range<usize>, String, Vec<String>);

/// The mistakes in one piece of Typst code, with their places in its
/// [`program`](TypstSource::program), which `prelude` goes before.
fn errors(t: &TypstSource, host: &Host, prelude: &str) -> Vec<Error> {
    let source = Source::detached(format!("{prelude}{}", t.program()));
    let shift = |r: Range<usize>| r.start - prelude.len()..r.end - prelude.len();
    let root = LinkedNode::new(source.root());
    let mut out = vec![];
    if source.root().diagnosis().errors {
        // The nodes and the messages both come in the order of the text.
        let messages = source.root().errors_and_warnings().0;
        let mut places = vec![];
        error_places(&root, &mut places);
        // (A mistake in the prelude is the block's that it comes from.)
        if places.iter().any(|r| r.start < prelude.len()) {
            return out;
        }
        out.extend(places.into_iter().zip(messages).map(|(r, e)| (shift(r), e.message.to_string(), e.hints.iter().map(|h| h.v.to_string()).collect())));
        return out;
    }
    let mut names = Names::default();
    names.bindings(&root);
    if names.imports {
        return out;
    }
    let code = prelude.len() + t.before.len()..prelude.len() + t.before.len() + t.code.len();
    // A show rule's function runs for each text it selects, unless the rule
    // selects by content, which may match nothing.
    let runs = t.kind == TypstKind::Rule && (t.before == "#show: " || t.before.starts_with("#show <"));
    names.uses(&root, runs.then_some(code.start), &mut |range, name| {
        if code.contains(&range.start) && !host.defines(t.kind, name) {
            let mut hints = vec![];
            if name.contains('-') {
                hints.push(format!("if you meant to use subtraction, try adding spaces around the minus sign{}: `{}`", if name.matches('-').count() == 1 { "" } else { "s" }, name.replace('-', " - ")));
            }
            out.push((shift(range), format!("unknown variable: {name}"), hints));
        }
    });
    out
}

fn error_places(node: &LinkedNode, out: &mut Vec<Range<usize>>) {
    if node.kind() == SyntaxKind::Error {
        out.push(node.range());
    }
    node.children().for_each(|c| error_places(&c, out));
}

/// The names a piece of Typst code defines, wherever it does: scopes are not
/// told apart.
#[derive(Default)]
struct Names {
    bound: HashSet<String>,
    /// It imports a module, which may define any name.
    imports: bool,
}

impl Names {
    fn bindings(&mut self, node: &LinkedNode) {
        match node.kind() {
            SyntaxKind::ModuleImport => self.imports = true,
            SyntaxKind::Params | SyntaxKind::Destructuring => self.bind_all(node),
            SyntaxKind::LetBinding | SyntaxKind::Closure | SyntaxKind::ForLoop => {
                if let Some(name) = node.children().find(|c| c.kind() == SyntaxKind::Ident) {
                    self.bind_all(&name);
                }
            }
            _ => {}
        }
        node.children().for_each(|c| self.bindings(&c));
    }

    fn bind_all(&mut self, node: &LinkedNode) {
        if node.kind() == SyntaxKind::Ident {
            self.bound.insert(node.leaf_text().to_string());
        }
        node.children().for_each(|c| self.bind_all(&c));
    }

    /// Calls `found` with each name used that the code does not define, where
    /// the code is sure to run: not in a branch or a loop, nor in a function,
    /// except the one that starts at `runs`.
    fn uses(&self, node: &LinkedNode, runs: Option<usize>, found: &mut dyn FnMut(Range<usize>, &str)) {
        let first_ident = |n: &LinkedNode| n.children().position(|c| c.kind() == SyntaxKind::Ident);
        match node.kind() {
            SyntaxKind::Ident => {
                let name = node.leaf_text();
                if !self.bound.contains(name.as_str()) {
                    found(node.range(), name);
                }
            }
            SyntaxKind::Conditional | SyntaxKind::WhileLoop | SyntaxKind::ForLoop => {}
            SyntaxKind::Closure if runs != Some(node.offset()) => {}
            // `a and b` may not get to `b`.
            SyntaxKind::Binary if node.children().any(|c| matches!(c.kind(), SyntaxKind::And | SyntaxKind::Or)) => {
                if let Some(c) = node.children().next() {
                    self.uses(&c, runs, found);
                }
            }
            // The field of `a.b`: only `a` is a name.
            SyntaxKind::FieldAccess => {
                if let Some(c) = node.children().next() {
                    self.uses(&c, runs, found);
                }
            }
            // The key of `key: value`.
            SyntaxKind::Named => {
                let key = first_ident(node);
                node.children().enumerate().filter(|(i, _)| Some(*i) != key || *i != 0).for_each(|(_, c)| self.uses(&c, runs, found));
            }
            _ => node.children().for_each(|c| self.uses(&c, runs, found)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn host(scope: serde_json::Value, header: bool) -> serde_json::Value {
        let names = ["text", "red", "upper", "emph", "strong", "sys", "it", "box", "h", "calc", "range"];
        json!({ "name": "m.ras", "typst": { "version": [0, 15, 1], "names": names, "scope": scope, "header": header } })
    }

    fn render(src: &str, opts: &serde_json::Value) -> Result<Vec<u8>, String> {
        crate::render_impl(src.as_bytes(), opts.to_string().as_bytes(), b"", b"", b"")
    }

    #[test]
    fn knows_the_syntax_of_the_locked_typst() {
        let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock")).unwrap();
        assert!(lock.contains(&format!("name = \"typst-syntax\"\nversion = \"{}.{}.", TYPST[0], TYPST[1])), "update `TYPST` with typst-syntax");
    }

    #[test]
    fn typst_mistakes_are_drawn_in_the_score() {
        let opts = host(json!([]), true);
        for (src, at, message) in [
            ("#part(violin)[ c4^#markup[*dolce] d e f ]", "1:27", "unclosed delimiter"),
            ("#part(violin)[ c4^#markup[a #foo] d e f ]", "1:30", "unknown variable: foo"),
            ("#part(violin)[ c4^#markup(fill: rde)[hi] d e f ]", "1:33", "unknown variable: rde"),
            ("#set info(title: [A #bar])\n#part(violin)[ c4 d e f ]", "1:22", "unknown variable: bar"),
            ("#set text(fill: blu)\n#part(violin)[ c4 d e f ]", "1:17", "unknown variable: blu"),
            ("#show markup: it => upper(ti)\n#part(violin)[ c4^\"x\" d e f ]", "1:27", "unknown variable: ti"),
            ("#show \"x\": nope\n#part(violin)[ c4^\"x\" d e f ]", "1:12", "unknown variable: nope"),
            ("#show markup.where(text: \"x\"): nope\n#part(violin)[ c4^\"x\" d e f ]", "1:32", "unknown variable: nope"),
            ("#part(violin)[ #show markup: nope\nc4^\"x\" d e f ]", "1:30", "unknown variable: nope"),
        ] {
            let e = render(src, &opts).expect_err(src);
            assert!(e.contains(&format!("error[E0204]: {message}")) && e.contains(&format!(" m.ras:{at}\n")), "{src}\n{e}");
        }
    }

    #[test]
    fn code_that_may_run_is_left_to_typst() {
        let opts = host(json!(["frame"]), false);
        for src in [
            "#part(violin)[ c4^#markup[#p #let x = 1; #x #calc.foo #text(fill: red)[y] $foo$] d e f ]",
            "#part(violin)[ c4^#markup[#if sys.version > version(1, 0) [#foo]] d e f ]",
            "#part(violin)[ c4^#markup[#import \"a.typ\": *; #foo] d e f ]",
            "#part(violin)[ c4^#markup[#(1, 2).map(n => n) #let f((a, b), c: 1, ..d) = [#a#b#c#d]] d e f ]",
            "#show markup: frame\n#part(violin)[ c4^\"x\" d e f ]",
            "#show \"never\": it => foo\n#part(violin)[ c4^\"x\" d e f ]",
            // The flute has staff text, but not under this rule.
            "#part(violin)[ #show markup: nope\nc4 d e f ]\n#part(flute)[ c4^\"x\" d e f ]",
            "#show markup.where(text: \"y\"): nope\n#part(violin)[ c4^\"x\" d e f ]",
            // Not typeset: no rehearsal mark, no header, an unused variable.
            "#show mark: nope\n#part(violin)[ c4 d e f ]",
            "#set info(title: [A #bar])\n#part(violin)[ c4 d e f ]",
            "#let m = [ c4^#markup[*x] ]\n#part(violin)[ c4 d e f ]",
        ] {
            if let Err(e) = render(src, &opts) {
                panic!("{src}\n{e}");
            }
        }
    }

    #[test]
    fn other_typst_versions_are_not_checked() {
        let src = "#part(violin)[ c4^#markup[*dolce] d e f ]";
        let mut opts = host(json!([]), true);
        opts["typst"]["version"] = json!([0, 16, 0]);
        assert!(render(src, &opts).is_ok());
        assert!(render(src, &json!({})).is_ok());
    }

    #[test]
    fn check_and_diagnose_report_typst_mistakes() {
        let src = b"#let m = [ c4^#markup[*x] ]\n#part(violin)[ c4^#markup[#foo] d e f ]";
        let opts = host(json!(null), true).to_string();
        let found: Vec<Diagnostic2> = serde_json::from_slice(&crate::check_impl(src, b"", opts.as_bytes()).unwrap()).unwrap();
        let typst: Vec<_> = found.iter().filter(|d| d.code == "E0204").map(|d| (d.line, d.column)).collect();
        assert_eq!(typst, [(1, 23), (2, 28)]);
        let report: serde_json::Value = serde_json::from_slice(&crate::diagnose_impl(src, opts.as_bytes(), b"").unwrap()).unwrap();
        assert_eq!(report["ok"], false);
        assert!(report["text"].as_str().unwrap().contains("unknown variable: foo"), "{report}");
    }

    #[derive(serde::Deserialize)]
    struct Diagnostic2 {
        code: String,
        line: usize,
        column: usize,
    }
}
