//! `#set` and `#show` rules (see [`crate::rules`]).

use super::*;
use crate::rules::{self as r, Element, FieldValue};

fn article(w: &str) -> &'static str {
    if w.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }
}

/// What one rule gives: a rule for Typst, style settings, header fields.
#[derive(Default)]
pub(super) struct RuleParts {
    pub rule: Option<Rule>,
    pub style: Vec<StyleEntry>,
    pub header: Vec<(String, String)>,
    /// `#show @label: none`: a part to read but not show.
    pub hide: Option<(String, Span)>,
    /// `#set score(…)`, `#set part(…)`: the settings of one kind of output.
    pub output: Option<OutputBlock>,
    /// Settings of how notes look, set in music (`#set noteheads(shape: x)`).
    pub look: Vec<(String, String)>,
}

/// The settings that may also be set in music, from there to the end of the
/// block: how notes look.
pub(crate) const LOOK_SETTINGS: &[&str] = &["noteheads.shape", "noteheads.shape-notes", "noteheads.names", "noteheads.color", "notes.color", "notes.stem", "fingering.kind"];

/// Escape plain text so that Typst markup prints it as it is.
pub(crate) fn escape_markup(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        let start = i == 0;
        if matches!(c, '\\' | '*' | '_' | '`' | '$' | '#' | '[' | ']' | '<' | '>' | '@' | '~' | '/') || (start && matches!(c, '=' | '-' | '+')) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The settings of an old style block as set rules, one per group in order:
/// `#set beams(thickness: 0.6) #set page(paper: "a5")`.
pub(crate) fn style_as_rules(entries: &[StyleEntry]) -> String {
    let mut groups: Vec<(String, Vec<String>)> = vec![];
    for e in entries {
        let (g, k) = e.key.split_once('.').unwrap_or((e.key.as_str(), ""));
        let v = style_value_text(&e.value);
        let arg = if g == "page" && k == "size" { format!("paper: \"{}\"", v.trim_matches('"')) } else { format!("{k}: {v}") };
        match groups.last_mut() {
            Some((lg, args)) if lg == g => args.push(arg),
            _ => groups.push((g.to_string(), vec![arg])),
        }
    }
    groups.iter().map(|(g, a)| format!("#set {g}({})", a.join(", "))).collect::<Vec<_>>().join(" ")
}

fn style_value_text(v: &serde_json::Value) -> String {
    use serde_json::Value;
    match v {
        Value::String(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+%".contains(c)) => s.clone(),
        Value::String(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
        Value::Array(a) => format!("[{}]", a.iter().map(style_value_text).collect::<Vec<_>>().join(", ")),
        Value::Number(n) if n.as_f64().is_some_and(|f| f.fract() == 0.0 && f.abs() < 1e15) => format!("{}", n.as_f64().unwrap_or(0.0) as i64),
        other => other.to_string(),
    }
}

/// A transform followed by something else on its line (`upper c4 d`), which
/// Typst would not read: a space outside brackets in an expression that is
/// not a function (`it => …`) or a set rule.
fn in_music_leftover(body: &str) -> bool {
    if body.contains("=>") || body.starts_with("set ") {
        return false;
    }
    let mut depth = 0i32;
    let mut in_str = false;
    for c in body.chars() {
        match c {
            '"' => in_str = !in_str,
            '(' | '[' | '{' if !in_str => depth += 1,
            ')' | ']' | '}' if !in_str => depth -= 1,
            ' ' | '\t' if depth == 0 && !in_str => return true,
            _ => {}
        }
    }
    false
}

/// What follows an element in a selector, if it is `.where( … )`.
fn where_args(after: &str) -> Option<&str> {
    after.strip_prefix(".where(")?.strip_suffix(')')
}

impl<'l> Parser<'l> {
    /// After `#set` or `#show` (the word read, `start` at `#`). `in_music`:
    /// written in music, where only rules for text are allowed.
    pub(super) fn rule_statement(&mut self, kw: &str, start: usize, in_music: bool) -> RuleParts {
        if kw == "show" {
            self.skip_inline_ws();
            if self.peek() == Some('@') {
                return RuleParts { hide: self.hide_part(start), ..Default::default() };
            }
            let word: String = self.rest().chars().take_while(|&c| is_ident_char(c)).collect();
            if r::OUTPUTS.contains(&word.as_str()) {
                return RuleParts { output: self.show_output(&word, start, in_music), ..Default::default() };
            }
            let rule = self.show_rule(start);
            // `#show instrument-name: none` (or `#show names: none`): no names
            // before the systems, and no room kept for them. It is the
            // setting `names.show: none`, so `#set names(show: full)` brings
            // them back.
            if let Some(rule) = rule.as_ref().filter(|r| r.element == "instrument-name" && r.fields.is_empty() && r.body.trim() == "none") {
                if in_music {
                    self.error_at(rule.span, "instrument names are hidden from a whole output, not from music").code(E0115).help("write `#show names: none` at the top of the file, in a movement or in `#set score(…)`/`#set part(…)`");
                    return RuleParts::default();
                }
                let style = vec![StyleEntry { key: "names.show".into(), value: serde_json::Value::String("none".into()), span: rule.span }];
                return RuleParts { style, ..Default::default() };
            }
            return RuleParts { rule, ..Default::default() };
        }
        self.skip_inline_ws();
        let name_at = self.pos;
        let target = self.ident();
        if target.is_empty() {
            self.skip_call_syntax();
            self.error(start, "expected what to set after `#set`").code(E0115).help("e.g. `#set text(size: 9pt)` or `#set beams(thickness: 0.6)`");
            return RuleParts::default();
        }
        let name_span = self.g(name_at, self.pos);
        if self.peek() != Some('(') {
            self.error(start, format!("expected the settings of `{target}` in parentheses")).code(E0116).help(format!("write `#set {target}(setting: value)`"));
            return RuleParts::default();
        }
        self.bump();
        let mut args = vec![];
        self.arg_list(&mut args);
        let span = self.sp(start);
        if r::OUTPUTS.contains(&target.as_str()) {
            if in_music {
                self.error_at(span, format!("the settings of the {} cannot be set in music", r::output_name(&target)))
                    .code(E0116)
                    .help(format!("write `#set {target}(…)` at the top of the file, or in a movement"));
                return RuleParts::default();
            }
            return RuleParts { output: Some(self.set_output(&target, &args, span)), ..Default::default() };
        }
        if target == "instrument" && args.first().is_some_and(|a| a.name.is_none()) {
            self.error_at(span, "`#set instrument(…)` does not change the instrument").code(E0114).help("a player changes instrument in their music: `#part(flute)[ … #instrument-change(piccolo) … ]`");
            return RuleParts::default();
        }
        for a in args.iter().filter(|a| a.name.is_none()) {
            self.arg_error(a, format!("`#set {target}` takes named settings only")).code(E0116).help(format!("write `#set {target}(setting: value)`"));
        }
        let named: Vec<Arg> = args.into_iter().filter(|a| a.name.is_some()).collect();
        let mut parts = RuleParts::default();
        self.set_target(&target, name_span, span, named, in_music, &mut parts);
        parts
    }

    /// The settings of one element, group or category: the arguments of
    /// `#set target(…)`, or `target: (…)` in `#set score(…)`.
    fn set_target(&mut self, target: &str, name_span: Span, span: Span, mut named: Vec<Arg>, in_music: bool, parts: &mut RuleParts) {
        if target == "layout" && !in_music {
            named.retain(|a| a.name.as_deref() != Some("template") || self.layout_template(a));
            if self.in_movement {
                for a in named.iter().filter(|a| a.name.as_deref() == Some("melody")) {
                    self.arg_error(a, "the melody cannot be chosen in a movement")
                        .code(E0116)
                        .help("write `#set layout(melody: …)` at the top of the main file, with the part of every movement: `(@voice, @flute)`")
                        .note("each movement shows those of them that play in it");
                }
                named.retain(|a| a.name.as_deref() != Some("melody"));
            }
        }
        match target {
            "info" => {
                if in_music {
                    self.error_at(span, "header fields cannot be set in music").code(E0116).help("write `#set info(…)` at the top of the file, in a movement or in `#set score(…)`/`#set part(…)`");
                    return;
                }
                for a in &named {
                    let k = a.name.clone().unwrap_or_default();
                    if !r::INFO_FIELDS.contains(&k.as_str()) {
                        let fields: Vec<String> = r::INFO_FIELDS.iter().map(|s| s.to_string()).collect();
                        let near = closest(&k, &fields).map(str::to_string);
                        let mut e = self.arg_error(a, format!("`info` has no field `{k}`")).code(E0116);
                        if let Some(n) = near {
                            e = e.help(format!("did you mean `{n}`?"));
                        }
                        e.note(format!("the fields are {}", r::INFO_FIELDS.join(", ")));
                        continue;
                    }
                    let v = a.text.trim();
                    let value = if a.quoted {
                        escape_markup(&a.text)
                    } else if let Some(inner) = v.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                        self.typst_markup_arg(TypstKind::Header, a);
                        inner.trim().to_string()
                    } else if v == "none" {
                        String::new()
                    } else {
                        self.arg_error(a, format!("expected text for `{k}`")).code(E0116).help(format!("write `{k}: \"plain text\"` or `{k}: [*Typst* markup]`"));
                        continue;
                    };
                    parts.header.push((k, value));
                }
            }
            "page" => {
                if in_music {
                    self.error_at(span, "the page cannot be set in music").code(E0116).help("write `#set page(…)` at the top of the file, or in `#set score(…)`/`#set part(…)`");
                    return;
                }
                for a in &named {
                    self.page_arg(a, &mut parts.style);
                }
            }
            "notation" | "engraving" => self.set_category(target, span, &named, in_music, parts),
            "layout" => {
                // Its own settings (`template`, `bars-per-system`), then groups.
                let (own, groups): (Vec<Arg>, Vec<Arg>) = named.into_iter().partition(|a| crate::style::Style::keys().contains(&format!("layout.{}", a.name.as_deref().unwrap_or_default())));
                if !own.is_empty() {
                    self.set_group("layout", name_span, span, &own, in_music, parts);
                }
                self.set_category("layout", span, &groups, in_music, parts);
            }
            t => self.set_group(t, name_span, span, &named, in_music, parts),
        }
    }

    /// Where the name of a named argument is written.
    fn name_span(&self, a: &Arg) -> Span {
        let before = self.src[..a.start].trim_end().trim_end_matches(':').trim_end();
        let len = a.name.as_ref().map_or(0, |n| n.len());
        self.g(before.len().saturating_sub(len), before.len())
    }

    /// The entries of a dictionary argument, `(paper: "a5", margin: 10mm)`,
    /// read where they are written, so errors point at them.
    fn dict_args(&mut self, a: &Arg) -> Vec<Arg> {
        let saved = self.pos;
        self.pos = a.start + 1;
        let mut inner = vec![];
        self.arg_list(&mut inner);
        self.pos = saved;
        inner
    }

    /// `#set score(…)` and `#set part(…)`: settings for the full score or the
    /// part scores only. Each argument is what a set rule names, with its
    /// settings in a dictionary (`page: (paper: "a4")`), or `transpose:`.
    /// `#set part(@horn, …)` names the part scores.
    fn set_output(&mut self, kind: &str, args: &[Arg], span: Span) -> OutputBlock {
        let was = std::mem::replace(&mut self.in_output, true);
        let mut inner = Document::default();
        let mut refs = vec![];
        for a in args {
            let Some(k) = a.name.clone() else {
                if kind == "part" {
                    refs.extend(self.ref_arg(a, "#set part(@LABEL, …)"));
                } else {
                    self.arg_error(a, format!("`#set {kind}` takes named settings only")).code(E0116).help(format!("write `#set {kind}(page: (paper: \"a4\"))`; `#set part(@horn, …)` is for one part score"));
                }
                continue;
            };
            let v = a.text.trim();
            let dict = !a.quoted && v.starts_with('(') && v.ends_with(')');
            match k.as_str() {
                "transpose" => match v {
                    "written" | "concert" => {
                        let cmd = Command::Transpose(v.to_string());
                        let span = self.g(a.start, a.end);
                        inner.globals.push(Item::Cmd { cmd, span });
                    }
                    _ => {
                        self.arg_error(a, "expected `written` or `concert`").code(E0116).help(format!("write `#set {kind}(transpose: concert)`"));
                    }
                },
                "show" => {
                    self.arg_error(a, format!("`#set {kind}` holds settings, not show rules")).code(E0116).help(format!("write `#show {kind}: it => {{ show names: none; it }}`"));
                }
                _ if r::OUTPUTS.contains(&k.as_str()) => {
                    self.arg_error(a, format!("`#set {kind}` cannot hold `{k}`")).code(E0116).help(format!("write `#set {k}(…)` on its own"));
                }
                _ if dict => {
                    let entries = self.dict_args(a);
                    for x in entries.iter().filter(|x| x.name.is_none()) {
                        self.arg_error(x, format!("`{k}` takes named settings only")).code(E0116).help(format!("write `#set {kind}({k}: (setting: value))`"));
                    }
                    let named = entries.into_iter().filter(|x| x.name.is_some()).collect();
                    let (at, whole) = (self.name_span(a), self.g(a.start, a.end));
                    let mut got = RuleParts::default();
                    self.set_target(&k, at, whole, named, false, &mut got);
                    Self::apply_rule(&mut inner, got);
                }
                _ => {
                    let (known, hidden) = (r::all_names().contains(&k.as_str()) || r::element(&k).is_some(), v == "none");
                    let fields = r::INFO_FIELDS.contains(&k.as_str());
                    let page = matches!(k.as_str(), "paper" | "margin" | "width" | "height" | "flipped" | "numbering" | "staff-space");
                    let shown = if a.quoted { format!("\"{}\"", a.text) } else { v.to_string() };
                    let help = if hidden && known {
                        format!("to hide it, write `#show {kind}: it => {{ show {k}: none; it }}`")
                    } else if fields {
                        format!("write `#set {kind}(info: ({k}: {shown}))`")
                    } else if page {
                        format!("write `#set {kind}(page: ({k}: {shown}))`")
                    } else {
                        format!("write `#set {kind}({}: (setting: value))`, e.g. `#set {kind}(page: (paper: \"a4\"))`", if known { k.as_str() } else { "element" })
                    };
                    let msg = if known { format!("`{k}` takes its settings as a dictionary") } else { format!("`#set {kind}` has no setting `{k}`") };
                    self.arg_error(a, msg).code(E0116).help(help);
                }
            }
        }
        self.in_output = was;
        self.check_melody(kind, &inner);
        let target = match (kind, refs.len()) {
            ("score", _) => OutputTarget::Score,
            ("lead-sheet", _) => OutputTarget::LeadSheet,
            (_, 0) => OutputTarget::Parts { only: None },
            (_, 1) => OutputTarget::Part(refs[0].0.clone(), refs[0].1),
            _ => OutputTarget::Parts { only: Some(refs) },
        };
        OutputBlock { target, header: inner.header, globals: inner.globals, style: inner.style, rules: inner.rules, hidden_parts: inner.hidden_parts, span }
    }

    /// `#show score: …` and `#show part: …`: rules for the full score or the
    /// part scores only, as a show rule scopes them in Typst. The transform is
    /// a set rule, `set text(fill: navy)`, or a function that applies rules to
    /// what it is given, `it => { show names: none; it }`.
    /// `part.where(label: "horn")` is one part score. `None` after an error.
    fn show_output(&mut self, kind: &str, start: usize, in_music: bool) -> Option<OutputBlock> {
        self.ident();
        let mut target = Some(match kind {
            "score" => OutputTarget::Score,
            "lead-sheet" => OutputTarget::LeadSheet,
            _ => OutputTarget::Parts { only: None },
        });
        if self.eat('.') {
            let method = self.ident();
            let mut args = vec![];
            if self.eat('(') {
                self.arg_list(&mut args);
            }
            target = match args.as_slice() {
                [a] if kind == "part" && method == "where" && a.name.as_deref() == Some("label") => {
                    let label = a.text.trim().trim_start_matches('@').to_string();
                    let off = usize::from(a.quoted) + usize::from(!a.quoted && a.text.starts_with('@'));
                    Some(OutputTarget::Part(label.clone(), self.g(a.start + off, a.start + off + label.len())))
                }
                _ => {
                    let help = if kind == "part" { "one part score is `#show part.where(label: \"horn\"): …`".to_string() } else { format!("there is one {}: write `#show {kind}: …`", r::output_name(kind)) };
                    self.error(start, format!("cannot select this `{kind}`")).code(E0115).help(help);
                    None
                }
            };
        }
        self.skip_inline_ws();
        if !self.eat(':') {
            self.error(start, "expected `:` after the selector of a show rule").code(E0115).help(format!("write `#show {kind}: set text(size: 9pt)`"));
            return None;
        }
        self.skip_inline_ws();
        let body = self.pos;
        let was = std::mem::replace(&mut self.in_output, true);
        let inner = self.output_transform(kind, body);
        self.in_output = was;
        if let Some(inner) = &inner {
            self.check_melody(kind, inner);
        }
        if in_music {
            self.error(start, format!("rules for the {} cannot be written in music", r::output_name(kind)))
                .code(E0115)
                .help(format!("write `#show {kind}: …` at the top of the file, or in a movement"));
            return None;
        }
        let (target, inner) = (target?, inner?);
        Some(OutputBlock { target, header: inner.header, globals: inner.globals, style: inner.style, rules: inner.rules, hidden_parts: inner.hidden_parts, span: self.sp(start) })
    }

    /// The transform of `#show score:`, from `body`: the rules it applies.
    fn output_transform(&mut self, kind: &str, body: usize) -> Option<Document> {
        let mut inner = Document::default();
        if self.eat_word("set") {
            let got = self.rule_statement("set", body, false);
            self.eat(';');
            self.apply_output_rule(kind, body, &mut inner, got);
            return Some(inner);
        }
        // `it => { … }` or `it => [ … ]`.
        let parens = self.eat('(');
        self.skip_inline_ws();
        let name = self.ident();
        self.skip_inline_ws();
        if parens {
            self.eat(')');
            self.skip_inline_ws();
        }
        let arrow = !name.is_empty() && self.eat_str("=>");
        if arrow {
            self.skip_ws();
        }
        let open = self.pos;
        let markup = self.peek() == Some('[');
        if !arrow || !(markup || self.peek() == Some('{')) {
            self.pos = body;
            self.typst_until(false);
            self.error(body, format!("the `{kind}` takes a set rule or a function that applies rules to it"))
                .code(E0115)
                .help(format!("write `#show {kind}: set text(size: 9pt)`, or `#show {kind}: it => {{ show names: none; it }}`"));
            return None;
        }
        self.bump();
        let close = if markup { ']' } else { '}' };
        let mut shown = false;
        loop {
            self.skip_ws();
            if self.at_eof() {
                self.unclosed(open, open + 1, close, "function");
                return None;
            }
            if self.eat(close) {
                break;
            }
            if self.eat(';') {
                continue;
            }
            let s = self.pos;
            let hash = self.eat('#');
            if hash == markup {
                if let Some(kw) = ["set", "show"].into_iter().find(|k| self.eat_word(k)) {
                    let got = self.rule_statement(kw, s, false);
                    if shown {
                        self.error(s, format!("this rule comes after `{name}`, so it applies to nothing")).code(E0115).help(format!("write the rules before `{name}`"));
                        continue;
                    }
                    self.apply_output_rule(kind, s, &mut inner, got);
                    continue;
                }
                if !shown && self.eat_word(&name) {
                    shown = true;
                    continue;
                }
            }
            self.typst_until(false);
            if self.pos == s {
                self.bump();
            }
            let eg = if markup { "#show names: none" } else { "show names: none" };
            self.error(s, format!("only rules and then `{name}` can go in `#show {kind}`")).code(E0115).help(format!("e.g. `{eg}`"));
            // One error is enough: skip to the end of the function.
            let mut depth = 0;
            while let Some(c) = self.peek() {
                match c {
                    '"' => {
                        self.string();
                        continue;
                    }
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' if depth > 0 => depth -= 1,
                    c if c == close => {
                        self.bump();
                        break;
                    }
                    _ => {}
                }
                self.bump();
            }
            return None;
        }
        if !shown {
            let it = if markup { format!("#{name}") } else { name.clone() };
            self.error(body, format!("this function shows nothing: it does not end with `{it}`")).code(E0115).help(format!("write `{it}` after the rules, as in Typst"));
            return None;
        }
        Some(inner)
    }

    /// Add a rule of `#show score: …` to what it applies; one that is itself
    /// for one output has no place there.
    /// The melody is chosen for the lead sheet, and for the whole file.
    fn check_melody(&mut self, kind: &str, inner: &Document) {
        let Some(e) = inner.style.iter().find(|e| e.key == "layout.melody") else { return };
        let help = "write `#set lead-sheet(layout: (melody: @voice))`, or `#set layout(melody: @voice)`, at the top of the main file";
        if kind != "lead-sheet" {
            self.error_at(e.span, format!("there is no melody to choose in the {}", r::output_name(kind))).code(E0116).help(help);
        } else if self.in_movement {
            self.error_at(e.span, "the melody cannot be chosen in a movement").code(E0116).help(help);
        }
    }

    fn apply_output_rule(&mut self, kind: &str, start: usize, inner: &mut Document, got: RuleParts) {
        if got.output.is_some() {
            self.error(start, format!("`#show {kind}` cannot hold rules for an output")).code(E0115).help("write them on their own, at the top of the file or in a movement");
            return;
        }
        Self::apply_rule(inner, got);
    }

    /// Eat the word `w`, if it is next as a whole word.
    fn eat_word(&mut self, w: &str) -> bool {
        let whole = self.rest().strip_prefix(w).is_some_and(|r| !r.starts_with(is_ident_char));
        if whole {
            self.pos += w.len();
        }
        whole
    }

    /// `#set group(setting: value, …)`: a text element, an element with
    /// settings, or a style group.
    fn set_group(&mut self, t: &str, name_span: Span, span: Span, named: &[Arg], in_music: bool, parts: &mut RuleParts) {
        let Some(el) = self.element_named(t, name_span) else { return };
        // An alias (`rehearsal`) names the element by its command's other name.
        let t = el.map_or(r::group_named(t), |e| e.name);
        let mut typst = vec![];
        // `text()` arguments on another element: as in Typst, they
        // need a show-set rule (`#show title: set text(…)`).
        let mut text_args: Vec<String> = vec![];
        let mut kept: Vec<String> = vec![];
        let first = parts.style.len();
        for a in named {
            if !(el.is_some_and(|e| e.is_text()) && t != "text" && r::TEXT_ARGS.contains(&a.name.as_deref().unwrap_or_default()) && el.and_then(|e| e.style_key(a.name.as_deref().unwrap_or_default())).is_none()) {
                kept.push(format!("{}: {}", a.name.as_deref().unwrap_or_default(), if a.quoted { format!("\"{}\"", a.text) } else { a.text.trim().to_string() }));
            }
        }
        for a in named {
            let k = a.name.clone().unwrap_or_default();
            if let Some(key) = el.as_ref().and_then(|e| e.style_key(&k)).or_else(|| el.is_none().then(|| format!("{t}.{k}")).filter(|key| crate::style::Style::keys().contains(key))) {
                if in_music && LOOK_SETTINGS.contains(&key.as_str()) {
                    if let Some(v) = self.look_value(&key, a) {
                        parts.look.push((key, v));
                    }
                    continue;
                }
                if in_music {
                    let shown = format!("#set {t}({k}: {})", a.text);
                    self.arg_error(a, format!("`{k}` is {} {} setting, which applies to the whole score", article(crate::style::category(&key).name()), crate::style::category(&key).name())).code(E0116).help(format!("write `{shown}` at the top of the file, or in `#set score(…)`/`#set part(…)`"));
                    continue;
                }
                let value = if r::MARKUP_SETTINGS.contains(&key.as_str()) {
                    // Typst markup: `[Muta in]`, or a string shown as it is.
                    let v = a.text.trim();
                    match v.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                        Some(inner) if !a.quoted => {
                            self.typst_markup_arg(TypstKind::Text, a);
                            serde_json::Value::String(inner.trim().to_string())
                        }
                        _ if a.quoted => serde_json::Value::String(escape_markup(&a.text)),
                        _ => {
                            self.arg_error(a, format!("expected text for `{k}`")).code(E0116).help(format!("write `{k}: [Typst markup]` or `{k}: \"plain text\"`"));
                            continue;
                        }
                    }
                } else if key.ends_with(".color") || LOOK_SETTINGS.contains(&key.as_str()) {
                    // A Typst colour (`rgb("#c00")`) or a word, as written, checked here.
                    match self.look_value(&key, a) {
                        Some(v) => serde_json::Value::String(v),
                        None => continue,
                    }
                } else {
                    self.arg_json(a)
                };
                parts.style.push(StyleEntry { key, value, span: self.g(a.start, a.end) });
            } else if el.is_some_and(|e| e.is_text()) && r::TEXT_ARGS.contains(&k.as_str()) {
                let value = r::typst_value(&k, a.text.trim(), a.quoted);
                let v = format!("{k}: {value}");
                if t == "text" {
                    self.typst_text_arg(a, &k, &value);
                    typst.push(v);
                } else {
                    text_args.push(v);
                }
            } else {
                let mut known: Vec<String> = vec![];
                if let Some(e) = el {
                    known.extend(e.settings.iter().map(|(a, _)| a.to_string()));
                    if e.is_text() {
                        known.extend(r::TEXT_ARGS.iter().map(|s| s.to_string()));
                    }
                }
                let group = el.map_or(Some(t), |e| e.group);
                if let Some(g) = group {
                    known.extend(crate::style::Style::keys().iter().filter_map(|key| key.strip_prefix(&format!("{g}.")).map(str::to_string)));
                }
                let near = closest(&k, &known).map(str::to_string);
                let retired = r::RETIRED_SETTINGS.iter().find(|(old, _)| *old == format!("{t}.{k}")).map(|(_, new)| *new);
                let mut e = self.arg_error(a, format!("`{t}` has no setting `{k}`")).code(E0116);
                if let Some(new) = retired {
                    e = e.help(format!("this is a rule now: write `{new}`"));
                } else if let Some(n) = near {
                    e = e.help(format!("did you mean `{n}`?"));
                }
                if el.is_some_and(|e| e.is_text()) {
                    let _ = e.note(format!("style the text of `{t}` with a show-set rule: `#show {t}: set text(…)`"));
                } else {
                    let _ = e.note(format!("run `rastrum style {t}` for its settings"));
                }
            }
        }
        // A preset comes before the settings written with it, which win over it.
        parts.style[first..].sort_by_key(|e| e.key != "chords.preset");
        if !text_args.is_empty() {
            let mut fix = vec![];
            if !kept.is_empty() {
                fix.push(format!("#set {t}({})", kept.join(", ")));
            }
            fix.push(format!("#show {t}: set text({})", text_args.join(", ")));
            self.error_at(span, format!("`{t}` has no text settings: text is styled with a show-set rule"))
                .code(E0116)
                .suggest(span, fix.join(" "), "write it as in Typst, with `set text(…)` in a show rule")
                .note("only `#set text(…)` takes `text()` arguments directly; other elements take them as `#show element: set text(…)`");
        }
        if !typst.is_empty() {
            parts.rule = Some(Rule { kind: RuleKind::Set, element: t.to_string(), selector: String::new(), fields: vec![], body: typst.join(", "), span });
        }
    }

    /// `#set notation(beams: (auto: false))`, `#set engraving(…)`, and the
    /// groups in `#set layout(…)`: each argument names a style group or an
    /// element, with its settings in a dictionary. They are the same settings
    /// as `#set beams(…)` sets; each one belongs to one of the three.
    fn set_category(&mut self, cat: &str, span: Span, named: &[Arg], in_music: bool, parts: &mut RuleParts) {
        use crate::style::{category, Category};
        let want = Category::from_name(cat).unwrap_or(Category::Engraving);
        for a in named {
            let g = a.name.clone().unwrap_or_default();
            let v = a.text.trim();
            if a.quoted || !(v.starts_with('(') && v.ends_with(')')) {
                let ex = if want == Category::Layout { "page: (paper: \"a5\")" } else if want == Category::Notation { "beams: (auto: false)" } else { "beams: (thickness: 0.6)" };
                let mut e = self.arg_error(a, format!("`{g}` takes its settings as a dictionary")).code(E0116).help(format!("write `#set {cat}({g}: (setting: value))`, e.g. `#set {cat}({ex})`"));
                if want == Category::Layout {
                    e = e.note("the layout's own settings are template, melody, bars-per-system, systems-per-page, page-turns, split-long-bars, first-indent, indent, blank-pages and blank-systems");
                }
                let _ = e;
                continue;
            }
            let inner = self.dict_args(a);
            for x in inner.iter().filter(|x| x.name.is_none()) {
                self.arg_error(x, format!("`{g}` takes named settings only")).code(E0116).help(format!("write `#set {cat}({g}: (setting: value))`"));
            }
            let inner: Vec<Arg> = inner.into_iter().filter(|x| x.name.is_some()).collect();
            let mut got = RuleParts::default();
            match g.as_str() {
                "page" => {
                    if in_music {
                        self.error_at(span, "the page cannot be set in music").code(E0116).help("write it at the top of the file, or in `#set score(…)`/`#set part(…)`");
                        continue;
                    }
                    for x in &inner {
                        self.page_arg(x, &mut got.style);
                    }
                }
                "info" | "layout" | "notation" | "engraving" | "score" | "part" | "lead-sheet" => {
                    self.arg_error(a, format!("`{g}` is not a group of {cat} settings")).code(E0116).help(format!("write `#set {g}(…)` on its own"));
                    continue;
                }
                _ => {
                    let gs = self.name_span(a);
                    self.set_group(&g, gs, span, &inner, in_music, &mut got);
                }
            }
            parts.look.append(&mut got.look);
            let mut reported: Vec<Span> = vec![];
            for e in got.style {
                let c = category(&e.key);
                if c == want {
                    parts.style.push(e);
                    continue;
                }
                // One error for each argument, as written (`paper: "a5"`, not `page.size`).
                if reported.contains(&e.span) {
                    continue;
                }
                reported.push(e.span);
                let (grp, field) = e.key.split_once('.').unwrap_or((e.key.as_str(), ""));
                let written = inner.iter().find(|x| self.g(x.start, x.end) == e.span);
                let k = written.and_then(|x| x.name.clone()).unwrap_or_else(|| field.to_string());
                let shown = written.map(|x| if x.quoted { format!("\"{}\"", x.text) } else { x.text.trim().to_string() }).unwrap_or_else(|| "…".into());
                let own = if grp == "page" || crate::rules::element(&g).is_some() { g.clone() } else { grp.to_string() };
                self.error_at(e.span, format!("`{}` is {} {} setting, not {} {} one", e.key, article(c.name()), c.name(), article(cat), cat))
                    .code(E0116)
                    .help(format!("write `#set {}({own}: ({k}: {shown}))`, or `#set {own}({k}: {shown})`", c.name()))
                    .note("every setting is a layout, notation or engraving setting: `rastrum style layout`, `rastrum style notation` and `rastrum style engraving` list them");
            }
            if let Some(rule) = got.rule {
                if want != Category::Engraving {
                    self.error_at(rule.span, format!("text settings are engraving settings, not {cat} ones")).code(E0116).help(format!("write `#set engraving({g}: ({}))`, or `#set {g}({})`", rule.body, rule.body));
                } else if parts.rule.is_none() {
                    parts.rule = Some(rule);
                } else {
                    // One rule per statement: a second element's text settings go in their own statement.
                    self.error_at(rule.span, "only one element's text can be styled in one `#set engraving(…)`").code(E0116).help(format!("write `#set {g}({})` on its own", rule.body));
                }
            }
        }
    }

    /// Check `template:` of `#set layout(…)`: a known template, at the top
    /// of the work. False (reported) if it is not.
    fn layout_template(&mut self, a: &Arg) -> bool {
        let v = a.text.trim().trim_matches('"').to_string();
        if self.in_output || self.in_movement {
            let (inside, why) = if self.in_output {
                ("`#set score(…)` or `#set part(…)`", "the template decides which of them applies")
            } else {
                ("a movement", "every movement of a work is engraved with the same template")
            };
            self.arg_error(a, format!("the template cannot be set in {inside}"))
                .code(E0116)
                .help(format!("write `#set layout(template: \"{v}\")` at the top of the main file"))
                .note(why);
            return false;
        }
        if crate::style::TEMPLATES.contains(&v.as_str()) {
            return true;
        }
        let names: Vec<String> = crate::style::TEMPLATES.iter().map(|s| s.to_string()).collect();
        let near = closest(&v, &names).map(str::to_string);
        let mut e = self.arg_error(a, format!("there is no template `{v}`")).code(E0116).label("unknown template");
        if let Some(n) = near {
            e = e.help(format!("did you mean `\"{n}\"`?"));
        }
        e.note(format!("the templates are {}", crate::style::TEMPLATES.iter().map(|t| format!("`\"{t}\"`")).collect::<Vec<_>>().join(", ")));
        false
    }

    /// The element or style group a rule names: `Some(Some(element))`,
    /// `Some(None)` for a style group, `None` (reported) if unknown.
    fn element_named(&mut self, t: &str, span: Span) -> Option<Option<&'static Element>> {
        if let Some(e) = r::element(t) {
            return Some(Some(e));
        }
        if r::style_groups().contains(&r::group_named(t)) {
            return Some(None);
        }
        let names: Vec<String> = r::all_names().iter().map(|s| s.to_string()).collect();
        let near = closest(t, &names).map(str::to_string);
        let mut e = self.error_at(span, format!("there is no element `{t}`")).code(E0115).label("unknown element");
        if let Some(n) = near {
            e = e.suggest(span, n.clone(), format!("did you mean `{n}`?"));
        }
        e.note("set rules name a text element (`tempo`, `markup`, `title`, …), a style group (`beams`, `slurs`, …), `layout`, `notation`, `engraving`, `page`, `info`, `score`, `part` or `lead-sheet`");
        None
    }

    /// An argument's value as a style value: `0.6`, `true`, `circle`, `"a4"`.
    fn arg_json(&mut self, a: &Arg) -> serde_json::Value {
        if a.quoted {
            return serde_json::Value::String(a.text.clone());
        }
        let saved = self.pos;
        let cut: Rc<str> = Rc::from(&self.src[..a.end]);
        let full = std::mem::replace(&mut self.src, cut);
        self.pos = a.start;
        let v = self.style_value();
        self.src = full;
        self.pos = saved;
        v
    }

    /// One argument of `#set page(…)`: Typst's names, or a `page` style setting.
    fn page_arg(&mut self, a: &Arg, style: &mut Vec<StyleEntry>) {
        let k = a.name.clone().unwrap_or_default();
        let span = self.g(a.start, a.end);
        let v = a.text.trim().to_string();
        let mut set = |key: &str, value: serde_json::Value| style.push(StyleEntry { key: format!("page.{key}"), value, span });
        let s = |x: &str| serde_json::Value::String(x.to_string());
        match k.as_str() {
            "paper" => set("size", s(&v)),
            "flipped" => match v.as_str() {
                "true" => set("orientation", s("landscape")),
                "false" => set("orientation", s("portrait")),
                _ => {
                    self.arg_error(a, "expected `true` or `false`").code(E0116);
                }
            },
            "numbering" => set("page-numbers", serde_json::Value::Bool(v != "none")),
            "margin" => {
                let inner = v.strip_prefix('(').and_then(|v| v.strip_suffix(')'));
                match inner {
                    None => {
                        for side in ["top", "bottom", "left", "right"] {
                            set(&format!("margin-{side}"), s(&v));
                        }
                    }
                    Some(inner) => {
                        let mut entries: Vec<(String, String)> = vec![];
                        for e in inner.split(',').map(str::trim).filter(|e| !e.is_empty()) {
                            let Some((side, len)) = e.split_once(':') else { continue };
                            entries.push((side.trim().to_string(), len.trim().to_string()));
                        }
                        // `rest` first, then `x`/`y`, then single sides, as in Typst.
                        let order = |n: &str| match n {
                            "rest" => 0,
                            "x" | "y" => 1,
                            _ => 2,
                        };
                        entries.sort_by_key(|(n, _)| order(n));
                        for (side, len) in entries {
                            let sides: &[&str] = match side.as_str() {
                                "rest" => &["top", "bottom", "left", "right"],
                                "x" | "inside" | "outside" => &["left", "right"],
                                "y" => &["top", "bottom"],
                                "top" => &["top"],
                                "bottom" => &["bottom"],
                                "left" => &["left"],
                                "right" => &["right"],
                                other => {
                                    let other = other.to_string();
                                    self.arg_error(a, format!("unknown margin `{other}`")).code(E0116).help("the margins are top, bottom, left, right, x, y and rest");
                                    continue;
                                }
                            };
                            for side in sides {
                                set(&format!("margin-{side}"), s(&len));
                            }
                        }
                    }
                }
            }
            "width" | "height" => set(&k, s(&v)),
            other => {
                let key = format!("page.{other}");
                if crate::style::Style::keys().contains(&key) {
                    let value = self.arg_json(a);
                    style.push(StyleEntry { key, value, span });
                } else {
                    let mut known: Vec<String> = ["paper", "width", "height", "flipped", "margin", "numbering"].iter().map(|s| s.to_string()).collect();
                    known.extend(crate::style::Style::keys().iter().filter_map(|k| k.strip_prefix("page.").map(str::to_string)));
                    let near = closest(other, &known).map(str::to_string);
                    let other = other.to_string();
                    let mut e = self.arg_error(a, format!("`page` has no setting `{other}`")).code(E0116);
                    if let Some(n) = near {
                        e = e.help(format!("did you mean `{n}`?"));
                    }
                    e.note("`#set page` takes Typst's `paper`, `width`, `height`, `flipped`, `margin` and `numbering`, and the `page` style settings");
                }
            }
        }
    }

    /// After `#show`: `selector: transform`, to the end of the line.
    fn show_rule(&mut self, start: usize) -> Option<Rule> {
        self.skip_inline_ws();
        let sel_start = self.pos;
        let selector = self.typst_until(true);
        let sel_end = self.pos;
        if !self.eat(':') {
            self.error(start, "expected `:` after the selector of a show rule").code(E0115).help("write `#show tempo: upper` or `#show \"pizz.\": smallcaps`");
            return None;
        }
        self.skip_inline_ws();
        let body_at = self.pos;
        let body = if self.rest().starts_with("set ") { self.set_body() } else { self.typst_until(false) };
        let span = self.sp(start);
        if in_music_leftover(&body) {
            let (t, rest) = body.split_once(' ').unwrap_or((&body, ""));
            let (t, rest) = (t.to_string(), rest.to_string());
            self.error(start, "a show rule runs to the end of its line").code(E0115).help(format!("end the line after `{t}`, and write `{rest}` on the next line"));
            return None;
        }
        if body.is_empty() {
            self.error(start, "expected what to show after `:`").code(E0115).help("e.g. `#show mark: box.with(stroke: 1pt)`");
            return None;
        }
        let sel = selector.trim().to_string();
        let head: String = sel.chars().take_while(|&c| is_ident_char(c)).collect();
        let sel_span = self.g(sel_start, sel_end);
        let body_span = self.g(body_at, body_at + body.len());
        // As the package applies it: a text element's rule to a labelled box.
        let checked = |before: String, after: &'static str| TypstSource { kind: TypstKind::Rule, span: body_span, before, code: body.clone(), after, dir: String::new(), sees: usize::MAX };
        if sel.is_empty() || sel.starts_with(['"', '<']) || r::TYPST_SELECTORS.iter().any(|t| sel == *t || sel.starts_with(&format!("{t}.")) || sel.starts_with(&format!("{t}("))) || head == "regex" {
            self.sources.typst.push(checked(if sel.is_empty() { "#show: ".into() } else { format!("#show {sel}: ") }, "\nx"));
            return Some(Rule { kind: RuleKind::Show, element: String::new(), selector: sel, fields: vec![], body, span });
        }
        match r::element(&head) {
            Some(e) if e.name == "text" && (sel == "text" || where_args(&sel[4..]).is_some()) => {
                // Typst's own `text`, with its fields: `text.where(size: 9pt)`.
                self.sources.typst.push(checked(format!("#show {sel}: "), "\nx"));
                Some(Rule { kind: RuleKind::Show, element: String::new(), selector: sel, fields: vec![], body, span })
            }
            Some(e) if e.is_text() && sel == head => {
                self.sources.typst.push(checked("#show <x>: ".into(), "\n#box[x]<x>"));
                Some(Rule { kind: RuleKind::Show, element: e.name.to_string(), selector: String::new(), fields: vec![], body, span })
            }
            Some(e) if e.is_text() && e.name != "text" && where_args(&sel[head.len()..]).is_some() => {
                let fields = self.where_fields(e, sel_start + head.len(), sel_end)?;
                self.sources.typst.push(checked("#show <x>: ".into(), "\n#box[x]<x>"));
                Some(Rule { kind: RuleKind::Show, element: e.name.to_string(), selector: String::new(), fields, body, span })
            }
            Some(e) if sel != head && e.is_text() => {
                self.error_at(sel_span, format!("`{sel}` cannot select part of `{head}`")).code(E0115).help(format!("select every `{head}`, `#show {head}: …`, or those with a field, `#show {head}.where({}: …): …`", e.fields().next().map_or("text", |f| f.name)));
                None
            }
            _ if r::style_groups().contains(&r::group_named(&head)) || matches!(head.as_str(), "page" | "info") => {
                self.error_at(sel_span, format!("`{head}` is not text, so a show rule cannot change it")).code(E0115).help(format!("change its settings with `#set {head}(…)`"));
                None
            }
            _ => {
                let names: Vec<String> = r::ELEMENTS.iter().filter(|e| e.is_text()).map(|e| e.name.to_string()).chain(r::TYPST_SELECTORS.iter().map(|s| s.to_string())).collect();
                let near = closest(&head, &names).map(str::to_string);
                let mut e = self.error_at(sel_span, format!("there is no element `{head}`")).code(E0115).label("unknown element");
                if let Some(n) = near {
                    e = e.suggest(sel_span, n.clone(), format!("did you mean `{n}`?"));
                }
                e.note("a show rule selects a text element (`tempo`, `mark`, `title`, …), text (`\"pizz.\"`, `regex(\"…\")`) or a Typst element in text (`strong`, `emph`)");
                None
            }
        }
    }

    /// The arguments of `.where(verse: 2)`, written in `from..to`: the fields
    /// of `e` that a text must have. `None` after an error.
    fn where_fields(&mut self, e: &'static Element, from: usize, to: usize) -> Option<Vec<(&'static str, FieldValue)>> {
        let (pos, src) = (self.pos, self.src.clone());
        self.src = Rc::from(&src[..to]);
        self.pos = from + self.src[from..].find('(').unwrap_or(0) + 1;
        let mut args = vec![];
        self.arg_list(&mut args);
        (self.pos, self.src) = (pos, src);
        let known: Vec<String> = e.fields().map(|f| f.name.to_string()).collect();
        let listed = known.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let mut out = vec![];
        let mut ok = true;
        for a in &args {
            let Some(name) = a.name.clone() else {
                ok = false;
                self.arg_error(a, "`where` takes named fields only").code(E0115).help(format!("write `{}.where(field: value)`", e.name));
                continue;
            };
            let Some(field) = e.fields().find(|f| f.name == name) else {
                ok = false;
                let near = closest(&name, &known).map(str::to_string);
                let mut d = self.arg_error(a, format!("`{}` has no field `{name}`", e.name)).code(E0115);
                if let Some(n) = near {
                    d = d.help(format!("did you mean `{n}`?"));
                }
                d.note(if known.is_empty() { format!("`{}` has no fields to select by", e.name) } else { format!("the fields of `{}` are {listed}", e.name) });
                continue;
            };
            match field.read(a.text.trim(), a.quoted) {
                Some(v) => out.push((field.name, v)),
                None => {
                    ok = false;
                    self.arg_error(a, format!("`{name}` is {}", field.kind.describe())).code(E0115).help(format!("e.g. `#show {}.where({name}: {}): …`", e.name, field.example));
                }
            }
        }
        if args.is_empty() {
            let span = self.g(from, to);
            self.error_at(span, "`where` needs a field").code(E0115).help(format!("e.g. `#show {}.where(…): …`{}", e.name, if known.is_empty() { String::new() } else { format!("; its fields are {listed}") }));
            return None;
        }
        ok.then_some(out)
    }

    /// `#show @oboe: none`: the part is read, so cues can show it, but it gets
    /// no staff. A part can only be hidden: it is music, not text.
    fn hide_part(&mut self, start: usize) -> Option<(String, Span)> {
        self.bump(); // '@'
        let at = self.pos;
        let label = self.ident();
        let label_span = self.g(at, self.pos);
        if label.is_empty() {
            self.typst_until(false);
            self.error(start, "expected a part label after `@`").code(E0115).help("write `#show @oboe: none`");
            return None;
        }
        self.skip_inline_ws();
        if !self.eat(':') {
            self.typst_until(false);
            self.error(start, "expected `:` after the selector of a show rule").code(E0115).help(format!("write `#show @{label}: none`"));
            return None;
        }
        self.skip_inline_ws();
        let body_at = self.pos;
        let body = self.typst_until(false);
        if body != "none" {
            let span = self.g(body_at, body_at + body.len());
            self.error_at(span, format!("a part can only be hidden: `#show @{label}: none`")).code(E0115).label("not `none`").note("a show rule on a part keeps its music for cues and leaves out its staff; style a part's text with rules inside its part");
            return None;
        }
        Some((label, label_span))
    }

    /// A show-set body, `set text(…)`, which ends at its closing parenthesis
    /// so that music may follow on the line.
    fn set_body(&mut self) -> String {
        let s = self.pos;
        while let Some(c) = self.peek() {
            if c == '(' || c == '\n' {
                break;
            }
            self.bump();
        }
        if self.peek() == Some('(') {
            let mut depth = 0i32;
            while let Some(c) = self.peek() {
                match c {
                    '"' => {
                        self.string();
                        continue;
                    }
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => {
                        depth -= 1;
                        if depth == 0 {
                            self.bump();
                            break;
                        }
                    }
                    _ => {}
                }
                self.bump();
            }
        }
        let out = self.src[s..self.pos].trim().to_string();
        self.eat(';');
        out
    }

    /// Typst source up to a `:` (for a selector) or to the end of the line or
    /// a `;` (for a transform), with brackets balanced and strings skipped. A
    /// closing bracket with none open ends it too, so the rule may end a block.
    fn typst_until(&mut self, colon: bool) -> String {
        let s = self.pos;
        let mut depth = 0i32;
        while let Some(c) = self.peek() {
            match c {
                '"' => {
                    self.string();
                    continue;
                }
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => break,
                ')' | ']' | '}' => depth -= 1,
                ':' if colon && depth == 0 => break,
                '\n' | ';' if depth == 0 => break,
                '/' if depth == 0 && matches!(self.peek_at(1), Some('/' | '*')) => break,
                _ => {}
            }
            self.bump();
        }
        let out = self.src[s..self.pos].trim().to_string();
        if !colon {
            self.eat(';');
        }
        out
    }

    /// A rule written in music: rules for text start a new scope here.
    pub(super) fn rule_in_music(&mut self, kw: &str, start: usize, items: &mut Vec<Item>) {
        let parts = self.rule_statement(kw, start, true);
        if !parts.look.is_empty() {
            let mut look = self.look.clone();
            for (k, v) in &parts.look {
                if k == "fingering.kind" {
                    // `auto` is the instrument's own kind, whatever the score says.
                    look.fingering = Some(v.clone());
                    continue;
                }
                if k == "notes.stem" {
                    // `auto` too wins over the whole score's.
                    (look.stem, look.stem_outside) = (Some(v.clone()), false);
                    continue;
                }
                let v = (!matches!(v.as_str(), "auto")).then(|| v.clone());
                match k.as_str() {
                    "noteheads.shape" => look.shape = v,
                    "noteheads.shape-notes" => look.shape_notes = v,
                    "noteheads.names" => look.names = v,
                    "noteheads.color" => look.head_color = v,
                    _ => look.color = v,
                }
            }
            self.look = look.clone();
            items.push(self.cmd(Command::Look(look), start));
        }
        if let Some((label, _)) = &parts.hide {
            let span = self.sp(start);
            self.error_at(span, "a part is hidden from a whole output, not from music").code(E0115).help(format!("write `#show @{label}: none` at the top of the file, in a movement or in `#set score(…)`/`#set part(…)`"));
        }
        if let Some(rule) = parts.rule {
            self.check_reach(&rule);
            self.scopes.push(ScopeNode { parent: self.scope, rule });
            self.scope = self.scopes.len() as u32;
        }
    }

    /// A rule in `#lyrics[ … ]`, for the syllables after it.
    pub(super) fn rule_in_lyrics(&mut self, kw: &str, start: usize) {
        let mut items = vec![];
        let look = self.look.clone();
        self.rule_in_music(kw, start, &mut items);
        self.look = look;
        if !items.is_empty() {
            let span = self.sp(start);
            self.warn(span, "how notes look and are fingered cannot change in lyrics").code(W0006).help("write the rule in the music");
        }
    }

    /// Warn about a rule in music for a text that music does not have.
    fn check_reach(&mut self, rule: &Rule) {
        let global = matches!(self.spacer_line, Some(SpacerLine::Global));
        let (what, help) = if r::PAGE_TEXTS.contains(&rule.element.as_str()) {
            ("belongs to the page, not to music", "write it at the top of the file, in a movement or in `#set score(…)`/`#set part(…)`")
        } else if rule.element == "bar-numbers" && !global {
            ("counts the bars of the whole score, not of one part", "write it in `#global[ … ]`, to apply from there on, or at the top of the file")
        } else {
            return;
        };
        self.warn(rule.span, format!("a rule for `{}` has no effect here", rule.element)).code(W0006).label(what).help(help);
    }

    /// A rule at the top level of a file or movement.
    pub(super) fn rule_top(&mut self, doc: &mut Document, kw: &str, start: usize) {
        let parts = self.rule_statement(kw, start, false);
        Self::apply_rule(doc, parts);
    }

    /// Add what a rule gives to the document it is written in.
    fn apply_rule(doc: &mut Document, parts: RuleParts) {
        doc.style.extend(parts.style);
        for (k, v) in parts.header {
            doc.header.retain(|(hk, _)| *hk != k);
            if !v.is_empty() {
                doc.header.push((k, v));
            }
        }
        if let Some(rule) = parts.rule {
            doc.rules.push(rule);
        }
        doc.hidden_parts.extend(parts.hide);
        doc.outputs.extend(parts.output);
    }

    /// The old `#title[…]` (or `#title("…")`): an error that shows the set rule.
    pub(super) fn old_header_field(&mut self, name: &str, start: usize) {
        let Some((_, value)) = self.header_field(name, start) else { return };
        let span = self.sp(start);
        let fix = format!("#set info({name}: [{value}])");
        self.error_at(span, format!("header fields are set with `#set info(…)`"))
            .code(E0110)
            .suggest(span, fix, "write it as a set rule, as in Typst");
    }

    /// The old `#style[ … ]`: an error that shows the set rules to write.
    pub(super) fn old_style_block(&mut self, start: usize) {
        let Some(c) = self.open_body(start, "style") else { return };
        let mut doc = Document::default();
        self.style_block(&mut doc, "", End::Char(c));
        let span = self.sp(start);
        let fix = style_as_rules(&doc.style);
        let mut e = self.error_at(span, "style settings are set rules now").code(E0110);
        e = if fix.is_empty() {
            e.help("write each group's settings as `#set group(setting: value)`, e.g. `#set beams(thickness: 0.6)`; a file of settings becomes a file of set rules, included at the top level")
        } else {
            e.suggest(span, fix, "write the settings as set rules, one for each group")
        };
        let _ = e;
    }

    /// The old `#score[ … ]`, `#parts[ … ]` and `#parts(@horn)[ … ]`: an
    /// error that shows the set rule to write.
    pub(super) fn old_output_block(&mut self, word: &str, start: usize) {
        let kind = if word == "score" { "score" } else { "part" };
        let mut refs: Vec<String> = vec![];
        if self.eat('(') {
            let mut args = vec![];
            self.arg_list(&mut args);
            refs.extend(args.iter().filter(|a| a.name.is_none()).map(|a| a.text.trim().trim_start_matches(['@', '<']).trim_end_matches('>').to_string()));
        }
        self.skip_ws();
        let (mut args, mut shows, mut whole) = (vec![], vec![], true);
        if matches!(self.peek(), Some('[' | '{')) {
            let Some(c) = self.open_body(start, word) else { return };
            whole = self.old_output_body(End::Char(c), &mut args, &mut shows);
        }
        let span = self.sp(start);
        let what = if word == "score" { "the full score" } else { "part scores" };
        let mut fix = vec![];
        // Several labels alone still say which parts get a part score.
        if !args.is_empty() || refs.len() > 1 || shows.is_empty() {
            let all: Vec<String> = refs.iter().map(|h| format!("@{h}")).chain(args).collect();
            fix.push(format!("#set {kind}({})", all.join(", ")));
        }
        if !shows.is_empty() {
            let selectors = if refs.is_empty() { vec![kind.to_string()] } else { refs.iter().map(|h| format!("part.where(label: \"{h}\")")).collect() };
            fix.extend(selectors.iter().map(|sel| format!("#show {sel}: it => {{ {}; it }}", shows.join("; "))));
        }
        let e = self.error_at(span, format!("rules for {what} are `#set {kind}(…)` and `#show {kind}: …`")).code(E0110);
        let _ = if whole {
            e.suggest(span, fix.join(" "), "write the block as rules")
        } else {
            e.help(format!("write the settings as `#set {kind}(page: (paper: \"a4\"))` and the show rules as `#show {kind}: it => {{ show names: none; it }}`; an included file of settings becomes a file with its own `#set {kind}(…)`"))
        };
    }

    /// The rules of an old output block: arguments of `#set score(…)`, and
    /// show rules.
    /// False if something in it has no place there.
    fn old_output_body(&mut self, end: End, args: &mut Vec<String>, shows: &mut Vec<String>) -> bool {
        let mut whole = true;
        loop {
            self.skip_ws();
            if self.at_eof() || self.eat_end(end) {
                break;
            }
            let s = self.pos;
            if self.at_hash("show") {
                self.pos += "#show".len();
                self.skip_inline_ws();
                let selector = self.typst_until(true);
                self.eat(':');
                self.skip_inline_ws();
                let body = if self.rest().starts_with("set ") { self.set_body() } else { self.typst_until(false) };
                shows.push(format!("show {selector}: {body}"));
            } else if self.at_hash("set") || self.at_hash("transpose") {
                self.bump();
                let mut name = self.ident();
                if name == "set" {
                    self.skip_inline_ws();
                    name = self.ident();
                }
                let from = self.pos + 1;
                if self.eat('(') {
                    self.arg_list(&mut vec![]);
                    let inside = self.src[from..self.pos.max(from + 1) - 1].trim().trim_end_matches(',');
                    args.push(if name == "transpose" { format!("transpose: {inside}") } else { format!("{name}: ({inside})") });
                } else {
                    whole = false;
                }
            } else {
                whole = false;
                if self.eat('#') {
                    self.ident();
                    self.skip_call_syntax();
                }
                if self.pos == s {
                    self.bump();
                }
            }
        }
        whole
    }

    /// `#set` or `#show` next, as a whole word: which one.
    pub(super) fn at_rule(&self) -> Option<&'static str> {
        ["set", "show"].into_iter().find(|k| self.at_hash(k))
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::RuleKind;

    fn errors(src: &str) -> Vec<String> {
        crate::parser::parse(src).1.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect()
    }

    #[test]
    fn info_and_page() {
        let (doc, d, _) = crate::parser::parse(
            "#set info(title: [*Formatted* title], composer: \"A_B\", copyright: \"2026\")\n#set page(paper: \"a5\", flipped: true, margin: (x: 10mm, top: 5mm), numbering: none)\n#part(flute)[ c1 ]",
        );
        assert!(d.is_empty(), "{d:?}");
        let h: Vec<(&str, &str)> = doc.header.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(h, vec![("title", "*Formatted* title"), ("composer", "A\\_B"), ("copyright", "2026")]);
        let st: Vec<(String, String)> = doc.style.iter().map(|e| (e.key.clone(), e.value.to_string())).collect();
        for (k, v) in [("page.size", "\"a5\""), ("page.orientation", "\"landscape\""), ("page.margin-left", "\"10mm\""), ("page.margin-top", "\"5mm\""), ("page.page-numbers", "false")] {
            assert!(st.contains(&(k.to_string(), v.to_string())), "{k}: {st:?}");
        }
    }

    #[test]
    fn text_rules_and_style_settings() {
        let (doc, d, _) = crate::parser::parse("#set mark(enclosure: circle)\n#show rehearsal: set text(weight: \"regular\", fill: red)\n#set beams(thickness: 0.6)\n#show \"pizz.\": smallcaps\n#part(flute)[ c1 ]");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!((doc.rules[0].kind, doc.rules[0].element.as_str(), doc.rules[0].body.as_str()), (RuleKind::Show, "mark", "set text(weight: \"regular\", fill: red)"));
        assert_eq!((doc.rules[1].kind, doc.rules[1].selector.as_str(), doc.rules[1].body.as_str()), (RuleKind::Show, "\"pizz.\"", "smallcaps"));
        let keys: Vec<&str> = doc.style.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, vec!["marks.rehearsal-enclosure", "beams.thickness"]);
    }

    #[test]
    fn rules_in_music_are_scoped() {
        let (doc, d, _) = crate::parser::parse("#part(flute)[ c4^\"a\" #show markup: set text(fill: red) d^\"b\" #voices[ #show markup: upper\n e^\"c\" ][ f ] g^\"d\" ]");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(doc.scopes.len(), 2);
        assert_eq!(doc.scopes[1].parent, 1);
        let mut scopes = vec![];
        fn walk(items: &[crate::ast::Item], out: &mut Vec<u32>) {
            for i in items {
                match i {
                    crate::ast::Item::Cmd { cmd: crate::ast::Command::Markup(m), .. } => out.push(m.scope),
                    crate::ast::Item::Voices { voices, .. } => voices.iter().for_each(|v| walk(v, out)),
                    _ => {}
                }
            }
        }
        for v in &doc.parts[0].staves[0].voices {
            walk(v, &mut scopes);
        }
        scopes.sort();
        assert_eq!(scopes, vec![0, 1, 1, 2]);
    }

    #[test]
    fn every_style_setting_has_a_set_rule() {
        // `#set group(setting: value)` reaches every style setting, with the
        // value it shows in a style file.
        for g in crate::style::Style::docs() {
            for st in &g.settings {
                let arg = st.key.strip_prefix(&format!("{}.", g.key)).unwrap();
                let value = match &st.default {
                    serde_json::Value::String(v) if crate::rules::MARKUP_SETTINGS.contains(&st.key.as_str()) => format!("[{v}]"),
                    serde_json::Value::String(v) if v.is_empty() => "\"\"".to_string(),
                    serde_json::Value::String(v) if v.contains(char::is_whitespace) || v.contains(['(', '"', ',']) => format!("\"{}\"", v.replace('"', "\\\"")),
                    v => super::style_value_text(v),
                };
                let src = if g.key == "page" && arg == "size" { format!("#set page(paper: \"{value}\")") } else { format!("#set {}({arg}: {value})", g.key) };
                let (doc, d, _) = crate::parser::parse(&format!("{src}\n#part(flute)[ c1 ]"));
                assert!(d.iter().all(|d| !d.is_error()), "{src}: {d:?}");
                assert!(doc.style.iter().any(|e| e.key == st.key), "{src} does not set {}", st.key);
            }
        }
    }

    #[test]
    fn layout_notation_and_engraving() {
        let src = "#set engraving(beams: (thickness: 0.6), mark: (enclosure: circle), text: (font: \"Noto Sans\"))\n#set notation(beams: (auto: false))\n#set layout(page: (paper: \"a5\", margin: 10mm), names: (show: none), bars-per-system: 2)\n#part(flute)[ c1 ]";
        let (doc, d, _) = crate::parser::parse(src);
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let keys: Vec<(&str, String)> = doc.style.iter().map(|e| (e.key.as_str(), e.value.to_string())).collect();
        for k in ["beams.thickness", "marks.rehearsal-enclosure", "text.font", "beams.auto", "page.size", "page.margin-left", "names.show", "layout.bars-per-system"] {
            assert!(keys.iter().any(|(x, _)| *x == k), "no {k} in {keys:?}");
        }
        let e = errors("#set notation(beams: (thickness: 0.6))\n#set layout(page: \"a5\", text: (fill: red))\n#set engraving(info: (title: [x]))\n#part(flute)[ #set notation(beams: (auto: false)) c1 ]");
        for w in ["`beams.thickness` is an engraving setting, not a notation one", "`page` takes its settings as a dictionary", "text settings are engraving settings, not layout ones", "`info` is not a group of engraving settings", "`auto` is a notation setting, which applies to the whole score"] {
            assert!(e.iter().any(|m| m.contains(w)), "no error containing {w:?} in {e:?}");
        }
    }

    /// `instrument` is the header field, styled like the others (issue #43).
    #[test]
    fn the_instrument_field_is_an_element() {
        assert!(errors("#set info(instrument: [Flute])\n#show instrument: set text(style: \"normal\")\n#show instrument: smallcaps\n#part(flute)[ c1 ]").is_empty());
        let e = errors("#set instrument(piccolo)\n#part(flute)[ c1 ]");
        assert!(e.iter().any(|m| m.contains("#instrument-change(piccolo)")), "{e:?}");
        let e = errors("#set instrument(style: \"normal\")\n#part(flute)[ c1 ]");
        assert!(e.iter().any(|m| m.contains("#show instrument: set text(style: \"normal\")")), "{e:?}");
    }

    #[test]
    fn chord_presets_follow_the_order_of_the_rules() {
        let minor = |rules: &str| {
            let out = crate::engrave(&format!("{rules}\n#part(flute)[ c1 ]"), &crate::Options::default()).unwrap();
            assert!(out.diagnostics.is_empty(), "{rules}: {:?}", out.diagnostics);
            out.style.chords.minor
        };
        assert_eq!(minor("#set chords(minor: mi)"), "mi");
        // Within a rule the settings win over the preset, in any order.
        assert_eq!(minor("#set chords(minor: mi, preset: indiana)"), "mi");
        assert_eq!(minor("#set engraving(chords: (minor: mi, preset: indiana))"), "mi");
        // Between rules, the later one wins.
        assert_eq!(minor("#set chords(preset: indiana)\n#set chords(minor: mi)"), "mi");
        assert_eq!(minor("#set chords(minor: mi)\n#set chords(preset: indiana)"), "minus");
        assert_eq!(minor("#set chords(minor: mi)\n#set score(chords: (preset: indiana))"), "minus");
    }

    #[test]
    fn part_labels_in_settings() {
        let check = |rules: &str| crate::check(&format!("{rules}\n#chords[ C s1 ]\n#part(guitar)[ c1 ]\n#part(piano)[ c1 ]"));
        assert!(check("#set chords(system: (@guitar, @piano), part-scores: @piano)").is_empty());
        // An unknown label, where it is written and with the closest one.
        for rules in ["#set chords(system: (@piano, @guitr))", "#set part(chords: (part-scores: (@guitr)))"] {
            let d = check(rules);
            assert_eq!(d.len(), 1, "{rules}: {d:?}");
            assert!(d[0].is_error() && d[0].full_text().contains("no part is labelled `@guitr`"), "{d:?}");
            assert_eq!(d[0].column, rules.find("guitr").unwrap() + 1);
        }
        // Without `@` it is not a label.
        let d = check("#set chords(system: (guitar))");
        assert!(d.len() == 1 && d[0].full_text().contains("part labels such as `(@guitar, @piano)`"), "{d:?}");
    }

    #[test]
    fn settings_of_one_output() {
        use crate::ast::OutputTarget;
        let src = "#set score( // the full score
  transpose: concert, page: (paper: \"a3\", /* , ) */ margin: (x: 10mm)),
  info: (subtitle: [Full (score], tagline: \"a), b\"), engraving: (beams: (thickness: 0.6)), layout: (bars-per-system: 3),
)
#show score: it => { // rules, }
  show names: none; show tempo: set text(weight: \"regular\", fill: red)
  show \"pizz., arco\": smallcaps /* } */
  show mark.where(text: \"B\"): it => [(#it, x)]
  show @oboe: none
  set text(size: 9pt)
  it
}
#show part: set text(fill: blue)
#show part.where(label: \"horn\"): doc => [
  #show mark: upper
  #doc
]
#set part(page: (paper: \"a5\"))
#set part(@horn, info: (subtitle: [Horn in F]))
#set part(@oboe, @horn)
#part(oboe)[ c1 ]
#part(horn)[ c1 ]";
        let (doc, d, _) = crate::parser::parse(src);
        assert!(d.is_empty(), "{d:?}");
        // Nothing reaches the other output.
        assert!(doc.style.is_empty() && doc.rules.is_empty() && doc.header.is_empty() && doc.globals.is_empty() && doc.hidden_parts.is_empty());
        let o = &doc.outputs[0];
        assert_eq!(o.target, OutputTarget::Score);
        assert_eq!(o.header, [("subtitle".to_string(), "Full (score".to_string()), ("tagline".into(), "a), b".into())]);
        assert_eq!(o.globals.len(), 1);
        let keys: Vec<&str> = o.style.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, ["page.size", "page.margin-left", "page.margin-right", "beams.thickness", "layout.bars-per-system"]);
        let o = &doc.outputs[1];
        assert_eq!(o.target, OutputTarget::Score);
        assert_eq!(o.style[0].key, "names.show");
        let rules: Vec<(&str, &str, &str)> = o.rules.iter().map(|r| (r.element.as_str(), r.selector.as_str(), r.body.as_str())).collect();
        assert_eq!(rules, [("tempo", "", "set text(weight: \"regular\", fill: red)"), ("", "\"pizz., arco\"", "smallcaps"), ("mark", "", "it => [(#it, x)]"), ("text", "", "size: 9pt")]);
        assert_eq!(o.hidden_parts[0].0, "oboe");
        assert_eq!((&doc.outputs[2].target, doc.outputs[2].rules.len()), (&OutputTarget::Parts { only: None }, 1));
        assert!(matches!(&doc.outputs[3].target, OutputTarget::Part(h, _) if h == "horn") && doc.outputs[3].rules[0].body == "upper");
        assert_eq!(doc.outputs[4].target, OutputTarget::Parts { only: None });
        assert!(matches!(&doc.outputs[5].target, OutputTarget::Part(h, _) if h == "horn"));
        assert!(matches!(&doc.outputs[6].target, OutputTarget::Parts { only: Some(l) } if l.len() == 2));
        // In a movement, for that movement.
        let (doc, d, _) = crate::parser::parse("#movement(one)[ #set score(mark: (enclosure: circle))\n#part(oboe)[ c1 ] ]");
        assert!(d.is_empty() && doc.outputs.is_empty() && doc.movements[0].doc.outputs.len() == 1, "{d:?}");
    }

    #[test]
    fn settings_of_one_output_errors() {
        for (rule, want) in [
            ("#set score(@oboe, page: (paper: \"a4\"))", "`#set score` takes named settings only"),
            ("#set part(oboe)", "a reference to a part needs `@`"),
            ("#set score(names: none)", "`#show score: it => { show names: none; it }`"),
            ("#set score(paper: \"a4\")", "`#set score(page: (paper: \"a4\"))`"),
            ("#set part(subtitle: [Horn])", "`#set part(info: (subtitle: [Horn]))`"),
            ("#set score(transpose: sounding)", "expected `written` or `concert`"),
            ("#set score(show: (names: none))", "`#set score` holds settings, not show rules"),
            ("#show score: upper", "takes a set rule or a function that applies rules"),
            ("#show score: it => { show names: none }", "does not end with `it`"),
            ("#show score: it => { show names: none; box(it) }", "only rules and then `it`"),
            ("#show score: it => { it; show names: none }", "applies to nothing"),
            ("#show score: it => { set part(page: (paper: \"a4\")); it }", "cannot hold rules for an output"),
            ("#show score.where(label: \"x\"): set text(size: 9pt)", "cannot select this `score`"),
            ("#part(horn)[ #show part: set text(size: 9pt)\n c1 ]", "rules for the part scores cannot be written in music"),
            ("#set score(part: (page: (paper: \"a4\")))", "`#set score` cannot hold `part`"),
            ("#set score(bems: (thickness: 1))", "did you mean `beams`?"),
            ("#set score(beams: (thicknes: 1))", "did you mean `thickness`?"),
            ("#set part(layout: (template: \"parts\"))", "the template cannot be set in"),
            ("#part(horn)[ #set score(page: (paper: \"a4\")) c1 ]", "the settings of the full score cannot be set in music"),
        ] {
            let e = errors(&format!("{rule}\n#part(oboe)[ c1 ]"));
            assert!(e.len() == 1 && e[0].contains(want), "{rule}: {e:?}");
        }
    }

    /// The blocks that `#set score(…)` and `#set part(…)` replace show the
    /// rule to write, and that rule works.
    #[test]
    fn old_output_blocks() {
        for (old, new) in [
            ("#score[ #transpose(concert) #set page(paper: \"a3\") ]", "#set score(transpose: concert, page: (paper: \"a3\"))"),
            ("#parts[ #set page(paper: \"a4\") #show names: none\n #show tempo: set text(fill: red) ]", "#set part(page: (paper: \"a4\")) #show part: it => { show names: none; show tempo: set text(fill: red); it }"),
            ("#parts(@horn)[ #show mark: upper\n ]", "#show part.where(label: \"horn\"): it => { show mark: upper; it }"),
            ("#parts(@horn, @oboe)[ ]", "#set part(@horn, @oboe)"),
        ] {
            let parts = "#part(oboe)[ c1 ]\n#part(horn)[ c1 ]";
            let (_, d, _) = crate::parser::parse(&format!("{old}\n{parts}"));
            assert_eq!(d.len(), 1, "{old}: {d:?}");
            assert_eq!(d[0].code, "E0110");
            assert!(d[0].full_text().contains(new), "{old}: {}", d[0].full_text());
            assert!(errors(&format!("{new}\n{parts}")).is_empty(), "{new}");
        }
        let e = errors("#score[ #include \"a.ras\" ]\n#part(oboe)[ c1 ]");
        assert!(e.len() == 1 && e[0].contains("becomes a file with its own `#set score(…)`"), "{e:?}");
    }

    #[test]
    fn rule_errors() {
        let e = errors("#set title(weight: \"regular\", fill: red)\n#set tempp(weight: bold)\n#set beams(thicknes: 1)\n#show beams: upper\n#part(flute)[ #set mark(enclosure: circle) c1 #show tempo: upper c1 ]\n#set info(titel: \"x\")\n#set instruments(change-text: \"Take {name}\")");
        for w in ["#show title: set text(weight: \"regular\", fill: red)", "there is no element `tempp`", "did you mean `thickness`", "`beams` is not text", "`enclosure` is an engraving setting", "a show rule runs to the end of its line", "`info` has no field `titel`", "this is a rule now: write `#set instrument-change(supplement: [Take], short: true)`"] {
            assert!(e.iter().any(|m| m.contains(w)), "no error containing {w:?} in {e:?}");
        }
    }
}
