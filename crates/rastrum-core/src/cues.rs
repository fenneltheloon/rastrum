//! Cues: another part's notes, drawn small over the rests of the part that
//! shows them (`#cue(part: oboe)[R*2]`).
//!
//! A cue is not a copy: when a score is engraved, the cued part's notes for
//! the cue's span are read from a full build of the score, then filtered
//! (articulations, dynamics, slurs, … per the `cues` style), given their
//! written pitch and clef, and added to the showing staff as an extra voice.

use serde_json::Value;

use crate::ast::Span;
use crate::instruments::ClefKind;
use crate::model::{used_transposition, CueReq, EvKind, Event, Hairpin, Part, Score, Staff, Tuplet, Voice};
use crate::pitch::{Frac, Interval, Pitch};
use crate::style::{CueStyle, Style};

/// The cue settings for one cue: the style's, with the cue's own overrides.
fn settings(style: &Style, overrides: &[(String, Value)]) -> CueStyle {
    if overrides.iter().all(|(k, _)| k == "octave") {
        return style.cues.clone();
    }
    let mut v = serde_json::to_value(&style.cues).unwrap_or(Value::Null);
    if let Value::Object(m) = &mut v {
        for (k, val) in overrides {
            if k != "octave" {
                m.insert(k.clone(), val.clone());
            }
        }
    }
    serde_json::from_value(v).unwrap_or_else(|_| style.cues.clone())
}

/// Written pitch of a cued note. `pitch` sounds; `host` and `source` are the
/// transpositions (written → sounding) of the showing part and the cued part.
pub(crate) fn cue_pitch(pitch: Pitch, mode: &str, host: Interval, source: Interval) -> Pitch {
    match mode {
        "host" => pitch.transpose(host.neg()),
        "concert" => pitch,
        "written" => pitch.transpose(source.neg()),
        "auto" => {
            // An instrument that only transposes by octaves appears as its own part writes it…
            let base = if source.octaves().is_some() { pitch.transpose(source.neg()) } else { pitch };
            // …and any other transposition is the showing part's.
            if host.octaves().is_some() { base } else { base.transpose(host.neg()) }
        }
        other => match Interval::parse(other) {
            Some(iv) => pitch.transpose(iv),
            None => pitch,
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn insert(
    staves: &mut [Staff],
    parts: &[Part],
    transpositions: &[Interval],
    mut reqs: Vec<(usize, CueReq)>,
    full: &Score,
    concert: bool,
    style: &Style,
    warn: &mut dyn FnMut(Span, String),
) {
    reqs.sort_by(|a, b| (a.0, a.1.start).cmp(&(b.0, b.1.start)));
    let mut i = 0;
    while i < reqs.len() {
        let si = reqs[i].0;
        let mut j = i;
        while j < reqs.len() && reqs[j].0 == si {
            j += 1;
        }
        let host_part = staves[si].part;
        let host_trans = transpositions[host_part];
        let host_clefs = staves[si].clefs.clone();
        let mut voice = Voice { cue: true, ..Voice::default() };
        let mut cursor = Frac::ZERO;
        let mut clef_changes: Vec<(Frac, ClefKind)> = vec![];
        for (_, req) in &reqs[i..j] {
            if req.start < cursor {
                warn(req.span, "this cue overlaps the cue before it on the same staff; it is left out".into());
                continue;
            }
            let Some(pi) = full.parts.iter().position(|p| p.handle == req.spec.part) else {
                warn(req.span, format!("`{}` has no music to cue", req.spec.part));
                continue;
            };
            let src_part = &full.parts[pi];
            let staff_no = req.spec.staff.unwrap_or(1) as usize;
            if staff_no > src_part.staves.len() {
                warn(req.span, format!("`{}` has {} staff(s); there is no staff {staff_no} to cue", req.spec.part, src_part.staves.len()));
                continue;
            }
            let src_staff = &full.staves[src_part.staves.start + staff_no - 1];
            let voice_no = req.spec.voice.unwrap_or(1) as usize;
            let Some(src_voice) = src_staff.voices.get(voice_no - 1) else {
                warn(req.span, format!("staff {staff_no} of `{}` has {} voice(s); there is no voice {voice_no} to cue", req.spec.part, src_staff.voices.len()));
                continue;
            };
            let set = settings(style, &req.spec.overrides);
            let octave = req.spec.overrides.iter().find(|(k, _)| k == "octave").and_then(|(_, v)| v.as_i64()).unwrap_or(0) as i32;
            let src_trans = used_transposition(src_part.instrument, concert);

            // The cued notes that lie wholly inside the cue's span.
            let mut map = vec![usize::MAX; src_voice.events.len()];
            let mut picked: Vec<Event> = vec![];
            for (ei, e) in src_voice.events.iter().enumerate() {
                if e.kind != EvKind::Note || e.time < req.start || e.end() > req.end {
                    continue;
                }
                let mut ev = e.clone();
                ev.cue = Some(set.size);
                ev.stem = Some(crate::model::Dir::Up);
                ev.ottava = 0;
                ev.labels.clear();
                ev.pedal = None;
                if !set.articulations {
                    ev.arts.clear();
                }
                if !set.dynamics {
                    ev.dynamics.clear();
                }
                if !set.text {
                    ev.texts.clear();
                }
                if !set.chord_symbols {
                    ev.chord_symbol = None;
                }
                if !set.grace_notes {
                    ev.graces.clear();
                }
                if !set.beams {
                    ev.beam_start = false;
                    ev.beam_end = false;
                }
                if set.lyrics {
                    for l in ev.lyrics.iter_mut().flatten() {
                        l.extend_until = None;
                    }
                } else {
                    ev.lyrics.clear();
                }
                for h in ev.heads.iter_mut().chain(ev.graces.iter_mut().flat_map(|g| g.heads.iter_mut())) {
                    let mut w = cue_pitch(h.pitch, &set.transpose, host_trans, src_trans);
                    if octave != 0 {
                        w = w.transpose(Interval::new(7 * octave, 12 * octave));
                    }
                    h.written = w;
                    h.accidental = None;
                }
                map[ei] = picked.len();
                picked.push(ev);
            }
            if picked.is_empty() {
                warn(req.span, format!("`{}` plays nothing during this cue", req.spec.part));
                continue;
            }
            // Ties into or out of the span have nothing to connect to.
            picked[0].tie_in = false;
            if let Some(last) = picked.last_mut() {
                if last.end() >= req.end {
                    for h in &mut last.heads {
                        h.tie = false;
                    }
                }
            }
            // Clef: the cued part's, or the host's moved by octaves to sit near the staff.
            if set.clef == "host" {
                let mid = |t: Frac| {
                    let mut c = host_clefs[0].1;
                    for (ct, k) in &host_clefs {
                        if *ct <= t {
                            c = *k;
                        }
                    }
                    c.info().middle
                };
                let n: i32 = picked.iter().map(|e| e.heads.len() as i32).sum();
                let sum: i32 = picked.iter().flat_map(|e| e.heads.iter().map(move |h| h.written.diatonic() - mid(e.time))).sum();
                let shift = if n > 0 && (sum / n).abs() > 6 { -((sum as f64 / n as f64) / 7.0).round() as i32 } else { 0 };
                if shift != 0 {
                    for e in &mut picked {
                        for h in e.heads.iter_mut().chain(e.graces.iter_mut().flat_map(|g| g.heads.iter_mut())) {
                            h.written = h.written.transpose(Interval::new(7 * shift, 12 * shift));
                        }
                    }
                }
            } else {
                let host_at = |t: Frac| {
                    let mut c = host_clefs[0].1;
                    for (ct, k) in &host_clefs {
                        if *ct <= t {
                            c = *k;
                        }
                    }
                    c
                };
                let first = src_staff.clef_at(req.start);
                let mut changed = first != host_at(req.start);
                if changed {
                    clef_changes.push((req.start, first));
                }
                for (t, c) in &src_staff.clefs {
                    if *t > req.start && *t < req.end {
                        clef_changes.push((*t, *c));
                        changed = true;
                    }
                }
                if changed {
                    clef_changes.push((req.end, host_at(req.end)));
                }
            }
            // Label above the first cue note.
            let label = match set.label.as_str() {
                "short" => Some(if src_part.short.is_empty() { src_part.name.clone() } else { src_part.short.clone() }),
                "full" => Some(src_part.name.clone()),
                "none" | "" => None,
                other => Some(other.to_string()),
            };
            if let Some(l) = label.filter(|l| !l.is_empty()) {
                picked[0].texts.insert(0, (l, true));
            }

            // Into the cue voice, with spacers in the gaps.
            let base = voice.events.len();
            let mut index = vec![usize::MAX; picked.len()];
            for (k, ev) in picked.into_iter().enumerate() {
                if ev.time > cursor {
                    voice.events.push(Event::new(cursor, ev.time - cursor, 3, 0, EvKind::Skip, req.span));
                }
                cursor = ev.end();
                index[k] = voice.events.len();
                voice.events.push(ev);
            }
            let _ = base;
            let at = |old: usize| map.get(old).copied().filter(|&m| m != usize::MAX).map(|m| index[m]);
            if set.slurs {
                for &(a, b) in &src_voice.slurs {
                    if let (Some(a), Some(b)) = (at(a), at(b)) {
                        voice.slurs.push((a, b));
                    }
                }
            }
            if set.dynamics {
                for h in &src_voice.hairpins {
                    if let (Some(a), Some(b)) = (at(h.start), at(h.end)) {
                        voice.hairpins.push(Hairpin { start: a, end: b, cresc: h.cresc });
                    }
                }
            }
            // Tuplets: renumbered, or dropped (their rhythm stays) when switched off.
            let first_new = index.iter().copied().min().unwrap_or(0);
            for e in voice.events[first_new..].iter_mut() {
                e.tuplet = None;
            }
            if set.tuplets {
                for t in &src_voice.tuplets {
                    if let (Some(a), Some(b)) = (at(t.first), at(t.last)) {
                        let ti = voice.tuplets.len();
                        voice.tuplets.push(Tuplet { num: t.num, den: t.den, first: a, last: b });
                        for e in &mut voice.events[a..=b] {
                            if e.tuplet.is_none() && e.kind == EvKind::Note {
                                e.tuplet = Some(ti);
                            }
                        }
                    }
                }
            }
        }
        if !voice.events.is_empty() {
            let staff = &mut staves[si];
            for (t, c) in clef_changes {
                staff.clefs.retain(|(ct, _)| *ct != t);
                staff.clefs.push((t, c));
            }
            staff.clefs.sort_by(|a, b| a.0.cmp(&b.0));
            // Drop changes that repeat the clef already in force.
            let mut kept: Vec<(Frac, ClefKind)> = vec![];
            for (t, c) in staff.clefs.drain(..) {
                if kept.last().map_or(true, |(_, k)| *k != c) {
                    kept.push((t, c));
                }
            }
            staff.clefs = kept;
            staff.voices.push(voice);
        }
        let _ = parts;
        i = j;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Diagnostic, Options};

    /// Build the score for an output: the full score, or `part`'s part score.
    fn build(src: &str, part: Option<&str>) -> (Score, Vec<Diagnostic>) {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        crate::check_outputs(&doc, &sources, &mut diags);
        let opts = Options { part: part.map(String::from), ..Default::default() };
        let (doc, opts) = crate::for_output(&doc, &sources, &opts, &mut diags).expect("output");
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        let score = crate::model::build(&sources, &doc, &opts, &style, &mut diags);
        (score, diags)
    }

    fn errors(d: &[Diagnostic]) -> Vec<String> {
        d.iter().filter(|d| d.is_error()).map(|d| d.message.clone()).collect()
    }

    fn cue_names(s: &Score) -> Vec<String> {
        let v = s.staves[0].voices.iter().find(|v| v.cue).expect("a cue voice");
        v.events.iter().filter(|e| e.kind == EvKind::Note).flat_map(|e| e.heads.iter().map(|h| h.written.name())).collect()
    }

    const BAND: &str = "#time(4/4)
part <oboe> { c4 d e f | g1 }
part <horn> { R | #cue(part: oboe)[R] }
part <cello> { c1 | d }
part <clarinet> { #cue(part: cello)[R] | c1 }";

    #[test]
    fn cues_show_in_part_scores_only() {
        let (full, d) = build(BAND, None);
        assert!(errors(&d).is_empty(), "{d:?}");
        assert!(full.staves.iter().all(|s| s.voices.iter().all(|v| !v.cue)));
        let (horn, d) = build(BAND, Some("horn"));
        assert!(errors(&d).is_empty(), "{d:?}");
        assert_eq!(horn.parts.len(), 1);
        // The oboe's g5 in the horn's transposition (up a fifth), labelled.
        assert_eq!(cue_names(&horn), vec!["d6"]);
        let v = horn.staves[0].voices.iter().find(|v| v.cue).unwrap();
        let first = v.events.iter().find(|e| e.kind == EvKind::Note).unwrap();
        assert_eq!(first.texts[0].0, "Ob.");
        assert!(first.cue.is_some());
        // Also in the score, when asked.
        let (full, _) = build(&format!("style {{ cues.in-score: on }}\n{BAND}"), None);
        assert!(full.staves.iter().any(|s| s.voices.iter().any(|v| v.cue)));
    }

    #[test]
    fn cue_clef_follows_the_cued_part() {
        let (cl, d) = build(BAND, Some("clarinet"));
        assert!(errors(&d).is_empty(), "{d:?}");
        let clefs: Vec<_> = cl.staves[0].clefs.iter().map(|(t, c)| (*t, *c)).collect();
        assert_eq!(clefs, vec![(Frac::ZERO, ClefKind::Bass), (Frac::int(1), ClefKind::Treble)]);
        // The cello's c3 in the clarinet's transposition.
        assert_eq!(cue_names(&cl), vec!["d3"]);
        // In the host's clef the cue moves up by octaves to sit on the staff.
        let src = BAND.replace("#cue(part: cello)", "#cue(part: cello, clef: host)");
        let (cl, _) = build(&src, Some("clarinet"));
        assert_eq!(cl.staves[0].clefs.len(), 1);
        assert_eq!(cue_names(&cl), vec!["d5"]);
    }

    #[test]
    fn cue_settings_filter() {
        let src = "part <oboe> { c4#p( d#> e f) }\npart <flute> { #cue(part: oboe, slurs: false, dynamics: off)[R] }";
        let (s, d) = build(src, Some("flute"));
        assert!(errors(&d).is_empty(), "{d:?}");
        let v = s.staves[0].voices.iter().find(|v| v.cue).unwrap();
        assert!(v.slurs.is_empty());
        assert!(v.events.iter().all(|e| e.dynamics.is_empty()));
        assert!(v.events.iter().any(|e| !e.arts.is_empty()));
        // Dynamics are off by default and can be switched on per cue.
        let (s, _) = build(&src.replace("slurs: false, dynamics: off", "slurs: false"), Some("flute"));
        let v = s.staves[0].voices.iter().find(|v| v.cue).unwrap();
        assert!(v.events.iter().all(|e| e.dynamics.is_empty()));
        let (s, _) = build(&src.replace("dynamics: off", "dynamics: on"), Some("flute"));
        let v = s.staves[0].voices.iter().find(|v| v.cue).unwrap();
        assert!(v.events.iter().any(|e| !e.dynamics.is_empty()));
        let (s, _) = build(&src.replace("slurs: false, dynamics: off", "label: none"), Some("flute"));
        let v = s.staves[0].voices.iter().find(|v| v.cue).unwrap();
        assert_eq!(v.slurs.len(), 1);
        assert!(v.events.iter().all(|e| e.texts.is_empty()));
    }

    #[test]
    fn cue_mistakes() {
        let (_, d) = build("part <oboe> { c1 }\npart <horn> { #cue(part: obeo)[R] }", Some("horn"));
        assert!(errors(&d).iter().any(|m| m.contains("did you mean `oboe`")), "{d:?}");
        let (_, d) = build("part <oboe> { #cue(part: oboe)[R] }", None);
        assert!(errors(&d).iter().any(|m| m.contains("cannot cue itself")), "{d:?}");
        let (doc, d, _) = crate::parser::parse("part <oboe> { c1 }\npart <horn> { #cue(oboe)[R] }");
        let _ = doc;
        assert!(errors(&d).iter().any(|m| m.contains("named arguments only: write `#cue(part: oboe)`")), "{d:?}");
    }

    #[test]
    fn output_blocks_and_only() {
        let src = "title \"Suite\"
part <oboe> { c1 #only(in: parts)[#break] d1 }
part <horn> { c1 | d1 }
score { subtitle \"Full score\" style { bar-numbers.show: all } }
parts { style { page.size: a5 } }
parts(part: horn) { subtitle \"Horn in F\" }";
        let (doc, d, sources) = crate::parser::parse(src);
        assert!(errors(&d).is_empty(), "{d:?}");
        let mut diags = vec![];
        let (full_doc, _) = crate::for_output(&doc, &sources, &Options::default(), &mut diags).unwrap();
        assert!(full_doc.header.contains(&("subtitle".into(), "Full score".into())));
        let horn_opts = Options { part: Some("horn".into()), ..Default::default() };
        let (horn_doc, o) = crate::for_output(&doc, &sources, &horn_opts, &mut diags).unwrap();
        assert!(horn_doc.header.contains(&("subtitle".into(), "Horn in F".into())));
        assert_eq!(o.parts, Some(vec!["horn".to_string()]));
        let st = crate::resolve_style(&horn_doc, &sources, &o, &mut diags);
        assert_eq!(st.page.size, "a5");
        assert!(!st.condense.enabled);
        assert_eq!(crate::part_scores(&doc), vec!["oboe", "horn"]);
        // `#only(in: parts)` breaks the oboe's part, not the score.
        let (oboe, _) = build(src, Some("oboe"));
        let (full, _) = build(src, None);
        assert!(oboe.measures.iter().any(|m| m.break_after));
        assert!(!full.measures.iter().any(|m| m.break_after));
        // Unknown labels in output blocks are errors.
        let (doc, mut d, sources) = crate::parser::parse("part <oboe> { c1 }\nparts(only: (oboe, hron)) { }");
        crate::check_outputs(&doc, &sources, &mut d);
        assert!(errors(&d).iter().any(|m| m.contains("`<hron>`")), "{d:?}");
        assert_eq!(crate::part_scores(&doc), vec!["oboe"]);
    }

    #[test]
    fn duplicate_labels() {
        let (_, d) = build("part <violin> { c1 }\npart <violin> { c1 }", None);
        assert!(errors(&d).iter().any(|m| m.contains("`<violin1>` … `<violin2>`")), "{d:?}");
        let (_, d, _) = crate::parser::parse("part violin { c1 }");
        assert!(errors(&d).iter().any(|m| m.contains("`part <violin>`")), "{d:?}");
    }

    fn p(step: u8, alter: i8, octave: i8) -> Pitch {
        Pitch::new(step, alter, octave)
    }

    #[test]
    fn auto_rule() {
        let bb_clarinet = Interval::new(-1, -2); // sounds a major second lower
        let horn = Interval::new(-4, -7);
        let double_bass = Interval::new(-7, -12); // sounds an octave lower
        let piccolo = Interval::new(7, 12);
        let none = Interval::UNISON;
        // Horn cueing oboe: in the horn's transposition.
        assert_eq!(cue_pitch(p(5, 0, 4), "auto", horn, none).name(), "e5");
        // Clarinet cueing cello.
        assert_eq!(cue_pitch(p(0, 0, 3), "auto", bb_clarinet, none).name(), "d3");
        // Double bass cueing cello: no octave shift.
        assert_eq!(cue_pitch(p(0, 0, 3), "auto", double_bass, none).name(), "c3");
        // Cello cueing double bass: as the bass part writes it.
        assert_eq!(cue_pitch(p(0, 0, 2), "auto", none, double_bass).name(), "c3");
        // Flute cueing piccolo: as the piccolo part writes it.
        assert_eq!(cue_pitch(p(0, 0, 7), "auto", none, piccolo).name(), "c6");
        // Clarinet cueing double bass: the bass's written note, then the clarinet's step.
        assert_eq!(cue_pitch(p(0, 0, 2), "auto", bb_clarinet, double_bass).name(), "d3");
        // Other modes.
        assert_eq!(cue_pitch(p(0, 0, 3), "host", double_bass, none).name(), "c4");
        assert_eq!(cue_pitch(p(0, 0, 2), "concert", bb_clarinet, double_bass).name(), "c2");
        assert_eq!(cue_pitch(p(0, 0, 4), "-P8", none, none).name(), "c3");
    }
}
