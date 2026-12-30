//! The list of completions that an editor without a list of its own shows
//! (the desktop editor, the web playground), and inserting one.

use std::ops::Range;

use crate::{Completion, CompletionKind};

/// The open list.
#[derive(Clone, Debug)]
pub struct List {
    pub items: Vec<Completion>,
    pub chosen: usize,
}

/// The completions at `at` that fit what is typed there, best first.
/// `parts` are the labels of the whole project's parts.
pub fn list(text: &str, at: usize, parts: &[String]) -> Option<List> {
    let mut items = crate::complete(text, at);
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

/// The list to show after typing `typed` (`None`: after deleting) with the
/// cursor at `at`, if any. `was_open`: it showed before.
pub fn suggest(text: &str, at: usize, typed: Option<&str>, was_open: bool, parts: &[String]) -> Option<List> {
    let word = text[..at].trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    // While music is typed the list stays away: `c` is a note.
    let named = word.ends_with(['#', '@']) && (word.len() < at || matches!(typed, Some("#" | "@")));
    let wanted = match typed {
        Some(t) if t.chars().all(|c| c.is_ascii_alphanumeric() || "#@-_(".contains(c)) => named || crate::syntax::context(text, at).in_args.is_some(),
        Some(_) => false,
        None => was_open && named,
    };
    if !wanted || crate::syntax::in_trivia(text, at) {
        return None;
    }
    list(text, at, parts)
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
        for t in crate::templates::TEMPLATES {
            assert_eq!(expand(t.snippet).0, crate::templates::expand(t.snippet));
        }
    }

    #[test]
    fn stays_away_while_music_is_typed() {
        let open = |text: &str, typed| suggest(text, text.len(), typed, false, &[]).is_some();
        assert!(open("#part(flute)[ c4 #st", Some("t")));
        assert!(open("#part(", Some("(")));
        assert!(!open("#part(flute)[ c", Some("c")));
        assert!(!open("#part(flute)[ c4 #st", None));
        assert!(!open("// #st", Some("t")));
    }

    #[test]
    fn lists_what_fits_first() {
        let text = "#part(flute)[ c4 #stac ]";
        let l = list(text, text.find("#stac").unwrap() + 5, &[]).unwrap();
        assert!(l.items[0].label.contains("stac"), "{:?}", l.items[0]);
        // Of those that start alike, what scores use most.
        let l = list("#part(flute)[ c4 #m ]", 19, &[]).unwrap();
        assert_eq!(l.items.iter().map(|i| i.label.as_str()).take(3).collect::<Vec<_>>(), ["#markup", "#mark", "#marcato"]);
        let l = list("#part(flute)[ c4 #ff ]", 20, &[]).unwrap();
        assert_eq!(l.items[0].label, "#ff");
        let text = "#cue(@fl";
        let l = list(text, text.len(), &["flute2".into(), "oboe".into()]).unwrap();
        assert!(l.items.iter().any(|i| i.label == "flute2") && !l.items.iter().any(|i| i.label == "oboe"));
    }
}
