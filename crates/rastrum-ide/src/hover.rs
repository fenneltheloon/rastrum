//! Hovers: documentation of what is under the cursor.

use std::ops::Range;

use rastrum_core::analysis::EventInfo;
use rastrum_core::commands;
use rastrum_core::rules;
use rastrum_core::style::Style;

use crate::complete::{SetPath, OUTPUT_SETTINGS};
use crate::syntax;

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'-' || c == b'_'
}

/// The word at `offset` (letters, digits, `-`, `_`).
pub fn word_at(text: &str, offset: usize) -> Range<usize> {
    let b = text.as_bytes();
    let (mut s, mut e) = (offset.min(b.len()), offset.min(b.len()));
    while s > 0 && is_word(b[s - 1]) {
        s -= 1;
    }
    while e < b.len() && is_word(b[e]) {
        e += 1;
    }
    // A name does not end in `-` (`#p-<`).
    while e > s && b[e - 1] == b'-' {
        e -= 1;
    }
    s..e
}

/// Markdown for what is under `offset`, and the range it describes.
/// `events` are the analysis events of this file (see
/// [`rastrum_core::analysis`]), for notes and rests.
pub fn hover(text: &str, offset: usize, events: &[EventInfo]) -> Option<(String, Range<usize>)> {
    if let Some(f) = syntax::fence_around(text, offset).filter(|f| offset <= f.open.end) {
        return Some((crate::complete::TYPST_DOC.to_string(), f.open));
    }
    if syntax::in_trivia(text, offset) {
        return None;
    }
    let w = word_at(text, offset);
    let b = text.as_bytes();
    let word = &text[w.clone()];
    // `#command`
    if w.start > 0 && b[w.start - 1] == b'#' && !word.is_empty() {
        if let Some((c, _)) = commands::lookup(word) {
            return Some((crate::complete::command_doc(c), w.start - 1..w.end));
        }
        if let Some(of) = syntax::preset(text, word) {
            return Some((format!("```rastrum\n#{word}\n```\nA `#{of}` with options of its own, from `#let {word} = {of}.with(…)`.\n\n{}", crate::complete::PRESET_DOC), w.start - 1..w.end));
        }
        if word == "glyph" {
            return Some((crate::complete::GLYPH_DOC.to_string(), w.start - 1..w.end));
        }
        if crate::complete::variables(text).iter().any(|v| v == word) {
            return Some((format!("```rastrum\n#{word}\n```\nVariable: inserts the music of `#let {word} = [ … ]`."), w.start - 1..w.end));
        }
    }
    // A field of `#show element.where(…)`.
    if b.get(w.end) == Some(&b':') {
        if let Some((e, _)) = crate::complete::where_args(text, w.start) {
            if let Some(f) = e.fields().find(|f| f.name == word) {
                return Some((format!("`{}`: {}, e.g. `{}`\n\n{}", f.name, f.kind.describe(), f.example, f.doc), w));
            }
        }
    }
    let cx = syntax::context(text, offset);
    if let Some(node) = &cx.in_args {
        // In the dictionaries of `#set score(page: (paper: …))`.
        if node.name == "set" && node.detail_range != w {
            let from = node.args.as_ref().map_or(w.start, |a| a.start.min(w.start));
            if let Some(at) = SetPath::read(&node.detail, &text[from..w.start]) {
                if b.get(w.end) != Some(&b':') {
                    return None;
                }
                let doc = match at.element() {
                    Some((e, _)) => setting_doc(e, word).or_else(|| element_doc(word)),
                    None => element_doc(word).or_else(|| OUTPUT_SETTINGS.iter().find(|s| s.0 == word).map(|(n, v, d)| format!("`{n}`: {v}\n\n{d}"))),
                };
                return doc.map(|d| (d, w));
            }
        }
        // A setting of `#set element(…)`.
        if node.name == "set" && b.get(w.end) == Some(&b':') {
            if let Some(d) = setting_doc(&node.detail, word) {
                return Some((d, w));
            }
        }
        // The element of `#set element(…)`.
        if (node.name == "set") && node.detail_range == w {
            return element_doc(word).map(|d| (d, w));
        }
        // An instrument id.
        if matches!(node.name.as_str(), "part" | "instrument-change") || word_is_instrument_arg(text, w.start) {
            if let Some(d) = instrument_doc(word) {
                return Some((d, w));
            }
        }
        // A command's named argument.
        if b.get(w.end) == Some(&b':') {
            let of = syntax::preset_of(text, node).or_else(|| syntax::preset(text, &node.name)).unwrap_or(&node.name);
            if let Some((c, _)) = commands::lookup(of) {
                if let Some(p) = c.param(word) {
                    return Some((format!("`{}`: {}\n\n{}", p.name, p.values, p.doc), w));
                }
            }
        }
    }
    // `#set element` / `#show element` before the parenthesis.
    let line_start = text[..w.start].rfind('\n').map_or(0, |i| i + 1);
    let lead = text[line_start..w.start].trim_end();
    if lead.ends_with("#set") || lead.ends_with("#show") {
        return element_doc(word).map(|d| (d, w));
    }
    // A note or rest.
    let ev = events.iter().filter(|e| e.start <= offset && offset < e.end.max(e.start + 1)).min_by_key(|e| e.end - e.start)?;
    Some((event_doc(ev), ev.start..ev.end))
}

fn word_is_instrument_arg(text: &str, start: usize) -> bool {
    text[..start].trim_end().ends_with("instrument:")
}

/// What a note, rest or other event is.
pub fn event_doc(e: &EventInfo) -> String {
    let what = match e.kind {
        "note" if e.pitches.len() > 1 => format!("**{}** chord", e.pitches.join(" ")),
        "note" => format!("**{}**", e.pitches.join(" ")),
        "rest" => "rest".into(),
        "bar-rest" => "full-bar rest".into(),
        "spacer" => "spacer".into(),
        "bar-repeat" => "bar repeat".into(),
        _ => "rhythm slash".into(),
    };
    let mut s = format!("{what} · {}", e.duration_name);
    if !e.written.is_empty() {
        s.push_str(&format!(" · written {}", e.written.join(" ")));
    }
    for h in &e.harmonics {
        s.push_str(&format!("\n\nharmonic: {h}"));
    }
    s.push_str(&format!("\n\nbar {}, beat {} · `@{}`", e.bar, e.beat, e.part));
    if e.staff > 1 || e.voice > 1 {
        s.push_str(&format!(", staff {}, voice {}", e.staff, e.voice));
    }
    if e.movement > 0 {
        s.push_str(&format!(" · movement {}", e.movement));
    }
    s
}

/// Documentation of a style setting of an element or group.
pub fn setting_doc(element: &str, name: &str) -> Option<String> {
    // `#set page` takes some settings by Typst's names.
    let name = match (element, name) {
        ("page", "paper") => "size",
        ("page", "flipped") => "orientation",
        ("page", "numbering") => "page-numbers",
        _ => name,
    };
    let group = rules::element(element).and_then(|e| e.group).unwrap_or(rules::group_named(element));
    let key = rules::element(element).and_then(|e| e.style_key(name)).unwrap_or_else(|| format!("{group}.{name}"));
    for g in Style::docs() {
        if let Some(s) = g.settings.iter().find(|s| s.key == key) {
            return Some(format!("`{}`: {} = `{}`\n\n{}\n\n*{}* setting", s.key, s.ty, s.default, s.doc, s.category.name()));
        }
    }
    if rules::TEXT_ARGS.contains(&name) {
        return Some(format!("`{name}`: an argument of Typst's `text()` function."));
    }
    None
}

/// Documentation of a rule's element or style group.
pub fn element_doc(name: &str) -> Option<String> {
    match name {
        "score" => return Some("**score**: settings for the full score only\n\nEach element's settings go in a dictionary: `#set score(transpose: concert, page: (paper: \"a3\"))`. Show rules: `#show score: it => { show names: none; it }`.".into()),
        "part" => return Some("**part**: settings for the part scores only\n\nOf every part, `#set part(page: (paper: \"a4\"))`, or of one, `#set part(@horn, info: (subtitle: [Horn in F]))`. Naming several, `#set part(@oboe, @horn)`, also limits which parts get a part score. Show rules: `#show part: …`, or `#show part.where(label: \"horn\"): …` for one.".into()),
        "lead-sheet" => return Some("**lead-sheet**: settings for the lead sheet only\n\nWhat `template: \"lead-sheet\"` engraves follows them: `#set lead-sheet(layout: (melody: @voice), info: (subtitle: [Lead sheet]))`. Show rules: `#show lead-sheet: it => { show fingering: none; it }`.".into()),
        _ => {}
    }
    if let Some(e) = rules::element(name) {
        let mut s = format!("**{}** element\n\n{}", e.name, e.doc);
        if !e.defaults.is_empty() {
            s.push_str(&format!("\n\nBy default: `#show {}: set text({})`", e.name, e.defaults));
        }
        let fields: Vec<String> = e.fields().map(|f| format!("`{}`", f.name)).collect();
        if !fields.is_empty() {
            s.push_str(&format!("\n\nFields for `#show {}.where(…)`: {}", e.name, fields.join(", ")));
        }
        return Some(s);
    }
    Style::docs().into_iter().find(|g| g.key == rules::group_named(name)).map(|g| format!("**{}** style group: {}\n\n{}\n\n`rastrum style {}` lists its settings.", g.key, g.title, g.doc, g.key))
}

/// Documentation of an instrument id (`violin1` is `violin`).
pub fn instrument_doc(word: &str) -> Option<String> {
    let id = rastrum_core::instruments::instrument_of_handle(word);
    let i = rastrum_core::instruments::lookup(id)?;
    let clefs: Vec<String> = i.clefs.iter().map(|c| format!("`{}`", c.name())).collect();
    let mut s = format!("**{}** (`{}`)\n\nclef: {} · {}", i.name, i.id, clefs.join(" + "), i.tradition);
    let others: Vec<String> = i.other_clefs().iter().map(|c| format!("`{}`", c.name())).collect();
    if !others.is_empty() {
        s.push_str(&format!("\n\nalso reads: {}", others.join(", ")));
    }
    if !i.octave_lines().is_empty() {
        s.push_str(&format!("\n\noctave lines: {}", i.octave_lines()));
    }
    if i.transposing() {
        s.push_str(" · transposing");
    }
    let tunings = rastrum_core::fretted::preset_names(i.id);
    if !tunings.is_empty() {
        s.push_str(&format!("\n\ntunings: {}", tunings.join(", ")));
    }
    if !i.aliases.is_empty() {
        s.push_str(&format!("\n\nalso: {}", i.aliases.join(", ")));
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(src: &str) -> Option<String> {
        let o = src.find('|').unwrap();
        let t = src.replacen('|', "", 1);
        let a = rastrum_core::analysis::analyze(&t, &rastrum_core::source::no_loader, &rastrum_core::Options::default());
        hover(&t, o, &a.events).map(|h| h.0)
    }

    #[test]
    fn hovers() {
        assert!(instrument_doc("double-bass").unwrap().contains("tunings: standard, solo, c-extension"));
        assert!(at("#part(flute)[ c4 #ferm|ata ]").unwrap().contains("#fermata"));
        assert!(at("```ty|pst x```\n#part(flute)[ c1 ]").unwrap().contains("Performance notes"));
        assert_eq!(at("```typst #ke|y```\n#part(flute)[ c1 ]"), None);
        assert!(at("#part(flute)[ c4 #prall(sca|le: 1.1) ]").unwrap().contains("Size relative"));
        assert!(at("#part(flute)[ c4 #pra|ll ]").unwrap().contains("As every object: `dx`"));
        assert!(at("#set beams(thick|ness: 0.6)").unwrap().contains("beams.thickness"));
        assert!(at("#set note(st|em: up)").unwrap().contains("notes.stem"));
        assert!(at("#set no|te(stem: up)").unwrap().contains("Notes"));
        assert!(at("#part(flute)[ #note(st|em: up)[c4] ]").unwrap().contains("Stem direction"));
        assert!(at("#part(vio|lin1)[ c1 ]").unwrap().contains("Violin"));
        assert!(at("#part(flute)[ r1 #instrument-ch|ange(piccolo) c1 ]").unwrap().contains("#instrument-change"));
        assert!(at("#part(flute)[ r1 #instrument-change(pic|colo) c1 ]").unwrap().contains("**Piccolo**"));
        assert!(at("#show instr|ument: upper").unwrap().contains("header field"));
        let n = at("#key(d, major)\n#part(flute)[ c'4 f|4 ]").unwrap();
        assert!(n.contains("F♯") && n.contains("bar 1, beat 2"), "{n}");
        assert!(at("#show lyrics.where(ver|se: 2): upper").unwrap().contains("counted from 1"));
        assert!(at("#show lyr|ics.where(verse: 2): upper").unwrap().contains("`verse`, `text`"));
        assert!(at("#set sco|re(page: (paper: \"a3\"))").unwrap().contains("full score only"));
        assert!(at("#set score(page: (pa|per: \"a3\"))").unwrap().contains("page.size"));
        assert!(at("#set score(trans|pose: concert)").unwrap().contains("concert pitch"));
        assert!(at("#set part(@horn, be|ams: (thickness: 1))\n#part(horn)[ c1 ]").unwrap().contains("style group"));
        assert!(at("#set layout(page: (pa|per: \"a3\"))").unwrap().contains("page.size"));
        assert!(at("#set be|ams(thickness: 0.6)").unwrap().contains("style group"));
    }
}
