//! Completions: what may be written at the cursor.
//!
//! The command table, the style settings, the rule elements and the
//! instrument list all come from the compiler, so completion always offers
//! exactly what the compiler accepts. Where several fit, those that scores use
//! most come first (`rastrum_core::usage`).

use std::ops::Range;

use rastrum_core::commands::{self, Body, CommandDoc, ParamKind, Scope};
use rastrum_core::rules::{self, FieldKind};
use rastrum_core::usage;

use crate::syntax::{self, Node};
use crate::templates::TEMPLATES;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CompletionKind {
    Command,
    Structure,
    Argument,
    Value,
    Setting,
    Element,
    Instrument,
    Variable,
    Label,
    Dynamic,
    Template,
}

/// One completion.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Completion {
    pub label: String,
    pub kind: CompletionKind,
    /// A one-line summary: a signature, a type, an instrument's name.
    pub detail: String,
    /// Documentation, Markdown.
    pub doc: String,
    /// The text inserted, an LSP snippet when `snippet` is true.
    pub insert: String,
    pub snippet: bool,
    /// The bytes the insertion replaces: the word typed so far.
    pub replace: Range<usize>,
    /// What the editor filters on, when not the label.
    pub filter: Option<String>,
}

impl Completion {
    fn new(label: impl Into<String>, kind: CompletionKind, replace: Range<usize>) -> Self {
        let label = label.into();
        Completion { insert: label.clone(), label, kind, detail: String::new(), doc: String::new(), snippet: false, replace, filter: None }
    }
    fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = d.into();
        self
    }
    fn doc(mut self, d: impl Into<String>) -> Self {
        self.doc = d.into();
        self
    }
    fn snippet(mut self, s: impl Into<String>) -> Self {
        self.insert = s.into();
        self.snippet = true;
        self
    }
    fn insert(mut self, s: impl Into<String>) -> Self {
        self.insert = s.into();
        self
    }
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'-' || c == b'_'
}

/// Completions at `offset` in `text`.
pub fn complete(text: &str, offset: usize) -> Vec<Completion> {
    let offset = offset.min(text.len());
    if let Some(f) = syntax::fence_around(text, offset) {
        return typst_language(text, &f, offset);
    }
    if syntax::in_trivia(text, offset) {
        if let Some(g) = glyph_names(text, offset) {
            return g;
        }
        return include_paths(text, offset);
    }
    let b = text.as_bytes();
    let cx = syntax::context(text, offset);
    let mut ws = offset;
    while ws > 0 && is_word(b[ws - 1]) {
        ws -= 1;
    }
    // In music, outside names (`#bar-repeat`, `@violin-1`), `-` attaches
    // marks to notes. Elsewhere it is part of a name (`#show part-name`).
    if cx.in_music() && ws > 0 && !matches!(b[ws - 1], b'#' | b'@') && !(ws < offset && b[ws] == b'#') {
        while ws < offset && text[ws..offset].contains('-') {
            ws += text[ws..offset].find('-').unwrap() + 1;
        }
    }
    let word = ws..offset;
    let before = if ws > 0 { b[ws - 1] } else { b'\n' };

    // `#name`: a command or a variable.
    if before == b'#' && (ws < 2 || !b[ws - 2].is_ascii_alphanumeric()) {
        let hash = ws - 1..offset;
        return commands_at(text, &cx, hash);
    }
    // `@label`: a part.
    if before == b'@' {
        return labels(text, word);
    }
    // `#show element.where(…`: a field, or its value.
    if let Some((e, inside)) = where_args(text, ws) {
        return field_args(e, inside, word);
    }
    // `#show element.`: `where`.
    if before == b'.' {
        if let Some(sel) = show_selector(text, ws - 1).filter(|s| rules::element(s).is_some_and(|e| e.fields().next().is_some())) {
            return vec![Completion::new("where", CompletionKind::Command, word).detail("select by field").doc(format!("Only the `{sel}` texts with these fields.")).snippet("where($1): $0")];
        }
    }
    // `#set ` / `#show `: an element.
    let line_start = text[..ws].rfind('\n').map_or(0, |i| i + 1);
    let lead = text[line_start..ws].trim_end();
    if let Some(kw) = ["set", "show"].into_iter().find(|k| ends_with_rule(lead, k)) {
        return elements(word, kw == "show");
    }
    // `#show element: `: what to show it as.
    // Also in `it => { show element: … }`.
    let statement = lead.rsplit([';', '{']).next().unwrap_or("").trim_start();
    if let Some(sel) = statement.trim_start_matches('#').strip_prefix("show ").and_then(|l| l.strip_suffix(':')) {
        return show_bodies(sel.trim(), word);
    }
    if let Some(node) = &cx.in_args {
        return arguments(text, node, offset, word);
    }
    // `c4-` …: a dynamic, hairpin or bowing after a note.
    if before == b'-' && cx.in_music() && ws >= 2 && !b[ws - 2].is_ascii_whitespace() {
        return dynamics(word);
    }
    // `c4-!` …: the dynamic the hairpin ends on.
    if before == b'!' && cx.in_music() && ws >= 3 && b[ws - 2] == b'-' && !b[ws - 3].is_ascii_whitespace() {
        return dynamics(word).into_iter().filter(|c| commands::DYNAMICS.contains(&c.label.as_str())).collect();
    }
    // `#dynamic(dashed)[` …: what has the options.
    if cx.enclosing.last().is_some_and(|n| n == "dynamic") {
        return dynamics(word).into_iter().filter(|c| commands::DYNAMICS.contains(&c.label.as_str()) || matches!(c.label.as_str(), "<" | ">")).collect();
    }
    if let Some(p) = presets(lead, word.clone()) {
        return p;
    }
    if !cx.in_music() && !word.is_empty() {
        let mut out = templates(word.clone());
        out.push(typst_block(word));
        return out;
    }
    vec![]
}

/// What a block of Typst is for.
pub(crate) const TYPST_DOC: &str = "A block of [Typst](https://typst.app/docs). Between the parts and movements it is typeset where it is written: a preface, a legend, notes. What it defines with `#let` and `#import` can be used in all the Typst code of the score: markup, show rules and header fields. In music it is text on the note before it, like `#markup`.\n\n````rastrum\n```typst\n#let soft(it) = text(fill: gray, it)\n\n= Performance notes\nPlay the #soft[grey] notes _sotto voce_.\n```\n\n#part(flute)[ c4 d^#markup[#soft[lontano]] e f ]\n````";

/// A block of Typst, at the top level.
fn typst_block(replace: Range<usize>) -> Completion {
    let mut c = Completion::new(syntax::TYPST, CompletionKind::Structure, replace).detail("a block of Typst").doc(TYPST_DOC).snippet("```typst\n${0}\n```");
    c.filter = Some("typst".into());
    c
}

/// After three backticks: the language, and the end of the block. Nothing in
/// the block, whose code is Typst.
fn typst_language(text: &str, f: &rastrum_core::embed::Fence, offset: usize) -> Vec<Completion> {
    if offset < f.lang.start || offset > f.lang.end {
        return vec![];
    }
    let c = Completion::new("typst", CompletionKind::Structure, f.lang.clone()).detail("a block of Typst").doc(TYPST_DOC);
    // (A new block takes in all the text after it.)
    if f.closed { vec![c] } else { vec![c.snippet(format!("typst\n${{0}}\n{}", &text[f.open.start..f.lang.start]))] }
}

/// True if a line up to the cursor ends with `#set`, or with `set` where a
/// statement of a Typst function may start (`it => { set`).
fn ends_with_rule(lead: &str, kw: &str) -> bool {
    lead.strip_suffix(kw).is_some_and(|l| l.trim_end().is_empty() || l.ends_with('#') || l.trim_end().ends_with(['{', ';', ':']))
}

/// The commands that fit here, and the file's variables.
fn commands_at(text: &str, cx: &syntax::Context, replace: Range<usize>) -> Vec<Completion> {
    let music = cx.in_music();
    // The file's own variables are there to be used.
    let mut out: Vec<Completion> = variables(text)
        .into_iter()
        .map(|v| {
            let c = Completion::new(format!("#{v}"), CompletionKind::Variable, replace.clone()).insert(format!("#{v}"));
            match syntax::preset(text, &v) {
                Some(of) => c.detail(format!("a `#{of}` with options of its own")),
                None => c.detail("variable"),
            }
        })
        .collect();
    // In a text, a glyph of the music font.
    if cx.enclosing.last().and_then(|n| commands::lookup(n)).is_some_and(|(c, _)| c.body == Body::Text && c.name() != "dynamic") {
        out.push(Completion::new("#glyph", CompletionKind::Command, replace.clone()).detail("a glyph of the music font").doc(GLYPH_DOC).snippet("#glyph(\"$0\")"));
    }
    // Dynamics are mostly attached with `-`, and other names of a command
    // only matter to who types them: both come after the commands.
    let (mut dynamics, mut aliases) = (vec![], vec![]);
    for c in usage::commands() {
        let fits = match c.scope {
            Scope::TopLevel => !music,
            Scope::Note | Scope::Here => music,
            Scope::Anywhere => true,
            Scope::Structure => structure_fits(c, music),
        };
        if !fits {
            continue;
        }
        // The dynamics entry lists only a sample of names: offer them all.
        if c.names.contains(&"…") {
            for d in dynamics_by_use() {
                dynamics.push(Completion::new(format!("#{d}"), CompletionKind::Dynamic, replace.clone()).detail("dynamic").doc(c.doc).insert(format!("#{d}")));
            }
            continue;
        }
        for (i, name) in c.names.iter().enumerate() {
            let kind = if c.scope == Scope::Structure { CompletionKind::Structure } else { CompletionKind::Command };
            let mut item = Completion::new(format!("#{name}"), kind, replace.clone()).detail(c.signature()).doc(command_doc(c)).snippet(command_snippet(c, name));
            if i > 0 {
                item.detail = format!("{} (alias of #{})", item.detail, c.name());
                aliases.push(item);
            } else {
                out.push(item);
            }
        }
    }
    out.extend(dynamics);
    out.extend(aliases);
    out
}

fn dynamics_by_use() -> Vec<&'static str> {
    let mut v = commands::DYNAMICS.to_vec();
    usage::sort(&mut v, usage::DYNAMICS, |d| d);
    v
}

fn structure_fits(c: &CommandDoc, music: bool) -> bool {
    let place = c.place();
    if music {
        place.contains("part") || place.contains("music") || place.contains("staff") || place == "anywhere"
    } else {
        place.contains("top level") || place == "anywhere"
    }
}

/// `part(${1:label})[\n\t$0\n]`: required arguments as placeholders, then the body.
pub fn command_snippet(c: &CommandDoc, name: &str) -> String {
    if !c.syntax.is_empty() {
        return match c.name() {
            "let" => "#let ${1:name} = [ $0 ]".to_string(),
            "include" => "#include \"$0\"".to_string(),
            "set" => "#set ${1:element}($0)".to_string(),
            "show" => "#show ${1:element}: $0".to_string(),
            _ => format!("#{name}"),
        };
    }
    let mut s = format!("#{name}");
    // A mark is mostly written as it is; its options are offered in `(`.
    if c.is_mark() {
        return match c.name() {
            // Nothing without an option.
            "note" | "rest" | "accidental" | "dots" | "flag" => s + "($1)[$0]",
            "bar-number" => s + "($0)",
            _ if c.body == Body::Text => s + "($1)[$0]",
            _ if c.body == Body::Music && c.scope == Scope::Here => s + "[ $0 ]",
            _ => s,
        };
    }
    let mut required: Vec<_> = c.params.iter().filter(|p| p.kind == ParamKind::Required).collect();
    // With no required argument, the first optional one is worth a placeholder.
    if required.is_empty() {
        required.extend(c.params.iter().find(|p| p.kind == ParamKind::Optional));
    }
    let mut n = 1;
    if !required.is_empty() {
        let args: Vec<String> = required
            .iter()
            .map(|p| {
                let a = format!("${{{n}:{}}}", p.name);
                n += 1;
                a
            })
            .collect();
        s.push_str(&format!("({})", args.join(", ")));
    } else if c.params.iter().all(|p| p.kind == ParamKind::Named) && c.body == Body::None {
        return s;
    }
    match c.body {
        Body::Music if c.scope == Scope::Structure => s.push_str("[\n\t$0\n]"),
        Body::Music => s.push_str("[ $0 ]"),
        Body::Text => s.push_str("[$0]"),
        Body::None => {}
    }
    s
}

/// A command's documentation, Markdown.
pub fn command_doc(c: &CommandDoc) -> String {
    let mut d = format!("```rastrum\n{}\n```\n\n{}\n", c.signature(), c.doc);
    if c.takes_args() {
        d.push('\n');
        for p in c.params {
            let kind = match p.kind {
                ParamKind::Required => "",
                ParamKind::Optional => ", optional",
                ParamKind::Named => ", named",
            };
            d.push_str(&format!("- `{}` ({}{kind}): {}\n", p.name, p.values, p.doc));
        }
        if let Some(names) = c.common_names() {
            d.push_str(&format!("- As every object: {names}\n"));
        }
    }
    if c.names.len() > 1 {
        d.push_str(&format!("\nAlso written: {}\n", c.names[1..].iter().map(|n| format!("`#{n}`")).collect::<Vec<_>>().join(", ")));
    }
    if !c.example.is_empty() {
        d.push_str(&format!("\n```rastrum\n{}\n```\n", c.example));
    }
    d.push_str(&format!("\n*{}* · {}", c.category, c.place()));
    d
}

/// Variables defined with `#let` in this file.
pub fn variables(text: &str) -> Vec<String> {
    let mut v = vec![];
    fn walk(nodes: &[Node], v: &mut Vec<String>) {
        for n in nodes {
            if n.name == "let" && !n.detail.is_empty() && !v.contains(&n.detail) {
                v.push(n.detail.clone());
            }
            walk(&n.children, v);
        }
    }
    walk(&syntax::outline(text), &mut v);
    v
}

/// Part labels written in this file (`#part(violin1`).
pub fn part_labels(text: &str) -> Vec<String> {
    let mut v = vec![];
    fn walk(nodes: &[Node], v: &mut Vec<String>) {
        for n in nodes {
            if n.name == "part" && !n.detail.is_empty() && !v.contains(&n.detail) {
                v.push(n.detail.clone());
            }
            walk(&n.children, v);
        }
    }
    walk(&syntax::outline(text), &mut v);
    v
}

fn labels(text: &str, replace: Range<usize>) -> Vec<Completion> {
    part_labels(text).into_iter().map(|l| Completion::new(l, CompletionKind::Label, replace.clone()).detail("part")).collect()
}

fn elements(replace: Range<usize>, show: bool) -> Vec<Completion> {
    let mut out = vec![];
    let groups = usage::style_docs();
    for name in usage::rules() {
        let mut c = Completion::new(name, CompletionKind::Element, replace.clone());
        if let Some(e) = rules::element(name) {
            c = c.detail(if e.is_text() { "text element" } else { "element" }).doc(e.doc);
        } else if let Some(g) = groups.iter().find(|g| g.key == rules::group_named(name)) {
            c = c.detail(format!("style group: {}", g.title)).doc(g.doc);
        } else {
            c = c.detail(match name {
                "page" => "paper, margins and Typst page arguments",
                "info" => "header fields: title, composer, …",
                "score" => "settings for the full score only",
                "part" => "settings for the part scores only",
                "lead-sheet" => "settings for the lead sheet only",
                _ => "",
            });
        }
        if !show {
            c = c.snippet(format!("{name}($0)"));
        } else if !rules::OUTPUTS.contains(&name) && !rules::element(name).is_some_and(|e| e.is_text()) {
            continue;
        }
        out.push(c);
    }
    if show {
        for s in rules::TYPST_SELECTORS {
            out.push(Completion::new(*s, CompletionKind::Element, replace.clone()).detail("Typst element in text"));
        }
        out.push(Completion::new("\"text\"", CompletionKind::Element, replace.clone()).detail("this text, wherever it appears").snippet("\"$1\": $0"));
    }
    out
}

/// Elements that `#show element: none` hides.
const HIDEABLE: &[&str] = &["chords", "numerals", "figured-bass", "instrument-name", "instrument-change", "instrument-label"];

/// After `#show selector:`: `none` where the element can be hidden, and a
/// show-set rule for text.
fn show_bodies(sel: &str, replace: Range<usize>) -> Vec<Completion> {
    let mut out = vec![];
    if sel.split('.').next().is_some_and(|s| rules::OUTPUTS.contains(&s)) {
        out.push(Completion::new("it => { … }", CompletionKind::Value, replace.clone()).detail("rules for this output").doc("A function that applies set and show rules to this output, and ends with it.").snippet("it => {\n\t$0\n\tit\n}"));
    }
    let (name, all) = sel.split_once(".where(").map_or((sel, true), |(n, _)| (n, false));
    let el = rules::element(name);
    if sel.starts_with('@') || all && el.is_some_and(|e| HIDEABLE.contains(&e.name)) {
        let doc = if sel.starts_with('@') { "Read the part, for cues, but give it no staff." } else { "Hide it, with no room kept for it." };
        out.push(Completion::new("none", CompletionKind::Value, replace.clone()).detail("hide it").doc(doc));
    }
    if !sel.starts_with('@') && el.map_or(true, |e| e.is_text()) {
        out.push(Completion::new("set text(…)", CompletionKind::Value, replace.clone()).detail("style its text").snippet("set text($0)"));
    }
    out
}

/// The selector written after the last `#show` on the line, up to `end`.
fn show_selector(text: &str, end: usize) -> Option<&str> {
    let line = &text[text[..end].rfind('\n').map_or(0, |i| i + 1)..end];
    line.rfind("#show ").map(|i| line[i + "#show ".len()..].trim_start())
}

/// Inside the parentheses of `#show element.where(…)` at `at`: the element,
/// and what is written in them so far.
pub(crate) fn where_args(text: &str, at: usize) -> Option<(&'static rules::Element, &str)> {
    let (name, inside) = show_selector(text, at)?.split_once(".where(")?;
    let closed = inside.split('"').step_by(2).any(|s| s.contains(')'));
    rules::element(name).filter(|_| !closed).map(|e| (e, inside))
}

/// The fields `.where(…)` takes, or the values of the one being written.
fn field_args(e: &rules::Element, inside: &str, replace: Range<usize>) -> Vec<Completion> {
    let current = inside.rsplit(',').next().unwrap_or("");
    if let Some((name, _)) = current.split_once(':') {
        return match e.fields().find(|f| f.name == name.trim()).map(|f| f.kind) {
            Some(FieldKind::Bool) => values("bool", replace),
            Some(FieldKind::Word(w)) => values(&w.join(" | "), replace),
            _ => vec![],
        };
    }
    e.fields()
        .filter(|f| !inside.contains(&format!("{}:", f.name)))
        .map(|f| Completion::new(format!("{}:", f.name), CompletionKind::Argument, replace.clone()).detail(f.kind.describe()).doc(f.doc).snippet(format!("{}: $0", f.name)).filter_as(f.name))
        .collect()
}

/// What a command's argument list can take at the cursor.
fn arguments(text: &str, node: &Node, offset: usize, word: Range<usize>) -> Vec<Completion> {
    let args = node.args.clone().unwrap_or(offset..offset);
    let inside = &text[args.start..offset];
    // The argument being written: after the last top-level comma.
    let current = inside.rsplit(',').next().unwrap_or("").trim_start();
    let named = current.split_once(':').map(|(n, _)| n.trim());
    let positional_index = inside.matches(',').count();
    if node.name == "set" {
        let element = node.detail.as_str();
        // `#set score(page: (paper: …))`, `#set layout(page: (…))`.
        if let Some(at) = SetPath::read(element, inside) {
            return at.complete(text, word);
        }
        return match named {
            Some(n) => setting_values(text, element, n, word),
            None => setting_names(element, word),
        };
    }
    // The options of `line` in `line.with(…)`, and in `#pressure(…)` after it.
    let of = syntax::preset_of(text, node).or_else(|| syntax::preset(text, &node.name)).unwrap_or(&node.name);
    let Some((c, _)) = commands::lookup(of) else { return vec![] };
    if let Some(n) = named {
        return match c.param(n) {
            Some(_) if c.names[0] == "tuning" && n == "preset" => tunings(text, offset, word),
            Some(p) => values(p.values, word),
            None => vec![],
        };
    }
    let mut out = vec![];
    // A positional argument: its values, if the command lists them.
    if let Some(p) = c.positional().nth(positional_index) {
        if node.name == "part" && p.name == "label" {
            out.extend(instrument_ids(word.clone()));
        } else {
            out.extend(values(p.values, word.clone()));
        }
    }
    // Named arguments not given yet.
    let given = |name: &str| inside.split(',').any(|a| a.split_once(':').is_some_and(|(n, _)| n.trim() == name));
    for p in c.all_params() {
        if given(p.name) {
            continue;
        }
        // Being written now, or given already without its name.
        if p.kind == ParamKind::Required && (positional_index == 0 || !inside.split(',').next().unwrap_or("").contains(':')) {
            continue;
        }
        out.push(Completion::new(format!("{}:", p.name), CompletionKind::Argument, word.clone()).detail(p.values).doc(p.doc).snippet(format!("{}: $0", p.name)).filter_as(p.name));
    }
    out
}

/// What `#set score(…)`, `#set part(…)` and `#set lead-sheet(…)` take besides elements.
pub(crate) const OUTPUT_SETTINGS: &[(&str, &str, &str)] = &[
    ("transpose", "written | concert", "Engrave this output at written or concert pitch."),
];

/// Where the cursor is in a set rule that holds the settings of several
/// elements in dictionaries: `score`, `part`, `lead-sheet`, `layout`, `notation` and
/// `engraving`.
pub(crate) struct SetPath<'a> {
    /// The rule's own name: `score`.
    rule: &'a str,
    /// The dictionaries that hold the cursor, outermost first: `page`.
    path: Vec<&'a str>,
    /// What is written of the entry at the cursor.
    entry: &'a str,
}

impl<'a> SetPath<'a> {
    /// `inside`: the rule's arguments up to the cursor. `None` for a rule
    /// that sets one element, or outside every dictionary of a category.
    pub(crate) fn read(rule: &'a str, inside: &'a str) -> Option<SetPath<'a>> {
        let output = rules::OUTPUTS.contains(&rule);
        if !output && !matches!(rule, "layout" | "notation" | "engraving") {
            return None;
        }
        let (mut path, mut starts) = (vec![], vec![0]);
        let b = inside.as_bytes();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'"' => {
                    i += 1;
                    while i < b.len() && b[i] != b'"' {
                        i += if b[i] == b'\\' { 2 } else { 1 };
                    }
                }
                b'/' if b.get(i + 1) == Some(&b'/') => {
                    while i < b.len() && b[i] != b'\n' {
                        i += 1;
                    }
                    *starts.last_mut()? = i;
                    continue;
                }
                b'(' | b'[' | b'{' => {
                    let entry = &inside[*starts.last()?..i];
                    path.push(entry.split_once(':').map_or("", |(k, _)| k.trim()));
                    starts.push(i + 1);
                }
                b')' | b']' | b'}' if starts.len() > 1 => {
                    path.pop();
                    starts.pop();
                }
                b',' => *starts.last_mut()? = i + 1,
                _ => {}
            }
            i += 1;
        }
        let entry = inside.get(*starts.last()?..)?;
        (output || !path.is_empty()).then_some(SetPath { rule, path, entry })
    }

    /// The element whose settings the cursor is in, and how many
    /// dictionaries deep they are.
    pub(crate) fn element(&self) -> Option<(&'a str, usize)> {
        match (self.path.first()?, self.path.get(1)) {
            (&("layout" | "notation" | "engraving"), Some(e)) if rules::OUTPUTS.contains(&self.rule) => Some((e, 2)),
            (e, _) => Some((e, 1)),
        }
    }

    fn complete(&self, text: &str, word: Range<usize>) -> Vec<Completion> {
        let named = self.entry.split_once(':').map(|(n, _)| n.trim());
        if let Some((element, depth)) = self.element() {
            return match (self.path.get(depth).copied(), named) {
                (Some(setting), _) | (None, Some(setting)) => setting_values(text, element, setting, word),
                (None, None) => setting_names(element, word),
            };
        }
        if let Some(n) = named {
            return if n == "transpose" { values("written | concert", word) } else { vec![] };
        }
        let mut out: Vec<Completion> = OUTPUT_SETTINGS
            .iter()
            .map(|(n, d, doc)| Completion::new(format!("{n}:"), CompletionKind::Setting, word.clone()).detail(*d).doc(*doc).snippet(format!("{n}: $0")).filter_as(n))
            .collect();
        for mut c in elements(word, false).into_iter().filter(|c| !rules::OUTPUTS.contains(&c.label.as_str())) {
            c.insert = format!("{}: ($0)", c.label);
            c.filter = Some(c.label.clone());
            c.label.push(':');
            out.push(c);
        }
        out
    }
}

impl Completion {
    fn filter_as(mut self, f: &str) -> Self {
        self.filter = Some(f.to_string());
        self
    }
}

/// Values from a parameter's description: `above | below | auto`, `bool`.
fn values(spec: &str, replace: Range<usize>) -> Vec<Completion> {
    if spec == "bool" {
        return ["true", "false"].iter().map(|v| Completion::new(*v, CompletionKind::Value, replace.clone())).collect();
    }
    if spec == "clef" {
        let name = |v: &str| Completion::new(v, CompletionKind::Value, replace.clone());
        let clefs = rastrum_core::instruments::ClefKind::NAMES.iter().filter(|c| c.0 != "tab").map(|c| name(c.0));
        let mut v: Vec<Completion> = std::iter::once(name("auto").detail("chosen to fit the music")).chain(clefs).collect();
        usage::sort(&mut v, usage::CLEFS, |c| &c.label);
        return v;
    }
    if spec.contains("instrument") {
        return instrument_ids(replace);
    }
    if !spec.contains('|') {
        return vec![];
    }
    spec.split('|')
        .map(str::trim)
        // Kinds of values rather than values.
        .filter(|v| !matches!(*v, "number" | "percent" | "angle" | "color" | "text" | "string" | "markup"))
        .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '"' | '.')))
        .map(|v| Completion::new(v, CompletionKind::Value, replace.clone()))
        .collect()
}

/// The tunings of the instrument whose part `offset` is in, with their
/// strings from the lowest.
fn tunings(text: &str, offset: usize, replace: Range<usize>) -> Vec<Completion> {
    use rastrum_core::fretted;
    let before = &text[..offset];
    // The instrument taken up last, or the part's own.
    let named = |cmd: &str| before.rfind(cmd).map(|i| (i, before[i + cmd.len()..].split(')').next().unwrap_or("")));
    let of = |args: &str| {
        let own = args.split(',').find_map(|a| a.trim().strip_prefix("instrument:"));
        let id = rastrum_core::instruments::instrument_of_handle(own.unwrap_or(args.split(',').next().unwrap_or("")).trim());
        rastrum_core::instruments::lookup(id).and_then(|i| fretted::family_of(i.id))
    };
    let part = named("#part(");
    let family = named("#instrument-change(").filter(|c| part.is_none_or(|p| p.0 < c.0)).or(part).and_then(|p| of(p.1));
    let all = fretted::all_presets().iter().filter(|p| family.is_none_or(|f| f == p.0));
    let mut out: Vec<Completion> = vec![];
    for (_, name, strings) in all {
        if !out.iter().any(|c| c.label == *name) {
            let c = Completion::new(*name, CompletionKind::Value, replace.clone());
            out.push(if family.is_some() { c.detail(*strings) } else { c });
        }
    }
    out
}

fn instrument_ids(replace: Range<usize>) -> Vec<Completion> {
    usage::instruments()
        .iter()
        .map(|i| {
            let mut c = Completion::new(i.id, CompletionKind::Instrument, replace.clone()).detail(i.name);
            if !i.aliases.is_empty() {
                c.filter = Some(format!("{} {}", i.id, i.aliases.join(" ")));
            }
            c
        })
        .collect()
}

/// The settings `#set element(…)` takes.
fn setting_names(element: &str, replace: Range<usize>) -> Vec<Completion> {
    let mut out = vec![];
    let arg = |name: &str, detail: String, doc: &str| Completion::new(format!("{name}:"), CompletionKind::Setting, replace.clone()).detail(detail).doc(doc.to_string()).snippet(format!("{name}: $0")).filter_as(name);
    match element {
        "info" => {
            for f in rules::INFO_FIELDS {
                out.push(arg(f, "header field".into(), "Typst markup in brackets, `[…]`, or a string."));
            }
            return out;
        }
        "page" => {
            for (n, d) in [("paper", "a paper or tablet name (`a4`, `letter`, `ipad`), a size (`230mm x 305mm`) or `auto`, which fits the music (the default)"), ("margin", "a length, `auto` (narrow when the paper is `auto`), or `(top: …, x: …)`"), ("flipped", "landscape: `true` (with a `paper`)"), ("width", "a length"), ("height", "a length"), ("numbering", "page numbers: `\"1\"`, `none`")] {
                out.push(arg(n, "page".into(), d));
            }
            // The `page` style settings, except those the Typst names above set.
            for g in usage::style_docs().into_iter().filter(|g| g.key == "page") {
                for s in g.settings {
                    let name = s.key.trim_start_matches("page.");
                    if !PAGE_TYPST_KEYS.contains(&name) && !name.starts_with("margin-") {
                        out.push(arg(name, format!("{} = {}", s.ty, s.default), s.doc));
                    }
                }
            }
            return out;
        }
        _ => {}
    }
    let el = rules::element(element);
    let group = el.and_then(|e| e.group).unwrap_or(rules::group_named(element));
    for g in usage::style_docs().into_iter().filter(|g| g.key == group) {
        for s in g.settings {
            let name = s.key.trim_start_matches(&format!("{}.", g.key)).to_string();
            out.push(arg(&name, format!("{} = {}", s.ty, s.default), s.doc));
        }
    }
    if let Some(e) = el {
        for (a, key) in e.settings {
            out.push(arg(a, key.to_string(), ""));
        }
        if e.is_text() {
            for a in rules::TEXT_ARGS {
                // (`#set text` has a `font` setting of its own.)
                if !out.iter().any(|c| c.filter.as_deref() == Some(*a)) {
                    out.push(arg(a, "text()".into(), "A Typst `text()` argument."));
                }
            }
        }
    }
    out
}

/// `page` style settings that `#set page` writes with Typst's names
/// (`paper`, `flipped`, `numbering`, `width`, `height`, `margin`).
const PAGE_TYPST_KEYS: &[&str] = &["size", "orientation", "page-numbers", "width", "height"];

/// Paper names for `#set page(paper: …)`: every size the compiler knows.
fn paper_names(replace: Range<usize>) -> Vec<Completion> {
    let mut out: Vec<Completion> = rastrum_core::style::PAPERS
        .iter()
        .map(|(n, w, h)| Completion::new(format!("\"{n}\""), CompletionKind::Value, replace.clone()).detail(format!("{w} × {h} mm")))
        .collect();
    for a in rastrum_core::style::PAPER_ALIASES {
        if let Some((_, w, h)) = rastrum_core::style::PAPERS.iter().find(|p| p.0 == rastrum_core::style::paper_alias(a)) {
            out.push(Completion::new(format!("\"{a}\""), CompletionKind::Value, replace.clone()).detail(format!("{w} × {h} mm, `{}`", rastrum_core::style::paper_alias(a))));
        }
    }
    out.push(Completion::new("\"auto\"", CompletionKind::Value, replace.clone()).detail("fit the page to the music"));
    usage::sort(&mut out, usage::PAPERS, |c| c.label.trim_matches('"'));
    out
}

/// Values of a setting, where they are few.
fn setting_values(text: &str, element: &str, name: &str, replace: Range<usize>) -> Vec<Completion> {
    if element == "page" {
        match name {
            "paper" => return paper_names(replace),
            "flipped" => return values("bool", replace),
            _ => {}
        }
    }
    let key = rules::element(element).and_then(|e| e.style_key(name)).unwrap_or_else(|| format!("{}.{name}", rules::group_named(element)));
    for g in usage::style_docs() {
        if let Some(s) = g.settings.iter().find(|s| s.key == key) {
            if s.ty == "bool" {
                return values("bool", replace);
            }
            if let Some((_, choices)) = rastrum_core::style::CHOICES.iter().find(|(k, _)| *k == key) {
                let mut v: Vec<Completion> = choices.iter().map(|c| Completion::new(format!("\"{c}\""), CompletionKind::Value, replace.clone()).detail(s.ty)).collect();
                if rastrum_core::style::LABEL_SETTINGS.contains(&key.as_str()) {
                    v.extend(part_labels(text).into_iter().map(|l| Completion::new(format!("@{l}"), CompletionKind::Label, replace.clone()).detail("part")));
                }
                return v;
            }
            // Choices are listed in the doc as `a`, `b` or `c`.
            let mut v: Vec<Completion> = vec![];
            let doc = s.doc;
            for part in doc.split('`').skip(1).step_by(2) {
                let quoted = format!("\"{}\"", part.trim_matches('"'));
                if part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !part.is_empty() && !v.iter().any(|c| c.label == quoted) {
                    v.push(Completion::new(quoted, CompletionKind::Value, replace.clone()).detail(s.ty));
                }
            }
            return v;
        }
    }
    vec![]
}

fn dynamics(replace: Range<usize>) -> Vec<Completion> {
    let mut out: Vec<Completion> = commands::DYNAMICS.iter().map(|d| Completion::new(*d, CompletionKind::Dynamic, replace.clone()).detail("dynamic")).collect();
    for (h, d) in [("<", "crescendo hairpin"), (">", "diminuendo hairpin"), ("!", "end the hairpin"), ("d", "down-bow"), ("u", "up-bow")] {
        out.push(Completion::new(h, CompletionKind::Dynamic, replace.clone()).detail(d));
    }
    usage::sort(&mut out, usage::DYNAMICS, |c| &c.label);
    out
}

fn templates(replace: Range<usize>) -> Vec<Completion> {
    TEMPLATES
        .iter()
        .map(|t| {
            let mut c = Completion::new(format!("template: {}", t.title), CompletionKind::Template, replace.clone()).detail("score template").doc(format!("{}\n\n```rastrum\n{}```", t.doc, crate::templates::expand(t.snippet))).snippet(t.snippet);
            c.filter = Some(format!("template score {} {}", t.id, t.title.to_lowercase()));
            c
        })
        .collect()
}

/// In `#include "…"`: nothing here (the server completes paths, since it
/// knows the folder).
fn include_paths(_text: &str, _offset: usize) -> Vec<Completion> {
    vec![]
}

/// The glyphs of the music font, in the quotes of `#glyph("…")` and
/// `glyph: "…"`.
fn glyph_names(text: &str, offset: usize) -> Option<Vec<Completion>> {
    let start = offset - text[..offset].bytes().rev().take_while(u8::is_ascii_alphanumeric).count();
    let lead = text[..start].strip_suffix('"')?.trim_end();
    let option = lead.strip_suffix(':').is_some_and(|l| l.trim_end().ends_with("glyph"));
    (option || lead.ends_with("#glyph(")).then(|| rastrum_core::glyphs::GLYPH_NAMES.iter().map(|g| Completion::new(*g, CompletionKind::Value, start..offset).detail("glyph of the music font")).collect())
}

/// What `#let name = ` can give options of its own.
fn presets(lead: &str, replace: Range<usize>) -> Option<Vec<Completion>> {
    let name = lead.trim_start().strip_prefix("#let ")?.strip_suffix('=')?.trim();
    let named = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    let of = |c: &&str| Completion::new(format!("{c}.with"), CompletionKind::Command, replace.clone()).detail(format!("a `#{c}` with options of its own")).doc(PRESET_DOC).snippet(format!("{c}.with($0)")).filter_as(c);
    named.then(|| rastrum_core::parser::PRESET_COMMANDS.iter().map(of).collect())
}

pub(crate) const PRESET_DOC: &str = "A line type of your own: the command with the options given here, which each use can add to or change, as with a function in Typst.\n\n```rastrum\n#let pressure = line.with(zigzag, text: \"press.\")\n#part(violin)[ #pressure[ c4 d e f ] #pressure(text: \"more\")[ g4 a b c ] ]\n```";

pub(crate) const GLYPH_DOC: &str = "`#glyph(\"stringsMuteOn\", scale: 100%)`\n\nA glyph of the music font in a text, by its SMuFL name, at the size it has on a staff: `c4^#markup[#glyph(\"stringsMuteOn\") con sord.]`.";

#[cfg(test)]
mod tests {
    use super::*;

    fn labels_at(src: &str) -> Vec<String> {
        let at = src.find('|').unwrap();
        let text = src.replacen('|', "", 1);
        complete(&text, at).into_iter().map(|c| c.label).collect()
    }

    #[test]
    fn commands_where_they_fit() {
        let top = labels_at("#ke|");
        assert!(top.contains(&"#key".to_string()));
        assert!(top.contains(&"#part".to_string()));
        assert!(!top.contains(&"#fermata".to_string()));
        let music = labels_at("#part(flute)[ c4 #fe| ]");
        assert!(music.contains(&"#fermata".to_string()));
        assert!(music.contains(&"#ff".to_string()));
        assert!(!music.contains(&"#movement".to_string()));
    }

    /// What scores use most comes first.
    #[test]
    fn most_used_first() {
        let first = |src: &str, want: &[&str]| assert_eq!(labels_at(src)[..want.len()], *want, "{src}");
        first("#|", &["#part", "#key", "#meter", "#tempo", "#set"]);
        first("#let motif = [ c d ]\n#|", &["#motif", "#part", "#key"]);
        first("#part(piano)[ #| ]", &["#key", "#meter", "#staff", "#tempo"]);
        first("#set |", &["info", "page", "text"]);
        first("#set page(|", &["paper:", "margin:"]);
        first("#set page(paper: |", &["\"a4\"", "\"letter\""]);
        first("#set bar-numbers(|", &["show:", "interval:"]);
        first("#set info(|", &["title:", "composer:"]);
        first("#part(|", &["piano", "violin", "voice", "guitar"]);
        first("#part(flute)[ c4-| ]", &["p", "f", "mf"]);
        first("#part(flute)[ #clef(|", &["treble", "bass", "alto"]);
        // Dynamics and aliases after the commands.
        let v = labels_at("#part(flute)[ c4 #| ]");
        let at = |n: &str| v.iter().position(|l| l == n).unwrap();
        assert!(at("#fermata") < at("#cue") && at("#salzedo") < at("#p") && at("#p") < at("#pppppp") && at("#pppppp") < at("#gliss"));
        // No name twice.
        for src in ["#|", "#set |", "#show |", "#set text(|", "#set lyrics(|", "#set page(|"] {
            let v = labels_at(src);
            assert!(v.iter().enumerate().all(|(i, l)| !v[..i].contains(l)), "{src} {v:?}");
        }
    }

    #[test]
    fn blocks_of_typst() {
        assert!(labels_at("typ|").contains(&"```typst".to_string()));
        assert_eq!(labels_at("```|"), ["typst"]);
        assert_eq!(labels_at("```ty|\n#part(flute)[ c1 ]"), ["typst"]);
        // Inside, it is Typst.
        assert!(labels_at("```typst #ke|```").is_empty());
        assert!(labels_at("```typst x``` #ke|").contains(&"#key".to_string()));
    }

    #[test]
    fn note_values_as_argument_names() {
        let all = labels_at("#part(flute)[ #beamgroups(|) ]");
        assert!(["default", "8:", "16:", "32:", "64:", "128:"].iter().all(|l| all.contains(&l.to_string())), "{all:?}");
        let left = labels_at("#part(flute)[ #beamgroups(128: 16, |) ]");
        assert!(left.contains(&"8:".to_string()) && !left.contains(&"128:".to_string()), "{left:?}");
        assert_eq!(labels_at("#part(flute)[ #beamgroups(16: |) ]"), ["default"]);
    }

    #[test]
    fn snippets_have_their_arguments_and_body() {
        let (c, _) = commands::lookup("part").unwrap();
        assert_eq!(command_snippet(c, "part"), "#part(${1:label})[\n\t$0\n]");
        let (c, _) = commands::lookup("tuplet").unwrap();
        assert!(command_snippet(c, "tuplet").starts_with("#tuplet(${1:"));
    }

    #[test]
    fn arguments_and_values() {
        assert!(labels_at("#part(vio|").contains(&"violin".to_string()));
        assert!(labels_at("#part(flute, |").contains(&"name:".to_string()));
        assert!(labels_at("#set beams(|").contains(&"thickness:".to_string()));
        assert!(labels_at("#set tempo(|").contains(&"weight:".to_string()));
        assert!(labels_at("#set |").contains(&"beams".to_string()));
        assert!(labels_at("#set info(|").contains(&"composer:".to_string()));
        assert!(labels_at("#show |").contains(&"names".to_string()));
        assert!(labels_at("#show names: |").contains(&"none".to_string()));
        assert!(labels_at("#show @oboe: |").contains(&"none".to_string()));
        assert!(!labels_at("#show tempo: |").contains(&"none".to_string()));
        assert!(labels_at("#set names(|").contains(&"show:".to_string()));
        assert_eq!(labels_at("#show lyrics.|"), ["where"]);
        assert!(labels_at("#show title.|").is_empty());
        assert_eq!(labels_at("#show lyrics.where(|"), ["verse:", "text:"]);
        assert_eq!(labels_at("#part(flute)[ c1 #show names.where(short: true, p|"), ["part:", "text:"]);
        assert_eq!(labels_at("#show names.where(short: |"), ["true", "false"]);
        assert_eq!(labels_at("#show markup.where(placement: |"), ["above", "below", "auto"]);
        assert_eq!(labels_at("#show names.where(short: true): |"), ["set text(…)"]);
        assert!(labels_at("#set clefs(|").contains(&"ledger-lines:".to_string()));
        for (at, want) in [("#set layout(|", "first-indent:"), ("#set layout(first-indent: |", "\"auto\""), ("#set part(layout: (|", "first-indent:"), ("#part(cello)[ #clef(|", "tenor"), ("#part(cello)[ #clef(|", "auto"), ("#part(flute)[ #ottava(|", "auto"), ("#set clefs(changes: |", "\"barlines\""), ("#set |", "note"), ("#set note(|", "stem:"), ("#set note(stem: |", "\"up\""), ("#part(flute)[ #note(|", "stem:"), ("#part(flute)[ #note(stem: |", "down"), ("#set ottava(|", "label-font:"), ("#set ottava(label-font: |", "\"music\"")] {
            assert!(labels_at(at).contains(&want.to_string()), "{at} {want}");
        }
        let v = labels_at("#part(guitar)[ c1 ]\n#set chords(system: |");
        assert!(v.contains(&"\"top\"".to_string()) && v.contains(&"@guitar".to_string()), "{v:?}");
        assert_eq!(labels_at("#part(guitar)[ c1 ]\n#set chords(part-scores: (@|"), ["guitar"]);
        assert!(labels_at("#show chords: |").contains(&"none".to_string()));
        // The tunings of the instrument in hand.
        let v = labels_at("#part(double-bass)[ #tuning(preset: |");
        assert!(v.contains(&"viennese".to_string()) && !v.contains(&"dadgad".to_string()), "{v:?}");
        let v = labels_at("#part(a, instrument: guitar)[ #tuning(preset: |");
        assert!(v.contains(&"dadgad".to_string()) && !v.contains(&"solo".to_string()), "{v:?}");
        let v = labels_at("#part(guitar)[ c1 #instrument-change(violin) #tuning(preset: |");
        assert!(v.contains(&"calico".to_string()) && !v.contains(&"dadgad".to_string()), "{v:?}");
        let v = labels_at("#mark(enclosure: |");
        assert!(v.contains(&"circle".to_string()), "{v:?}");
    }

    /// Every object offers its own options, then those they all take.
    #[test]
    fn object_options() {
        let labels = |src: &str| complete(&src.replace('|', ""), src.find('|').unwrap()).into_iter().map(|c| c.label).collect::<Vec<_>>();
        let common = ["dx:", "dy:", "scale:", "color:", "hide:", "rotate:", "opacity:", "origin:", "skew:"];
        assert_eq!(labels("#part(p)[ c4 #prall(|) ]"), [&["upper:", "placement:"][..], &common].concat());
        assert_eq!(labels("#part(p)[ #note(|)[c4] ]"), [&["stem:"][..], &common].concat());
        assert_eq!(labels("#part(p)[ #flag(|)[c8] ]"), common);
        assert_eq!(labels("#part(p)[ c4 #ped(dx: 1.2, |) ]"), [&["before:", "after:", "along:"][..], &common[1..]].concat());
        // A dynamic has them in its long form.
        assert!(labels("#part(p)[ c4 #dynamic(|)[p] ]").contains(&"before:".into()));
        assert_eq!(labels("#part(p)[ c4 #dynamic(dashed)[|] ]")[..3], ["p", "f", "mf"]);
        assert!(labels("#part(p)[ c4 #dynamic(dashed)[|] ]").contains(&"<".into()));
        assert!(labels("#part(p)[ c4 #fermata(|) ]").starts_with(&["normal".into(), "short".into()]));
        assert_eq!(labels("#part(p)[ c4 #prall(hide: |) ]"), ["true", "false"]);
        assert_eq!(labels("#part(p)[ c4 #prall(origin: |) ]"), ["center", "left", "right", "top", "bottom"]);
        assert_eq!(labels("#part(p)[ c4 #prall(scale: |) ]"), Vec::<String>::new());
        assert!(labels("#part(p)[ c4 #acc| ]").contains(&"#accidental".into()));
        // A mark is inserted as it is mostly written.
        let snippet = |n: &str| command_snippet(commands::lookup(n).unwrap().0, n);
        assert_eq!([snippet("fermata"), snippet("note"), snippet("slur"), snippet("lyric")], ["#fermata", "#note($1)[$0]", "#slur[ $0 ]", "#lyric($1)[$0]"]);
    }

    /// Line types of one's own, and the glyphs they may be made of.
    #[test]
    fn presets_and_glyphs() {
        assert_eq!(labels_at("#let pressure = |"), ["line.with", "vline.with", "cresc.with", "dim.with"]);
        assert!(labels_at("#let pressure = line.with(|)\n").contains(&"zigzag".to_string()));
        assert!(labels_at("#let pressure = line.with(end: |)\n").contains(&"arrow".to_string()));
        let used = "#let pressure = line.with(zigzag)\n#part(p)[ c4 #pressure(|) d ]";
        assert!(labels_at(used).contains(&"repeat:".to_string()));
        assert!(labels_at("#let pressure = line.with(zigzag)\n#part(p)[ c4 #pre| ]").contains(&"#pressure".to_string()));
        for at in ["#part(p)[ #line(glyph: \"wig|\")[ c4 ] ]", "#part(p)[ c4^#markup[#glyph(\"|\")] ]"] {
            assert!(labels_at(at).contains(&"wiggleSawtooth".to_string()), "{at}");
        }
        assert!(labels_at("#part(p)[ c4^#markup[#|] ]").contains(&"#glyph".to_string()));
        assert!(!labels_at("#part(p)[ c4 #| ]").contains(&"#glyph".to_string()));
    }

    #[test]
    fn instrument_changes() {
        let labels = |src: &str| complete(&src.replace('|', ""), src.find('|').unwrap()).into_iter().map(|c| c.label).collect::<Vec<_>>();
        assert!(labels("#part(p)[ #instrument-change(gl|) ]").contains(&"glockenspiel".to_string()));
        assert_eq!(labels("#part(p)[ #instrument-change(piano, short: \"P\", |) ]")[..3], ["name:", "staff:", "dx:"]);
        assert_eq!(labels("#part(p)[ #instrument-change(piano, staff: |) ]"), ["auto", "change", "new"]);
        assert!(labels("#part(p)[ #instr| ]").contains(&"#instrument-change".to_string()));
        // The header field is an element like the others.
        assert!(labels("#show instr|").contains(&"instrument".to_string()));
    }

    #[test]
    fn page_settings_and_papers() {
        let names = labels_at("#set page(|");
        for n in ["paper:", "margin:", "binding:", "first-side:", "title-page:", "gutter:", "running-header:", "staff-space:"] {
            assert!(names.contains(&n.to_string()), "{n} {names:?}");
        }
        // Set by Typst's names, or not accepted at all.
        for n in ["size:", "orientation:", "margin-left:", "header:"] {
            assert!(!names.contains(&n.to_string()), "{n}");
        }
        // Every name offered is one the compiler takes.
        for n in &names {
            let src = format!("#set page({} x)\n#part(flute)[ c1 ]\n", n);
            let p = rastrum_core::parse(&src, &|_: &str| Err(String::new()));
            assert!(!p.diags.iter().any(|d| format!("{d:?}").contains("has no setting")), "{n}");
        }
        // For one output, and in a category, in a dictionary.
        assert_eq!(labels_at("#set score(page: (|"), names);
        assert_eq!(labels_at("#set part(@horn, layout: (page: (|"), names);
        assert_eq!(labels_at("#set layout(page: (|"), names);
        let papers = labels_at("#set page(paper: |");
        assert_eq!(labels_at("#set score(transpose: concert, page: (margin: (x: 1mm, y: 2mm), paper: |"), papers);
        for p in ["\"a4\"", "\"letter\"", "\"ipad-pro-13\"", "\"ipad-air\"", "\"kindle-scribe\"", "\"auto\""] {
            assert!(papers.contains(&p.to_string()), "{p} {papers:?}");
        }
        assert_eq!(labels_at("#set page(binding: |"), ["\"none\"", "\"duplex\"", "\"booklet\""]);
        assert!(labels_at("#show part-|").iter().any(|l| l.starts_with("part-name")));
        assert!(labels_at("#set running-h|").contains(&"running-header".to_string()));
    }

    #[test]
    fn settings_of_one_output() {
        assert!(labels_at("#set sc|").contains(&"score".to_string()));
        let v = labels_at("#set score(|");
        for n in ["transpose:", "page:", "info:", "beams:", "mark:", "layout:"] {
            assert!(v.contains(&n.to_string()), "{n} {v:?}");
        }
        assert!(!v.contains(&"part:".to_string()));
        assert_eq!(labels_at("#set score(page: (paper: \"a4\"), // a comment, (\n transpose: |"), ["written", "concert"]);
        assert!(labels_at("#set part(info: (|").contains(&"subtitle:".to_string()));
        assert!(labels_at("#set le|").contains(&"lead-sheet".to_string()));
        assert_eq!(labels_at("#part(horn)[ c1 ]\n#set lead-sheet(layout: (melody: |"), ["\"all\"", "@horn"]);
        assert_eq!(labels_at("#part(horn)[ c1 ]\n#set part(@|"), ["horn"]);
        assert!(!labels_at("#set score(|").contains(&"show:".to_string()));
        for at in ["#show sc|", "#show score: it => { show |", "#show score: it => {\n  show names: none\n  show |"] {
            let v = labels_at(at);
            assert!(v.contains(&"score".to_string()) && v.contains(&"tempo".to_string()), "{at} {v:?}");
        }
        assert_eq!(labels_at("#show part: |"), ["it => { … }", "set text(…)"]);
        assert!(labels_at("#show score: set |").contains(&"text".to_string()));
        assert!(labels_at("#show score: it => {\n  show chords: |").contains(&"none".to_string()));
        // The old blocks are not offered.
        let v = labels_at("#|");
        assert!(!v.contains(&"#score".to_string()) && !v.contains(&"#parts".to_string()));
    }

    #[test]
    fn lines() {
        let m = labels_at("#part(flute)[ c4 #li| ]");
        assert!(m.contains(&"#line".to_string()), "{m:?}");
        assert!(labels_at("#part(flute)[ c4 #endl| ]").contains(&"#endline".to_string()));
        assert!(labels_at("#part(flute)[ <c e g>2 #vl| ]").contains(&"#vline".to_string()));
        let v = labels_at("#part(flute)[ c4 #line(end: |) ]");
        assert!(v.contains(&"hook".to_string()), "{v:?}");
        assert!(labels_at("#part(flute)[ c4 #line(|) ]").contains(&"dashed".to_string()));
        assert!(labels_at("#set |").contains(&"lines".to_string()));
    }

    #[test]
    fn variables_labels_dynamics_templates() {
        assert!(labels_at("#let motif = [ c d ]\n#part(flute)[ #mo| ]").contains(&"#motif".to_string()));
        assert!(labels_at("#part(oboe)[ c1 ]\n#part(flute)[ #cue(@|) ]").contains(&"oboe".to_string()));
        assert!(labels_at("#part(flute)[ c4-m| ]").contains(&"mf".to_string()));
        let ends = labels_at("#part(flute)[ c4-< d-!| ]");
        assert!(ends.contains(&"f".to_string()) && !ends.contains(&"!".to_string()), "{ends:?}");
        assert!(labels_at("#part(piano)[ #staff[ c1 ] #dyn| #staff[ c1 ] ]").contains(&"#dynamics".to_string()));
        assert!(labels_at("pia|").iter().any(|l| l.starts_with("template:")));
        assert!(labels_at("// #ke|").is_empty());
    }
}
