//! Works in several movements.
//!
//! Each `#movement[ … ]` block is engraved on its own, as if it were a score of
//! its own: the work's header fields, top-level commands, style and output
//! blocks, then the movement's. The movements' systems are then put one after
//! another, and [`MovementOut`] entries tell the host where each movement
//! starts, what its heading says and whether it is tacet. Parts keep their
//! labels across movements, so a part score runs through every movement.

use std::collections::BTreeMap;

use crate::ast::{self, Command, Document, Item, PartDef, StaffDef};
use crate::model;
use crate::measure::{Estimated, Extent, Setting};
use crate::render::{LineFx, MovementOut, Output, PageOut};
use crate::source::Sources;
use crate::style::Style;
use crate::tweak::Tweak;
use crate::codes::*;
use crate::diagnostic::Builder;
use crate::{instruments, Diagnostic, Options};

/// The players of a work with movements, in score order, with their names:
/// every label in order of first appearance, each movement's parts giving its
/// players. A player who first appears in a later movement goes after the part
/// written before it in that movement. Names come from the first movement that
/// gives them.
pub fn roster(doc: &Document) -> Vec<PartDef> {
    let mut r: Vec<PartDef> = vec![];
    for m in &doc.movements {
        let parts = &m.doc.parts;
        for (k, p) in parts.iter().enumerate() {
            if r.iter().any(|x| x.handle == p.handle) {
                continue;
            }
            let pos_of = |h: &str| r.iter().position(|x| x.handle == h);
            let pos = (0..k)
                .rev()
                .find_map(|j| pos_of(&parts[j].handle).map(|i| i + 1))
                .or_else(|| (k + 1..parts.len()).find_map(|j| pos_of(&parts[j].handle)))
                .unwrap_or(r.len());
            r.insert(pos, PartDef { staves: vec![], ..p.clone() });
        }
    }
    for p in &mut r {
        let parts = || doc.movements.iter().flat_map(|m| &m.doc.parts).filter(|x| x.handle == p.handle);
        if p.name.is_none() {
            p.name = parts().find_map(|x| x.name.clone());
        }
        if p.short_name.is_none() {
            p.short_name = parts().find_map(|x| x.short_name.clone());
        }
        // The starting instrument, from the first movement that names one.
        if p.instrument_span.is_none() {
            if let Some(x) = parts().find(|x| x.instrument_span.is_some()) {
                p.instrument = x.instrument.clone();
                p.instrument_span = x.instrument_span;
            }
        }
    }
    r
}

/// A player's display name, for the tacet list.
fn player_name(p: &PartDef) -> String {
    match &p.name {
        Some(n) if !n.is_empty() => n.clone(),
        _ => instruments::lookup(&p.instrument).map(|i| i.name.to_string()).unwrap_or_else(|| model::title_case(&p.instrument)),
    }
}

/// `I`, `II`, … `XIV`.
pub fn roman(mut n: usize) -> String {
    let table = [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];
    let mut s = String::new();
    for (v, r) in table {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

/// The heading of movement `n` (from 1): `II. Adagio`.
pub fn heading(n: usize, title: Option<&str>, numbers: &str) -> String {
    let num = match numbers {
        "none" => String::new(),
        "arabic" => format!("{n}."),
        _ => format!("{}.", roman(n)),
    };
    match title {
        Some(t) if !t.is_empty() && !num.is_empty() => format!("{num} {t}"),
        Some(t) if !t.is_empty() => t.to_string(),
        _ => num,
    }
}

/// Indices of the movements to engrave: every one, or those `opts.movements`
/// names by handle or number.
fn select(doc: &Document, opts: &Options, diags: &mut Vec<Diagnostic>, sources: &Sources) -> Option<Vec<usize>> {
    let n = doc.movements.len();
    let Some(sel) = &opts.movements else { return Some((0..n).collect()) };
    let mut out = vec![];
    for s in sel {
        let i = match s.trim().parse::<usize>() {
            Ok(k) if k >= 1 && k <= n => Some(k - 1),
            _ => doc.movements.iter().position(|m| m.handle.as_ref().is_some_and(|(h, _)| h == s.trim())),
        };
        match i {
            Some(i) => out.push(i),
            None => {
                let handles: Vec<String> = doc.movements.iter().enumerate().map(|(i, m)| m.handle.as_ref().map_or((i + 1).to_string(), |(h, _)| format!("{h} ({})", i + 1))).collect();
                Builder::push(diags, sources, Diagnostic::error(sources, ast::Span::default(), format!("no movement `{s}`"))).code(E0109).note(format!("the movements are {}", handles.join(", ")));
                return None;
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    Some(out)
}

/// The document one movement is engraved from.
fn movement_doc(work: &Document, mi: usize, roster: &[PartDef], sources: &Sources, diags: &mut Vec<Diagnostic>) -> Document {
    let m = &work.movements[mi];
    let mut d = Document { header: work.header.clone(), ..Default::default() };
    d.globals = work.globals.iter().chain(&m.doc.globals).cloned().collect();
    d.global_music = m.doc.global_music.clone();
    d.system_chords = m.doc.system_chords.clone();
    d.system_numerals = m.doc.system_numerals.clone();
    d.system_figures = m.doc.system_figures.clone();
    d.style = work.style.clone();
    d.rules = work.rules.iter().chain(&m.doc.rules).cloned().collect();
    d.scopes = work.scopes.clone();
    d.hidden_parts = work.hidden_parts.iter().chain(&m.doc.hidden_parts).cloned().collect();
    for e in &m.doc.style {
        if e.key.starts_with("page.") || e.key == "page" {
            Builder::push(diags, sources, Diagnostic::warning(sources, e.span, format!("`{}` is ignored inside a movement", e.key)))
                .code(W0006)
                .note("it applies to the whole work")
                .help("set it at the top level, or in `#set score(…)` / `#set part(…)`");
        } else {
            d.style.push(e.clone());
        }
    }
    let order = |h: &str| roster.iter().position(|p| p.handle == h).unwrap_or(usize::MAX);
    let mut parts = m.doc.parts.clone();
    parts.sort_by_key(|p| order(&p.handle));
    for p in parts.iter_mut() {
        if p.instrument_span.is_none() {
            if let Some(r) = roster.iter().find(|r| r.handle == p.handle) {
                p.instrument = r.instrument.clone();
                p.instrument_span = r.instrument_span;
            }
        }
        if p.name.is_none() && p.short_name.is_none() {
            if let Some(r) = roster.iter().find(|r| r.handle == p.handle) {
                p.name = r.name.clone();
                p.short_name = r.short_name.clone();
            }
        }
    }
    d.parts = parts;
    d.outputs = work.outputs.iter().chain(&m.doc.outputs).cloned().collect();
    d
}

/// The text of an `#attacca` in the movement's music, if any, and how it is
/// adjusted.
fn attacca(d: &Document) -> Option<(Option<String>, Tweak)> {
    fn scan(items: &[Item]) -> Option<(Option<String>, Tweak)> {
        items.iter().enumerate().find_map(|(n, i)| match i {
            Item::Cmd { cmd: Command::Attacca(t), .. } => {
                let tweak = match n.checked_sub(1).map(|n| &items[n]) {
                    Some(Item::Cmd { cmd: Command::TweakNext(t), .. }) => (**t).clone(),
                    _ => Tweak::default(),
                };
                Some((t.clone(), tweak))
            }
            Item::Tuplet { items, .. } | Item::Grace { items, .. } | Item::Only { items, .. } | Item::Cue { items, .. } | Item::Cadenza { items, .. } => scan(items),
            _ => None,
        })
    }
    d.parts.iter().flat_map(|p| &p.staves).flat_map(|s| &s.voices).find_map(|v| scan(v))
}

/// Cues of a movement's parts that name a player who does not play in it.
fn cue_errors(d: &Document, roster: &[PartDef], number: usize, title: Option<&str>, sources: &Sources, diags: &mut Vec<Diagnostic>) -> bool {
    fn cues<'a>(items: &'a [Item], out: &mut Vec<&'a ast::CueSpec>) {
        for i in items {
            match i {
                Item::Cue { cue, items, .. } => {
                    out.push(cue);
                    cues(items, out);
                }
                Item::Tuplet { items, .. } | Item::Grace { items, .. } | Item::Only { items, .. } | Item::Cadenza { items, .. } => cues(items, out),
                _ => {}
            }
        }
    }
    let mut all = vec![];
    for v in d.parts.iter().flat_map(|p| &p.staves).flat_map(|s| &s.voices) {
        cues(v, &mut all);
    }
    let mut any = false;
    for c in all {
        if roster.iter().any(|p| p.handle == c.part) && !d.parts.iter().any(|p| p.handle == c.part) {
            let name = title.map(|t| format!(" (\"{t}\")")).unwrap_or_default();
            Builder::push(diags, sources, Diagnostic::error(sources, c.part_span, format!("`@{}` does not play in movement {number}{name}", c.part))).code(E0111).label("nothing to cue");
            any = true;
        }
    }
    any
}

/// True if a `--only` selection names this part.
fn selected(sel: &Option<Vec<String>>, p: &PartDef) -> bool {
    sel.as_ref().map_or(true, |sel| sel.iter().any(|s| s == &p.handle || s.eq_ignore_ascii_case(&p.instrument) || p.name.as_deref() == Some(s.as_str())))
}

/// One movement, built.
struct Built {
    index: usize,
    opts: Options,
    style: Style,
    /// `None`: the player is tacet in it (part scores).
    score: Option<crate::model::Built>,
    attacca: Option<(String, Option<LineFx>)>,
    tacet_list: Option<String>,
    /// The rules its texts start with (see [`crate::base_rules`]).
    rules: Vec<crate::rules::RuleOut>,
    /// The movement's document, to build it again with long bars divided.
    doc: Option<Document>,
    handle: Option<String>,
    title: Option<String>,
    header: Vec<(String, String)>,
}

impl Built {
    /// Build its score again with other options.
    fn build(&self, sources: &Sources, opts: &Options) -> model::Built {
        model::build(sources, self.doc.as_ref().expect("a movement with music has its document"), opts, &self.style, &mut vec![])
    }
}

/// Build every selected movement's score. Errors go to `diags`.
fn build_all(doc: &Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Option<(Vec<Built>, Vec<PartDef>)> {
    let roster = roster(doc);
    let labels: Vec<String> = roster.iter().map(|p| p.handle.clone()).collect();
    crate::check_outputs(doc, sources, diags);
    if let Some(h) = &opts.part {
        if !labels.contains(h) {
            Builder::push(diags, sources, Diagnostic::error(sources, ast::Span::default(), format!("no part is labelled `@{h}`"))).code(E0108).note(format!("the parts are: {}", labels.join(", ")));
            return None;
        }
    }
    // The player whose part score is being engraved (`None`: every part).
    let players: Option<Vec<String>> = opts.part.as_ref().map(|h| vec![h.clone()]);
    let indices = select(doc, opts, diags, sources)?;
    let full = !opts.is_part_score();
    let mut out = vec![];
    let (mut last_bar, mut marks) = (0i32, 0usize);
    for mi in indices {
        let mut d = movement_doc(doc, mi, &roster, sources, diags);
        let m = &doc.movements[mi];
        let (handle, title, header) = (m.handle.as_ref().map(|h| h.0.clone()), m.title.clone(), m.doc.header.clone());
        if full && opts.parts.is_some() && !d.parts.iter().any(|p| selected(&opts.parts, p)) {
            continue;
        }
        if cue_errors(&d, &roster, mi + 1, doc.movements[mi].title.as_deref(), sources, diags) {
            continue;
        }
        // Parts hidden from this output by `#show @label: none`.
        let hidden = crate::for_output(&d, sources, opts, &mut vec![]).map(|(_, o)| o.hidden).unwrap_or_default();
        let all_hidden = d.parts.iter().all(|p| hidden.contains(&p.handle));
        if full && all_hidden {
            continue;
        }
        // A file of a few players' parts: a movement where only hidden parts
        // play is tacet for every shown player.
        let players: Option<Vec<String>> = match &players {
            None if all_hidden => Some(roster.iter().filter(|p| !hidden.contains(&p.handle)).map(|p| p.handle.clone()).collect()),
            p => p.clone(),
        };
        let plays = !all_hidden && players.as_ref().map_or(true, |pl| d.parts.iter().any(|p| pl.contains(&p.handle)));
        let attacca_text = attacca(&d);
        if !plays {
            // Tacet: only the style matters, for the tacet line.
            let mut dd = d.clone();
            dd.parts = roster.iter().filter(|p| players.as_ref().is_some_and(|pl| pl.contains(&p.handle))).cloned().collect();
            let (dd, oo) = crate::for_output(&dd, sources, opts, diags)?;
            let style = crate::resolve_style(&dd, sources, &oo, &mut vec![]);
            let rules = crate::base_rules(&dd);
            out.push(Built { index: mi, opts: oo, style, score: None, attacca: None, tacet_list: None, rules, doc: None, handle, title, header });
            continue;
        }
        let tacet_players: Vec<PartDef> = roster.iter().filter(|r| !d.parts.iter().any(|p| p.handle == r.handle) && selected(&opts.parts, r) && !hidden.contains(&r.handle)).cloned().collect();
        let (mut dd, mut oo) = crate::for_output(&d, sources, opts, diags)?;
        let mut style = crate::resolve_style(&dd, sources, &oo, diags);
        if style.bar_numbers.restart == "never" {
            oo.first_bar = last_bar;
        }
        if style.marks.rehearsal_restart == "never" {
            oo.first_mark = marks;
        }
        if full {
            match style.movements.first_system.as_str() {
                "sounding" => {
                    style.staves.hide_empty = true;
                    style.staves.hide_empty_first_system = true;
                }
                "all" if !tacet_players.is_empty() => {
                    // Staves for the tacet players, as long as the movement.
                    let probe = model::build(sources, &dd, &oo, &style, &mut vec![]);
                    let count = probe.measures.last().map_or(1, |m| {
                        let end = m.start + m.len;
                        ((end.n * 128) / end.d.max(1)).max(1) as u32
                    });
                    for t in &tacet_players {
                        let span = t.span;
                        let skip = Item::Skip { dur: Some(ast::Duration { log: 8, dots: 0 }), count, span };
                        dd.parts.push(PartDef { staves: vec![StaffDef { voices: vec![vec![skip]], lyrics: vec![], span }], ..t.clone() });
                        oo.tacet_staves.push(t.handle.clone());
                    }
                    let order = |h: &str| roster.iter().position(|p| p.handle == h).unwrap_or(usize::MAX);
                    dd.parts.sort_by_key(|p| order(&p.handle));
                    d.parts = dd.parts.clone();
                }
                _ => {}
            }
        }
        let score = model::build(sources, &dd, &oo, &style, diags);
        crate::check_long_system(&dd, &score, &style, sources, &oo, diags);
        if let Some(m) = score.measures.last() {
            last_bar = m.number;
        }
        marks += score.auto_marks;
        let tacet_list = (full && style.movements.tacet_list && !tacet_players.is_empty())
            .then(|| format!("{} {}", tacet_players.iter().map(player_name).collect::<Vec<_>>().join(", "), style.movements.tacet_text));
        let attacca = attacca_text.map(|(t, tweak)| {
            let t = t.unwrap_or_else(|| style.movements.attacca_text.clone());
            let fx = LineFx::new(&tweak, &t);
            (t, fx)
        });
        let rules = crate::base_rules(&dd);
        out.push(Built { index: mi, opts: oo, style, score: Some(score), attacca, tacet_list, rules, doc: Some(dd), handle, title, header });
    }
    Some((out, roster))
}

/// The score of every selected movement in which music is played, with its
/// number from 1 (for editors: see [`crate::analysis`]).
pub(crate) fn scores(doc: &Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Vec<(usize, crate::model::Built)> {
    let Some((built, _)) = build_all(doc, sources, opts, diags) else { return vec![] };
    built.into_iter().filter_map(|b| b.score.map(|s| (b.index + 1, s))).collect()
}

/// Every selected movement in which music is played: its number from 1, its
/// score and what it is engraved with (see [`crate::musicxml`]).
pub(crate) fn engravings(doc: &Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) -> Vec<(usize, crate::model::Built, Style, Options)> {
    let Some((built, _)) = build_all(doc, sources, opts, diags) else { return vec![] };
    built.into_iter().filter_map(|b| b.score.map(|s| (b.index + 1, s, b.style, b.opts))).collect()
}

/// A work with movements, evaluated and laid out by estimates (see
/// [`crate::draft`]): every selected movement, one after another.
pub(crate) struct Draft {
    /// The movements, each laid out on its page (`None`: tacet).
    built: Vec<(Built, Option<(PageOut, Estimated)>)>,
    roster: Vec<PartDef>,
    /// The work's own document (without music), options and style.
    doc: Document,
    opts: Options,
    style: Style,
    page: PageOut,
    /// The rules in music of the whole project.
    scopes: Vec<ast::ScopeNode>,
    part_scores: Vec<String>,
    part_score: bool,
    diags: Vec<Diagnostic>,
}

impl Draft {
    /// Evaluate the movements and lay them out by estimates.
    pub fn new(doc: &Document, sources: &Sources, opts: &Options, mut diags: Vec<Diagnostic>) -> Result<Draft, Vec<Diagnostic>> {
        let Some((built, roster)) = build_all(doc, sources, opts, &mut diags) else { return Err(diags) };
        if diags.iter().any(|d| d.is_error()) {
            return Err(diags);
        }
        // The work's own settings: header and page.
        let mut wd = doc.clone();
        wd.movements.clear();
        wd.parts = roster.iter().map(|p| PartDef { staves: vec![StaffDef::default()], ..p.clone() }).collect();
        let (wd, wo) = crate::for_output(&wd, sources, opts, &mut diags).ok_or_else(|| diags.clone())?;
        let base_style = crate::resolve_style(&wd, sources, &wo, &mut vec![]);
        crate::check_music_font(&wd, &base_style, sources, &wo, &mut diags);
        crate::check_hidden_in_score(doc, sources, &base_style, &wo, &mut diags);
        // One staff size for the whole work, from its largest movement.
        let max_staves = built.iter().filter_map(|b| b.score.as_ref()).map(|s| s.staves.len()).max().unwrap_or(1);
        let page = crate::page_for(&base_style, &wo, max_staves);
        let built = built
            .into_iter()
            .map(|mut b| {
                let estimated = b.score.take().map(|score| {
                    let pg = crate::page_for(&b.style, &b.opts, max_staves);
                    let pg = PageOut { staff_space_mm: page.staff_space_mm, line_width: page.line_width, ..pg };
                    let estimated = Estimated::new(score, Setting { style: &b.style, page: &pg, opts: &b.opts }, |o| b.build(sources, o));
                    (pg, estimated)
                });
                (b, estimated)
            })
            .collect();
        Ok(Draft { built, roster, doc: wd, opts: wo, style: base_style, page, scopes: doc.scopes.clone(), part_scores: crate::part_scores(doc), part_score: opts.is_part_score(), diags })
    }

    /// The engraving, with the texts' measured extents.
    pub fn output(&self, sources: &Sources, extents: &BTreeMap<String, Extent>) -> Output {
        let Draft { built, roster, doc: wd, opts, page, .. } = self;
        let mut out = Output {
            width: page.line_width,
            systems: vec![],
            header: wd.header.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect(),
            parts: vec![],
            labels: roster.iter().map(|p| p.handle.clone()).collect(),
            part_scores: self.part_scores.clone(),
            page: page.clone(),
            style: self.style.clone(),
            scopes: vec![crate::base_rules(wd)],
            movements: vec![],
            diagnostics: vec![],
            long_bars: vec![],
        };
        let mut prev_attacca = false;
        for (b, estimated) in built {
            let st = &b.style.movements;
            let tacet = estimated.is_none();
            if tacet && st.tacet == "omit" {
                continue;
            }
            let first_system = out.systems.len();
            // This movement's scopes follow those before it.
            let scope = out.scopes.len() as u32;
            out.scopes.extend(crate::rules::flatten(&b.rules, &self.scopes));
            if let Some((pg, estimated)) = estimated {
                let with = Setting { style: &b.style, page: pg, opts: &b.opts };
                let (mut o, score) = estimated.output(with, extents, scope, |oo| b.build(sources, oo));
                crate::render::resolve_links(&mut o.systems, &score, sources);
                for p in &o.parts {
                    if !out.parts.contains(p) {
                        out.parts.push(p.clone());
                    }
                }
                out.systems.extend(o.systems.into_iter().map(|mut s| {
                    s.texts.iter_mut().for_each(|t| t.scope += scope);
                    s
                }));
            }
            let start = if out.movements.is_empty() {
                "none".to_string()
            } else if prev_attacca {
                "system".to_string()
            } else {
                match st.start.as_str() {
                    "page" | "odd-page" | "system" => st.start.clone(),
                    _ if self.part_score || page.height_mm.is_none() => "system".into(),
                    _ => "page".into(),
                }
            };
            prev_attacca = b.attacca.is_some();
            out.movements.push(MovementOut {
                number: b.index + 1,
                handle: b.handle.clone(),
                title: b.title.clone(),
                heading: heading(b.index + 1, b.title.as_deref(), &st.numbers),
                header: b.header.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect(),
                first_system,
                systems: out.systems.len() - first_system,
                start,
                tacet,
                tacet_text: st.tacet_text.clone(),
                tacet_list: b.tacet_list.clone(),
                attacca: b.attacca.as_ref().map(|a| a.0.clone()),
                attacca_fx: b.attacca.as_ref().and_then(|a| a.1.clone()),
                heading_size: st.heading_size,
                heading_align: st.heading_align.clone(),
                gap: st.gap,
                scope,
            });
        }
        crate::rules::resolve_fields(&mut out);
        out.diagnostics = self.diags.clone();
        crate::check_missing_glyphs(&mut out, wd, sources, opts);
        out
    }
}

/// Check a work with movements without engraving it.
pub fn check(doc: &Document, sources: &Sources, opts: &Options, diags: &mut Vec<Diagnostic>) {
    if build_all(doc, sources, opts, diags).is_some() {
        let style = crate::resolve_style(doc, sources, opts, &mut vec![]);
        crate::check_hidden_in_score(doc, sources, &style, opts, diags);
    }
}

/// Titles of the movements, in order (`None` for one without a name).
pub fn titles(doc: &Document) -> Vec<Option<String>> {
    doc.movements.iter().map(|m| m.title.clone()).collect()
}

#[cfg(test)]
mod tests {
    use crate::{engrave, engrave_project, Options};

    const WORK: &str = r#"
#set info(title: [Quartet])
#movement(allegro, title: "Allegro")[
  #time(4/4)
  #part(violin1, name: "Violin I", short: "Vln. I")[ mark c''1 | c1 ]
  #part(violin2, name: "Violin II")[ c'1 | c1 ]
  #part(viola)[ c1 | c1 ]
  #part(cello)[ c,1 | c1 attacca ]
]
#movement(adagio, title: "Adagio")[
  #time(3/4)
  #part(violin1)[ mark c''2. | c2. | c2. ]
  #part(violin2)[ c'2. | c2. | c2. ]
  #part(cello)[ #cue(@violin1)[R] | c,2. | c2. ]
]
#movement[ #time(2/4) #part(viola)[ c2 ] ]
"#;

    fn errors(r: &Result<crate::Output, Vec<crate::Diagnostic>>) -> Vec<String> {
        match r {
            Ok(o) => o.diagnostics.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect(),
            Err(d) => d.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect(),
        }
    }

    #[test]
    fn full_score_of_a_work() {
        let out = engrave(&format!("#set page(paper: \"a4\")\n{WORK}"), &Options::default()).unwrap();
        let heads: Vec<&str> = out.movements.iter().map(|m| m.heading.as_str()).collect();
        assert_eq!(heads, ["I. Allegro", "II. Adagio", "III."]);
        assert_eq!(out.labels, ["violin1", "violin2", "viola", "cello"]);
        // Attacca: the next movement follows on the same page; others start a page.
        assert_eq!(out.movements[0].attacca.as_deref(), Some("attacca"));
        let starts: Vec<&str> = out.movements.iter().map(|m| m.start.as_str()).collect();
        assert_eq!(starts, ["none", "system", "page"]);
        // Bar numbers and rehearsal marks start again in each movement.
        let m2 = &out.movements[1];
        assert_eq!(out.systems[m2.first_system].measures.0, 1);
    }

    #[test]
    fn part_scores_print_tacet_movements() {
        let opts = Options { part: Some("viola".into()), ..Default::default() };
        let out = engrave(WORK, &opts).unwrap();
        let t: Vec<(bool, usize)> = out.movements.iter().map(|m| (m.tacet, m.systems)).collect();
        assert_eq!(t[1], (true, 0));
        assert!(!t[0].0 && !t[2].0);
        let opts = Options { part: Some("viola".into()), style: serde_json::json!({"movements.tacet": "omit"}), ..Default::default() };
        assert_eq!(engrave(WORK, &opts).unwrap().movements.len(), 2);
        // Part scores start a movement on a new system.
        let opts = Options { part: Some("violin1".into()), ..Default::default() };
        assert_eq!(engrave(WORK, &opts).unwrap().movements[2].start, "system");
    }

    const REEDS: &str = r#"#set info(title: [Suite])
#movement(title: "Prelude")[
  #part(flute)[ c''1 | d1 |. ]
  #part(reed1, name: "Reed 1", instrument: clarinet)[ c'1 | R | #instrument-change(alto-sax) c1 |. ]
  #part(oboe)[ c''1 | d1 | e1 |. ]
]
#movement(title: "Air")[
  #part(reed1)[ e'1 | d1 |. ]
  #part(oboe)[ c''1 |. ]
]
#movement(title: "Gigue")[
  #part(reed1, instrument: clarinet-a)[ e'1 | d1 |. ]
]"#;

    #[test]
    fn starting_instrument_per_movement() {
        let doc = crate::parser::parse(REEDS).0;
        let r = super::roster(&doc);
        let reed = r.iter().find(|p| p.handle == "reed1").unwrap();
        assert_eq!((reed.instrument.as_str(), reed.name.as_deref()), ("clarinet", Some("Reed 1")));
        let out = engrave(REEDS, &Options::default()).unwrap();
        assert!(out.diagnostics.iter().all(|d| !d.message.contains("not an instrument")), "{:?}", out.diagnostics);
    }

    #[test]
    fn part_scores_of_several_players() {
        // A shared part score is a file of the players' parts, engraved with the
        // parts template: written pitch, multi-bar rests, `#set part(…)` settings.
        let src = "#set part(info: (subtitle: [Parts]))\n#set score(info: (subtitle: [Score]))\n#part(flute1)[ c''1 | R*3 | c1 ]\n#part(flute2)[ a'1 | R*3 | a1 ]";
        let out = engrave(src, &Options { template: Some("parts".into()), ..Default::default() }).unwrap();
        assert_eq!(out.header.get("subtitle").and_then(|v| v.as_str()), Some("Parts"));
        assert_eq!(out.parts.len(), 2);
        let full = engrave(src, &Options::default()).unwrap();
        assert_eq!(full.header.get("subtitle").and_then(|v| v.as_str()), Some("Score"));
        // With movements too: a movement where none of them play is still listed.
        let out = engrave(REEDS, &Options { template: Some("parts".into()), ..Default::default() }).unwrap();
        assert_eq!(out.movements.len(), 3);
        // `of:` is no setting of a part score.
        let bad = format!("#set part(of: (@flute1, @flute2))\n{src}");
        assert!(errors(&engrave(&bad, &Options::default())).iter().any(|e| e.contains("there is no element `of`")));
    }

    #[test]
    fn choose_movements_by_handle_or_number() {
        let opts = Options { movements: Some(vec!["adagio".into(), "3".into()]), ..Default::default() };
        let out = engrave(WORK, &opts).unwrap();
        assert_eq!(out.movements.iter().map(|m| m.number).collect::<Vec<_>>(), [2, 3]);
        let opts = Options { movements: Some(vec!["scherzo".into()]), ..Default::default() };
        assert!(errors(&engrave(WORK, &opts)).iter().any(|e| e.contains("no movement `scherzo`")));
    }

    #[test]
    fn numbers_and_marks_can_run_on() {
        let src = WORK.replace("#set info(title: [Quartet])", "#set info(title: [Quartet])\n#set bar-numbers(restart: never) #set marks(rehearsal-restart: never)");
        let out = engrave(&src, &Options::default()).unwrap();
        let m2 = &out.movements[1];
        assert_eq!(out.systems[m2.first_system].measures.0, 3);
        let texts: Vec<&str> = out.systems[m2.first_system].texts.iter().filter(|t| t.role == "rehearsal").map(|t| t.text.as_str()).collect();
        assert_eq!(texts, ["B"]);
    }

    #[test]
    fn first_system_options() {
        let src = WORK.replace("#set info(title: [Quartet])", "#set info(title: [Quartet])\n#set movements(first-system: all, tacet-list: on)");
        let out = engrave(&src, &Options::default()).unwrap();
        let m2 = &out.movements[1];
        assert_eq!(out.systems[m2.first_system].staves.len(), 4);
        assert!(out.systems[m2.first_system].texts.iter().any(|t| t.text == "tacet"));
        assert_eq!(m2.tacet_list.as_deref(), Some("Viola tacet"));
    }

    #[test]
    fn players_are_inferred_without_a_list() {
        let src = r#"
#movement[ #part(flute)[ c1 ] #part(cello)[ c,1 ] ]
#movement[ #part(flute)[ c1 ] #part(oboe)[ c1 ] #part(cello)[ c,1 ] ]
"#;
        let out = engrave(src, &Options::default()).unwrap();
        assert_eq!(out.labels, ["flute", "oboe", "cello"]);
    }

    #[test]
    fn mistakes_in_works() {
        let e = errors(&engrave("#part(flute)[ c1 ]\n#movement[ #part(flute)[ c1 ] ]", &Options::default()));
        assert!(e.iter().any(|m| m.contains("goes inside each `#movement")), "{e:?}");
        let e = errors(&engrave("#part(flute, name: \"Flute\")", &Options::default()));
        assert!(e.iter().any(|m| m.contains("a part needs its music")), "{e:?}");
        let e = errors(&engrave("#movement[ #tacet(@flute) #part(oboe)[ c1 ] ]", &Options::default()));
        assert!(e.iter().any(|m| m.contains("there is no `#tacet`")), "{e:?}");
        // A label in one movement only, close to another, is probably a typo.
        let out = engrave("#movement[ #part(violin1)[ c1 ] ]\n#movement[ #part(violin1)[ c1 ] ]\n#movement[ #part(vilin1)[ c1 ] ]", &Options::default()).unwrap();
        assert!(out.diagnostics.iter().any(|d| !d.is_error() && d.full_text().contains("did you mean `violin1`")), "{:?}", out.diagnostics);
        let e = errors(&engrave("#movement[ #movement[ ] ]", &Options::default()));
        assert!(e.iter().any(|m| m.contains("do not nest")), "{e:?}");
        let e = errors(&engrave("#global[ s1 ]\n#movement[ #part(flute)[ c1 ] ]", &Options::default()));
        assert!(e.iter().any(|m| m.contains("`#global[ … ]` outside the movements")), "{e:?}");
        let e = errors(&engrave("#movement(flute)[ #part(flute)[ c1 ] ]", &Options::default()));
        assert!(e.iter().any(|m| m.contains("is a part label")), "{e:?}");
        let e = errors(&engrave("#movement[ #part(flute)[ c1 ] #part(oboe)[ c1 ] ]\n#movement(b, title: \"Adagio\")[ #part(oboe)[ #cue(@flute)[R] ] ]", &Options::default()));
        assert_eq!(e, ["`@flute` does not play in movement 2 (\"Adagio\") (nothing to cue)"]);
    }

    #[test]
    fn include_one_file_per_player() {
        let main = r#"
#movement(one, title: "One")[
  #part(flute)[ #include "parts/flute/1.ras" ]
  #part(oboe)[ #include "parts/oboe/1.ras" ]
  #part(horn)[ #include "parts/horn/1.ras" ]
]
#movement(two, title: "Two")[
  #part(flute)[ #include "parts/flute/2.ras" ]
  #part(oboe)[ #include "parts/oboe/2.ras" ]
]
"#;
        let files: std::collections::HashMap<&str, &str> = [
            ("parts/flute/1.ras", "c''1"),
            ("parts/oboe/1.ras", "c''1"),
            ("parts/horn/1.ras", "c'1"),
            ("parts/flute/2.ras", "d''1"),
            ("parts/oboe/2.ras", "d''1"),
        ]
        .into_iter()
        .collect();
        let loader = |p: &str| files.get(p).map(|s| s.to_string()).ok_or_else(|| "missing".to_string());
        let out = engrave_project(main, &loader, &Options::default()).unwrap();
        assert_eq!(out.parts.len(), 3);
        // The horn has no part in movement two, so it is tacet there.
        let opts = Options { part: Some("horn".into()), ..Default::default() };
        assert!(engrave_project(main, &loader, &opts).unwrap().movements[1].tacet);
        // The old pattern include shows the explicit form.
        let e = errors(&engrave_project("#movement[ #include \"parts/<label>/1.ras\" ]", &loader, &Options::default()));
        assert!(e.iter().any(|m| m.contains("#part(cello)[ #include \"parts/cello/1.ras\" ]")), "{e:?}");
        // Which file belongs where, for compiling one file in context.
        let o = crate::file_owner(main, &loader, "parts/oboe/2.ras").unwrap();
        assert_eq!((o.movement, o.part.as_deref()), (Some(1), Some("oboe")));
    }

    #[test]
    fn variables_are_scoped_to_movements() {
        let src = "#let a = [ c4 ]\n#movement[ #let b = [ d4 ] #part(flute)[ #a #b c2 ] ]\n#movement[ #part(flute)[ #a c2. ] ]";
        assert!(errors(&engrave(src, &Options::default())).is_empty());
        let src = "#let a = [ c4 ]\n#movement[ #let b = [ d4 ] #part(flute)[ #a c2. ] ]\n#movement[ #part(flute)[ #b c2. ] ]";
        assert!(!errors(&engrave(src, &Options::default())).is_empty());
        let src = "#let a = [ c4 ]\n#movement[ #let a = [ d4 ] #part(flute)[ #a c2. ] ]";
        assert!(errors(&engrave(src, &Options::default())).iter().any(|m| m.contains("already a variable")));
    }

    #[test]
    fn roman_numerals() {
        assert_eq!(super::roman(4), "IV");
        assert_eq!(super::roman(14), "XIV");
        assert_eq!(super::heading(2, Some("Adagio"), "arabic"), "2. Adagio");
        assert_eq!(super::heading(2, Some("Adagio"), "none"), "Adagio");
    }
}
