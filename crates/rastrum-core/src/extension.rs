//! The extension of a double bass: `#extension(…)`.
//!
//! An extension lengthens the lowest string, from E down to C (or B). A closer
//! at each semitone stops the string there, so that note sounds as the open
//! string; a machine or a simple extension has one closer, at E. Players set
//! it before a passage, in a rest. Parts mark a change with the note the
//! string is set to in a circle, or with xO (open) and xC (closed).
//!
//! `#extension(auto)` works the changes out: the music is cut at its rests,
//! and each stretch that goes below E sets the string to its lowest note. A
//! stretch that only has an E sets it back, and any other leaves it alone.

use crate::ast::{Markup, Written};
use crate::codes::*;
use crate::model::{step_letter, Ctx, EvKind, Event, Part, Staff};
use crate::pitch::{Frac, Pitch};
use crate::style::Style;

/// The instrument that has an extension.
const BASS: &str = "double-bass";
/// The role of its marks.
pub(crate) const ROLE: &str = "extension";
/// The open E string, and the lowest note of an extension (B), as they sound.
const E: i32 = 28;
pub(crate) const LOWEST: i32 = 23;

/// The sounding note for a written name, `d`, `ef`, `c#`; `None` if no
/// extension is set there.
pub(crate) fn note(name: &str) -> Option<Pitch> {
    let step = "cdefgab".find(name.chars().next()?.to_ascii_lowercase())? as u8;
    let alter = match &name[1..] {
        "" => 0,
        a => crate::pitch::parse_alter(a)?,
    };
    [0, 1].map(|octave| Pitch::new(step, alter, octave)).into_iter().find(|p| (LOWEST..=E).contains(&p.semitones()))
}

/// The name a setting prints: the note, spelled as the music spells it.
fn name(p: Pitch) -> String {
    let letter = |step: u8, sign: &str| format!("{}{sign}", step_letter(step));
    match (p.semitones(), p.alter) {
        (27, 1) | (25, 1) => letter(p.step, "♯"),
        (28, _) => "E".into(),
        (27, _) => "E♭".into(),
        (26, _) => "D".into(),
        (25, _) => "D♭".into(),
        (24, _) => "C".into(),
        _ => "B".into(),
    }
}

/// How a setting prints (`extension.style`).
fn label(p: Pitch, style: &Style) -> String {
    match style.extension.style.as_str() {
        "open-closed" => if p.semitones() < E { "xO" } else { "xC" }.into(),
        "x" => format!("x{}", name(p)),
        _ => name(p),
    }
}

/// Where `#extension(…)` sets the string of a staff to a note, and to which;
/// `None` where it is left to Rastrum.
pub(crate) fn settings(st: &Staff) -> Vec<(Frac, Option<Pitch>)> {
    let all = st.voices.iter().filter(|v| !v.cue).flat_map(|v| &v.events);
    let mut out: Vec<_> = all.flat_map(|e| e.texts.iter().filter(|m| m.role == ROLE).map(move |m| (e.time, note(&m.text)))).collect();
    out.sort_by_key(|s| s.0);
    out
}

type At = (usize, usize);

/// The notes an event plays, with its grace notes: in solo tuning, fingered
/// as on strings in the usual tuning.
fn played(e: &Event, part: &Part) -> Vec<Pitch> {
    let up = part.bowed_at(part.instrument_at(e.time), e.time).map_or(0, |t| crate::scordatura::fingered_as(BASS, &t).1);
    let down = crate::scordatura::interval(up).neg();
    e.graces.iter().flat_map(|g| &g.heads).chain(&e.heads).map(|h| h.pitch.transpose(down)).collect()
}

/// A stretch of music without a rest long enough for a change.
struct Stretch {
    first: At,
    end: Frac,
    lowest: Option<Pitch>,
    has_e: bool,
}

/// The extension marks of a part: place the changes of `#extension(auto)`,
/// name the settings, and check the notes against the written ones.
pub(crate) fn resolve(cx: &mut Ctx, part: &Part, staves: &mut [Staff], style: &Style) {
    for st in staves[part.staves.clone()].iter_mut().filter(|st| st.tab.is_none()) {
        staff(cx, part, st, style);
    }
}

fn staff(cx: &mut Ctx, part: &Part, st: &mut Staff, style: &Style) {
    let mut own: Vec<At> = st.voices.iter().enumerate().filter(|(_, v)| !v.cue).flat_map(|(vi, v)| (0..v.events.len()).map(move |ei| (vi, ei))).collect();
    own.sort_by_key(|&(vi, ei)| (st.voices[vi].events[ei].time, vi, ei));
    // The marks as written, taken off their events.
    let mut marks: Vec<(At, Frac, Markup)> = vec![];
    for &(vi, ei) in &own {
        let e = &mut st.voices[vi].events[ei];
        if !e.texts.iter().any(|m| m.role == ROLE) {
            continue;
        }
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut e.texts).into_iter().partition(|m| m.role == ROLE);
        e.texts = rest;
        for m in mine {
            let inst = part.instrument_at(e.time);
            if inst.id == BASS {
                marks.push(((vi, ei), e.time, m));
            } else {
                cx.warn(m.span.0, "`#extension` applies to the double bass").code(W0006).label(format!("this is {}", inst.name));
            }
        }
    }
    if marks.is_empty() {
        return;
    }
    // A fifth string has the notes an extension would.
    for (_, t, m) in &marks {
        let low = part.bowed_at(part.instrument_at(*t), *t).filter(|x| x.extension.is_none() && x.len() > 4 && x.reach(None, 0).0 < E);
        if low.is_some() {
            cx.warn(m.span.0, "this bass has a string below E, and no extension").code(W0006).label("nothing to set").help("give the extension with the tuning: `#tuning(preset: c-extension)`");
            return;
        }
    }
    let notes: Vec<At> = own.iter().copied().filter(|&(vi, ei)| { let e = &st.voices[vi].events[ei]; e.kind == EvKind::Note && !e.heads.is_empty() && part.instrument_at(e.time).id == BASS }).collect();
    // The string starts at E.
    let mut now = Pitch::new(2, 0, 1);
    let mut out: Vec<(At, Pitch, Markup)> = vec![];
    for (mi, (at, time, m)) in marks.iter().enumerate() {
        let until = marks.get(mi + 1).map(|n| n.1);
        let here = notes.iter().copied().filter(|&(vi, ei)| { let t = st.voices[vi].events[ei].time; t >= *time && until.is_none_or(|u| t < u) });
        if m.text != "auto" {
            let Some(p) = note(&m.text) else { continue };
            now = p;
            out.push((*at, p, m.clone()));
            // One warning until the next setting.
            let low = here.map(|(vi, ei)| &st.voices[vi].events[ei]).find_map(|e| Some((e, played(e, part).into_iter().find(|q| (LOWEST..p.semitones()).contains(&q.semitones()))?)));
            if let Some((e, q)) = low {
                let written = name(q).to_lowercase().replace('♭', "f").replace('♯', "s");
                cx.warn(e.span, format!("the extension is set to {}, and this is a low {}", name(p), name(q)))
                    .code(W0027)
                    .help(format!("set it before this note, `#extension({written})`, or let Rastrum place the changes with `#extension(auto)`"));
            }
            continue;
        }
        let min = Frac::new((style.extension.rest.max(0.0) * 1024.0).round() as i64, 4096);
        let mut stretches: Vec<Stretch> = vec![];
        for at in here {
            let e = &st.voices[at.0].events[at.1];
            match stretches.last_mut() {
                Some(s) if e.time < s.end + min || e.time <= s.end => s.end = s.end.max(e.time + e.dur),
                _ => stretches.push(Stretch { first: at, end: e.time + e.dur, lowest: None, has_e: false }),
            }
            let s = stretches.last_mut().expect("a stretch");
            for p in played(e, part) {
                let n = p.semitones();
                s.has_e |= n == E;
                if (LOWEST..E).contains(&n) && s.lowest.is_none_or(|l| n < l.semitones()) {
                    s.lowest = Some(p);
                }
            }
        }
        for s in stretches {
            let to = match s.lowest {
                Some(p) => p,
                None if s.has_e => Pitch::new(2, 0, 1),
                None => continue,
            };
            let same = if style.extension.style == "open-closed" { (to.semitones() < E) == (now.semitones() < E) } else { to.semitones() == now.semitones() };
            now = to;
            if !same {
                out.push((before(st, s.first, *time), to, m.clone()));
            }
        }
    }
    for ((vi, ei), p, m) in out {
        let circled = style.extension.style == "circled";
        let mark = Markup { text: label(p, style), enclosure: circled.then(|| "circle".into()), span: Written(m.span.0), ..m };
        st.voices[vi].events[ei].texts.push(mark);
    }
}

/// Where a change before the note at `at` is marked: at the first of the
/// rests that lead to it in its bar or the end of the one before, but not at
/// a bar's rest, which may be one of many drawn as one; and not before `from`.
fn before(st: &Staff, (vi, ei): At, from: Frac) -> At {
    let events = &st.voices[vi].events;
    let mut at = ei;
    while at > 0 && events[at - 1].kind == EvKind::Rest && events[at - 1].time >= from && (at == ei || events[at - 1].measure == events[at].measure) {
        at -= 1;
    }
    (vi, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marks of a bass part as `bar:beat text`, and the codes of its
    /// diagnostics.
    fn marks(src: &str) -> (Vec<String>, Vec<&'static str>) {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let opts = crate::Options::default();
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        let s = crate::model::build(&sources, &doc, &opts, &style, &mut diags);
        let mut out = vec![];
        for e in &s.staves[0].voices[0].events {
            let beat = (e.time - s.measures[e.measure].start).f64() * 4.0 + 1.0;
            out.extend(e.texts.iter().filter(|m| m.role == ROLE).map(|m| format!("{}:{beat} {}", e.measure + 1, m.text)));
        }
        (out, diags.iter().map(|d| d.code).collect())
    }

    #[test]
    fn changes_go_in_the_rests() {
        // `g,,2` is the G of the E string; the low notes are under it.
        let (m, d) = marks("#part(double-bass)[ #extension(auto) g,4 a b r | d,2 e | r4 g2 r4 | R1 | c,1 | r2 e2 | a1 |. ]");
        assert_eq!(m, ["1:4 D", "5:1 C", "6:1 E"]);
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn a_short_rest_is_no_time_for_a_change() {
        let music = "[ #extension(auto) g,4 r8 d8 e2 | r8 c4. e2 |. ]";
        // All one stretch: C from the start.
        assert_eq!(marks(&format!("#part(double-bass){music}")).0, ["1:1 C"]);
        assert_eq!(marks(&format!("#set extension(rest: 0.5)\n#part(double-bass){music}")).0, ["1:2 D", "2:1 C"]);
    }

    #[test]
    fn styles() {
        let music = "#part(double-bass)[ #extension(auto) df,2 r | c2 r | e1 |. ]";
        assert_eq!(marks(music).0, ["1:1 D♭", "1:3 C", "2:3 E"]);
        assert_eq!(marks(&format!("#set extension(style: x)\n{music}")).0[0], "1:1 xD♭");
        assert_eq!(marks(&format!("#set extension(style: open-closed)\n{music}")).0, ["1:1 xO", "2:3 xC"]);
    }

    #[test]
    fn written_settings_are_checked() {
        let (m, d) = marks("#part(double-bass)[ #extension(d) d,2 c | #extension(c) c1 |. ]");
        assert_eq!((m, d), (vec!["1:1 D".to_string(), "2:1 C".into()], vec![W0027]));
        // Automatic again after a written one.
        assert_eq!(marks("#part(double-bass)[ #extension(ef) ef,2 r | #extension(auto) d2 r | e1 |. ]").0, ["1:1 E♭", "2:1 D", "2:3 E"]);
        assert_eq!(marks("#part(cello)[ #extension(auto) c1 ]"), (vec![], vec![W0006]));
        assert!(note("f").is_none() && note("g").is_none() && note("b").is_some() && note("bf").is_none());
    }

    #[test]
    fn solo_tuning_and_other_basses() {
        // The player fingers C where D sounds, and sets the extension to that.
        let (m, d) = marks("#part(double-bass)[ #tuning(preset: solo-c-extension) #extension(auto) g,2 r | d1 |. ]");
        assert_eq!((m, d), (vec!["1:3 C".to_string()], vec![]));
        assert_eq!(marks("#part(double-bass)[ #tuning(preset: five-string) #extension(auto) c,1 ]"), (vec![], vec![W0006]));
    }
}
