//! The list of completions, and inserting one: the completions themselves
//! are `rastrum_ide`'s, as in the language server.

use std::ops::Range;

use rastrum_ide::{Completion, CompletionKind};

/// The open list.
#[derive(Clone, Debug)]
pub struct List {
    pub items: Vec<Completion>,
    pub chosen: usize,
}

/// The completions at `at` that fit what is typed there, best first.
/// `parts` are the labels of the whole project's parts.
pub fn list(text: &str, at: usize, parts: &[String]) -> Option<List> {
    let mut items = rastrum_ide::complete(text, at);
    let word = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let start = at - text[..at].chars().rev().take_while(|c| word(*c)).count();
    if text[..start].ends_with('@') {
        for p in parts {
            if !items.iter().any(|i| i.label == *p) {
                items.push(Completion { label: p.clone(), kind: CompletionKind::Label, detail: "part".into(), doc: String::new(), insert: p.clone(), snippet: false, replace: start..at, filter: None });
            }
        }
    }
    let rank = |c: &Completion| -> Option<u8> {
        let typed = text.get(c.replace.start..at)?.trim_start_matches(['#', '@']).to_lowercase();
        let name = c.filter.as_ref().unwrap_or(&c.label).trim_start_matches(['#', '@']).to_lowercase();
        if name == typed {
            // First, so that Enter does not turn `#ff` into `#fff`.
            return Some(0);
        }
        if name.starts_with(&typed) {
            Some(1)
        } else if typed.len() > 1 && name.contains(&typed) {
            Some(2)
        } else {
            None
        }
    };
    let mut ranked: Vec<(u8, Completion)> = items.into_iter().filter_map(|c| Some((rank(&c)?, c))).collect();
    ranked.sort_by_key(|(r, _)| *r);
    // Nothing is left to complete, unless it brings more with it.
    if let [(0, only)] = &ranked[..] {
        if !only.snippet && text[only.replace.start..at] == only.insert {
            return None;
        }
    }
    let items: Vec<Completion> = ranked.into_iter().map(|(_, c)| c).take(200).collect();
    (!items.is_empty()).then_some(List { items, chosen: 0 })
}

/// A snippet as plain text, and its placeholders in the order Tab visits
/// them: `$0` comes last.
pub fn expand(snippet: &str) -> (String, Vec<Range<usize>>) {
    let mut out = String::new();
    let mut stops: Vec<(usize, Range<usize>)> = vec![];
    let mut rest = snippet;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let (inner, after) = match rest.strip_prefix('{') {
            Some(r) => {
                let end = r.find('}').unwrap_or(r.len());
                (&r[..end], r.get(end + 1..).unwrap_or(""))
            }
            None => rest.split_at(rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len())),
        };
        let (n, default) = inner.split_once(':').unwrap_or((inner, ""));
        let start = out.len();
        out.push_str(default);
        if let Ok(n) = n.parse::<usize>() {
            // A number that comes again is the same thing.
            if !stops.iter().any(|(m, _)| *m == n) {
                stops.push((n, start..out.len()));
            }
        }
        rest = after;
    }
    out.push_str(rest);
    stops.sort_by_key(|(n, _)| if *n == 0 { usize::MAX } else { *n });
    (out, stops.into_iter().map(|(_, r)| r).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippets_have_stops_in_order() {
        let (text, stops) = expand("#part(${1:flute})[ ${0:c4} ] ${2:x}$1");
        assert_eq!(text, "#part(flute)[ c4 ] x");
        assert_eq!(stops.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(), ["flute", "x", "c4"]);
        for t in rastrum_ide::templates::TEMPLATES {
            assert_eq!(expand(t.snippet).0, rastrum_ide::templates::expand(t.snippet));
        }
    }

    #[test]
    fn lists_what_fits_first() {
        let text = "#part(flute)[ c4 #stac ]";
        let l = list(text, text.find("#stac").unwrap() + 5, &[]).unwrap();
        assert!(l.items[0].label.contains("stac"), "{:?}", l.items[0]);
        let l = list("#part(flute)[ c4 #ff ]", 20, &[]).unwrap();
        assert_eq!(l.items[0].label, "#ff");
        let text = "#cue(@fl";
        let l = list(text, text.len(), &["flute2".into(), "oboe".into()]).unwrap();
        assert!(l.items.iter().any(|i| i.label == "flute2") && !l.items.iter().any(|i| i.label == "oboe"));
    }
}
