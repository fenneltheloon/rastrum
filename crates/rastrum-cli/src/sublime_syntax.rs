//! `typst/rastrum/rastrum.sublime-syntax`, the grammar Typst highlights
//! Rastrum code with (`#set raw(syntaxes: …)`), is generated from the
//! editors' TextMate grammar (`editors/vscode/syntaxes/rastrum.tmLanguage.json`)
//! so the two never disagree. Refresh it with
//! `RASTRUM_UPDATE_DOCS=1 cargo test -p rastrum-cli`.

use serde_json::Value;

/// A YAML single-quoted string of a pattern.
fn q(s: &str) -> String {
    format!("'{}'", fixed_lookbehinds(s).replace('\'', "''"))
}

/// The index just past the group that opens at `open` (a `(`), skipping
/// escapes and character classes.
fn group_end(p: &[char], open: usize) -> usize {
    let (mut depth, mut i, mut class) = (0, open, false);
    while i < p.len() {
        match p[i] {
            '\\' => i += 1,
            '[' if !class => class = true,
            ']' if class => class = false,
            '(' if !class => depth += 1,
            ')' if !class => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    p.len()
}

/// The alternatives of a pattern at its top level.
fn alternatives(p: &[char]) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut i = 0;
    while i < p.len() {
        match p[i] {
            '\\' => {
                out.last_mut().unwrap().extend(&p[i..(i + 2).min(p.len())]);
                i += 2;
                continue;
            }
            '(' | '[' => {
                let end = if p[i] == '(' { group_end(p, i) } else { (i + 1..p.len()).find(|&j| p[j] == ']' && p[j - 1] != '\\' && j > i + 1).map_or(p.len(), |j| j + 1) };
                out.last_mut().unwrap().extend(&p[i..end]);
                i = end;
                continue;
            }
            '|' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
        i += 1;
    }
    out
}

/// Typst's highlighter (syntect with fancy-regex) only takes look-behinds of
/// one length, where TextMate's Oniguruma takes alternatives of different
/// lengths: `(?<=#(?:part|movement)\()` becomes
/// `(?:(?<=#part\()|(?<=#movement\())`, and `(?<=^|[\s(])` `(?:^|(?<=[\s(]))`.
fn fixed_lookbehinds(pat: &str) -> String {
    let p: Vec<char> = pat.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < p.len() {
        if p[i] == '\\' {
            out.extend(&p[i..(i + 2).min(p.len())]);
            i += 2;
            continue;
        }
        if p[i..].starts_with(&['(', '?', '<', '=']) {
            let end = group_end(&p, i);
            let body: Vec<char> = p[i + 4..end - 1].to_vec();
            let mut alts = alternatives(&body);
            // One inner group of alternatives: spread it over the whole.
            if alts.len() == 1 {
                if let Some(g) = (0..body.len()).find(|&j| body[j..].starts_with(&['(', '?', ':']) && (j == 0 || body[j - 1] != '\\')) {
                    let ge = group_end(&body, g);
                    let inner = alternatives(&body[g + 3..ge - 1]);
                    if inner.len() > 1 {
                        let (pre, post): (String, String) = (body[..g].iter().collect(), body[ge..].iter().collect());
                        alts = inner.iter().map(|a| format!("{pre}{a}{post}")).collect();
                    }
                }
            }
            if alts.len() == 1 {
                out.extend(&p[i..end]);
            } else {
                let parts: Vec<String> = alts.iter().map(|a| if a == "^" { "^".to_string() } else { format!("(?<={a})") }).collect();
                out.push_str(&format!("(?:{})", parts.join("|")));
            }
            i = end;
            continue;
        }
        out.push(p[i]);
        i += 1;
    }
    out
}

#[test]
fn look_behinds_of_one_length() {
    assert_eq!(fixed_lookbehinds(r"(?<=#(?:part|movement)\()([a-z]+)"), r"(?:(?<=#part\()|(?<=#movement\())([a-z]+)");
    assert_eq!(fixed_lookbehinds(r"(?<=^|[\s(\[])x"), r"(?:^|(?<=[\s(\[]))x");
    assert_eq!(fixed_lookbehinds(r"(?<=\])"), r"(?<=\])");
}

fn captures(out: &mut String, ind: &str, key: &str, caps: Option<&Value>) {
    let Some(Value::Object(caps)) = caps else { return };
    let mut named: Vec<(u32, &str)> = caps.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.get("name")?.as_str()?))).collect();
    if named.is_empty() {
        return;
    }
    named.sort();
    out.push_str(&format!("{ind}{key}:\n"));
    for (n, scope) in named {
        out.push_str(&format!("{ind}  {n}: {scope}\n"));
    }
}

/// One TextMate rule as a Sublime context entry, `ind` deep.
fn rule(out: &mut String, ind: &str, r: &Value) {
    if let Some(inc) = r.get("include").and_then(Value::as_str) {
        // Another language's grammar, which Typst has no way to give this one.
        if !inc.starts_with(['#', '$']) {
            return;
        }
        let target = if inc == "$self" { "main" } else { inc.trim_start_matches('#') };
        out.push_str(&format!("{ind}- include: {target}\n"));
        return;
    }
    let name = r.get("name").and_then(Value::as_str);
    if let Some(m) = r.get("match").and_then(Value::as_str) {
        out.push_str(&format!("{ind}- match: {}\n", q(m)));
        if let Some(n) = name {
            out.push_str(&format!("{ind}  scope: {n}\n"));
        }
        captures(out, &format!("{ind}  "), "captures", r.get("captures"));
        return;
    }
    let begin = r["begin"].as_str().expect("a rule has match, begin or include");
    out.push_str(&format!("{ind}- match: {}\n", q(begin)));
    captures(out, &format!("{ind}  "), "captures", r.get("beginCaptures").or(r.get("captures")));
    out.push_str(&format!("{ind}  push:\n"));
    let inner = format!("{ind}    ");
    if let Some(n) = name {
        out.push_str(&format!("{inner}- meta_scope: {n}\n"));
    }
    if let Some(c) = r.get("contentName").and_then(Value::as_str) {
        out.push_str(&format!("{inner}- meta_content_scope: {c}\n"));
    }
    // TextMate tries the end pattern first.
    out.push_str(&format!("{inner}- match: {}\n", q(r["end"].as_str().expect("begin without end"))));
    captures(out, &format!("{inner}  "), "captures", r.get("endCaptures").or(r.get("captures")));
    out.push_str(&format!("{inner}  pop: true\n"));
    for p in r.get("patterns").and_then(Value::as_array).into_iter().flatten() {
        rule(out, &inner, p);
    }
}

pub fn generate(tm: &str) -> String {
    let g: Value = serde_json::from_str(tm).expect("the TextMate grammar is JSON");
    let mut out = String::from(
        "%YAML 1.2\n---\n# Generated from editors/vscode/syntaxes/rastrum.tmLanguage.json by the\n# rastrum-cli tests: edit that grammar, then run\n# `RASTRUM_UPDATE_DOCS=1 cargo test -p rastrum-cli`.\n",
    );
    out.push_str(&format!("name: {}\nfile_extensions: [ras, rastrum]\nscope: {}\ncontexts:\n  main:\n", g["name"].as_str().unwrap(), g["scopeName"].as_str().unwrap()));
    for r in g["patterns"].as_array().unwrap() {
        rule(&mut out, "    ", r);
    }
    for (key, r) in g.get("repository").and_then(Value::as_object).into_iter().flatten() {
        out.push_str(&format!("  {key}:\n"));
        match r.get("patterns") {
            Some(Value::Array(ps)) if r.get("begin").is_none() => ps.iter().for_each(|p| rule(&mut out, "    ", p)),
            _ => rule(&mut out, "    ", r),
        }
    }
    out
}

#[test]
fn the_typst_grammar_is_current() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = generate(&std::fs::read_to_string(root.join("editors/vscode/syntaxes/rastrum.tmLanguage.json")).unwrap());
    let path = root.join("typst/rastrum/rastrum.sublime-syntax");
    if std::env::var_os("RASTRUM_UPDATE_DOCS").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let shown = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(shown == text, "{} is out of date: run `RASTRUM_UPDATE_DOCS=1 cargo test -p rastrum-cli` to update it", path.display());
}
