//! Cues: another part's notes, drawn small over the rests of the part that
//! shows them (`#cue(@oboe)[R*2]`).
//!
//! A cue is not a copy: when a score is engraved, the cued part's notes for
//! the cue's span are read from a full build of the score, then filtered
//! (articulations, dynamics, slurs, … per the `cues` style), given their
//! written pitch and clef, and added to the showing staff as an extra voice.

use serde_json::Value;

use crate::ast::{Articulation, Placement, Span, SymbolKind};
use crate::fretted::FretPrefs;
use crate::instruments::{ClefKind, Notehead};
use crate::model::{assign_frets, CueReq, Dir, EvKind, Event, Frets, Hairpin, Part, Score, Staff, Tuplet, Voice};
use crate::pitch::{Frac, Interval, Pitch};
use crate::style::{ChordStaves, CueStyle, Style};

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

/// Is this articulation kept in a cue with these settings?
fn keep_articulation(a: Articulation, set: &CueStyle) -> bool {
    use Articulation::*;
    match a {
        Fermata => set.fermatas,
        Trill | Turn | Mordent | Prall => set.ornaments,
        // Bowings only matter to the cued player.
        UpBow | DownBow | BellowsOpen | BellowsClose | Retake => false,
        Harmonic | Open | Stopped | Snap | Harp(..) => set.techniques,
        Staccato | Tenuto | Marcato | Accent | Staccatissimo | Breath | Caesura => set.articulations,
    }
}

/// Does this text name a playing technique (*pizz.*, *arco*, *con sord.*)?
pub(crate) fn is_technique(text: &str) -> bool {
    const WORDS: &[&str] = &[
        "pizz", "arco", "con sord", "senza sord", "col legno", "c.l.", "sul pont", "sul tasto", "s.p.", "s.t.", "ord", "norm", "nat",
        "spicc", "trem", "flz", "flatt", "flutter", "mute", "muted", "open", "stopped", "harm", "l.v.", "secco", "bisb", "étouffé",
        "sord", "naturale", "slap", "half valve",
    ];
    let t = text.trim().to_lowercase();
    WORDS.iter().any(|w| t == *w || (t.starts_with(w) && !t[w.len()..].starts_with(|c: char| c.is_alphabetic())) || (t.starts_with(w) && w.len() >= 4))
}

/// `true` if the instrument name already says its pitch (`Horn in F`, `E♭ Cl.`).
fn pitch_span(name: &str) -> Option<(usize, usize)> {
    let note = |s: &str| -> Option<usize> {
        let mut it = s.char_indices();
        let (_, c) = it.next()?;
        if !('A'..='G').contains(&c) {
            return None;
        }
        let mut end = c.len_utf8();
        if let Some((i, a)) = it.next() {
            if a == '♭' || a == '♯' {
                end = i + a.len_utf8();
            }
        }
        let rest = &s[end..];
        (rest.is_empty() || rest.starts_with(' ')).then_some(end)
    };
    if let Some(i) = name.find(" in ") {
        if let Some(n) = note(&name[i + 4..]) {
            return Some((i, i + 4 + n));
        }
    }
    if let Some(n) = note(name) {
        if name[n..].starts_with(' ') {
            return Some((0, n + 1));
        }
    }
    None
}

/// The pitch an instrument is "in" (`F` for a horn), from its transposition.
fn pitch_letter(trans: Interval) -> Option<String> {
    if trans.octaves().is_some() {
        return None;
    }
    let p = Pitch::new(0, 0, 4).transpose(trans);
    let acc = match p.alter {
        -2 => "𝄫",
        -1 => "♭",
        1 => "♯",
        2 => "𝄪",
        _ => "",
    };
    Some(format!("{}{acc}", ['C', 'D', 'E', 'F', 'G', 'A', 'B'][p.step as usize]))
}

/// The label of a cue, from the settings: the part's name, with or without
/// its pitch, and `8va`/`8vb` when the cue is drawn `octaves` away from
/// where it sounds.
fn cue_label(set: &CueStyle, part: &Part, at: Frac, trans: Interval, octaves: i32) -> Option<String> {
    let (full, short) = part.names_at(at);
    let name = match set.label.as_str() {
        "short" => if short.is_empty() { full.to_string() } else { short.to_string() },
        "full" => full.to_string(),
        "none" | "" => return None,
        other => return Some(other.to_string()),
    };
    let mut name = match (set.label_pitch, pitch_span(&name)) {
        (false, Some((a, b))) => format!("{}{}", &name[..a], &name[b..]),
        (true, None) => match pitch_letter(trans) {
            Some(p) => format!("{p} {name}"),
            None => name,
        },
        _ => name,
    };
    if set.label_octave && octaves != 0 {
        name.push(' ');
        name.push_str(match octaves {
            1 => "8va",
            -1 => "8vb",
            2 => "15ma",
            -2 => "15mb",
            n if n > 0 => "22ma",
            _ => "22mb",
        });
    }
    (!name.is_empty()).then_some(name)
}

/// The sounding chord symbols of a cue, with their times and where they are
/// written: those of the cued staff's `#chords` lines, else of another staff
/// of its part, else of the system-wide line.
fn cued_chords(full: &Score, part: usize, staff: usize, req: &CueReq) -> Vec<(Frac, String, Span)> {
    let within = |t: Frac| t >= req.start && t < req.end;
    let own = |st: &Staff| -> Vec<(Frac, String, Span)> {
        let mut v: Vec<_> = st.voices.iter().filter(|v| v.chords.is_some() && v.symbols == SymbolKind::Chords).flat_map(|v| &v.events).filter(|e| within(e.time)).filter_map(|e| Some((e.time, e.chord_symbol.clone()?, e.chord_span))).collect();
        v.sort_by_key(|c| c.0);
        v.dedup_by_key(|c| c.0);
        v
    };
    let others = full.staves.iter().enumerate().filter(|(i, st)| st.part == part && *i != staff).map(|(_, st)| st);
    std::iter::once(&full.staves[staff]).chain(others).map(|s| own(s)).find(|v| !v.is_empty()).unwrap_or_else(|| {
        full.chords.iter().zip(&full.chord_kinds).zip(&full.chord_spans).filter(|(((t, _), k), _)| **k == SymbolKind::Chords && within(*t)).map(|(((t, c), _), sp)| (*t, c.clone(), *sp)).collect()
    })
}

/// Whether the part showing a cue has chord symbols of its own during it: in
/// its `#chords` lines, or in the system-wide line where it shows that.
fn shows_chords(staves: &[Staff], part: &Part, pi: usize, full: &Score, line: &ChordStaves, req: &CueReq) -> bool {
    let within = |t: Frac| t >= req.start && t < req.end;
    line.include(part) && full.chords.iter().zip(&full.chord_kinds).any(|((t, _), k)| *k == SymbolKind::Chords && within(*t))
        || staves.iter().filter(|st| st.part == pi).flat_map(|st| &st.voices).filter(|v| v.chords.is_some() && v.symbols == SymbolKind::Chords && !v.cue).flat_map(|v| &v.events).any(|e| e.chord_symbol.is_some() && within(e.time))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn insert(
    staves: &mut [Staff],
    parts: &[Part],
    mut reqs: Vec<(usize, CueReq)>,
    full: &Score,
    concert: bool,
    style: &Style,
    chord_staves: &ChordStaves,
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
        let host_clefs = staves[si].clefs.clone();
        let staff_end = staves[si].bars.last().map(|b| b.start + b.len).unwrap_or(Frac::ZERO);
        let mut voice = Voice { cue: true, ..Voice::default() };
        let mut cursor = Frac::ZERO;
        // The cues' chord symbols: a chords line of the staff, and its end.
        let mut chords = Voice { cue: true, chords: Some(style.chords.place != "below"), ..Voice::default() };
        let mut chords_to = Frac::ZERO;
        let mut clef_changes: Vec<(Frac, ClefKind)> = vec![];
        let mut clef_after: Vec<Frac> = vec![];
        // Where the cues' clefs are in force, not the part's own.
        let mut cue_clefs: Vec<(Frac, Frac)> = vec![];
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
            let Some(src_index) = src_part.staff_at(&full.staves, staff_no - 1, req.start) else {
                let n = (0..src_part.staves.len()).take_while(|&k| src_part.staff_at(&full.staves, k, req.start).is_some()).count();
                warn(req.span, format!("`{}` has {n} staff(s); there is no staff {staff_no} to cue", req.spec.part));
                continue;
            };
            let src_staff = &full.staves[src_index];
            let voice_no = req.spec.voice.unwrap_or(1) as usize;
            let Some(src_voice) = src_staff.voices.get(voice_no - 1) else {
                warn(req.span, format!("staff {staff_no} of `{}` has {} voice(s); there is no voice {voice_no} to cue", req.spec.part, src_staff.voices.len()));
                continue;
            };
            let set = settings(style, &req.spec.overrides);
            let octave = req.spec.overrides.iter().find(|(k, _)| k == "octave").and_then(|(_, v)| v.as_i64()).unwrap_or(0) as i32;
            // On a tab staff the cue is in the host's fret numbers: it has no
            // clef, and is not written in any transposition.
            let on_tab = staves[si].tab.is_some();
            let src_trans = src_part.transposition(src_part.instrument_at(req.start), req.start, concert);
            let host_trans = parts[host_part].transposition(parts[host_part].instrument_at(req.start), req.start, concert);

            // The cued notes that lie wholly inside the cue's span.
            let mut map = vec![usize::MAX; src_voice.events.len()];
            let mut picked: Vec<Event> = vec![];
            for (ei, e) in src_voice.events.iter().enumerate() {
                if e.kind != EvKind::Note || e.time < req.start || e.end() > req.end {
                    continue;
                }
                let mut ev = e.clone();
                ev.cue = Some(set.size);
                // One-off adjustments are for the cued part's own page.
                // (The texts of a dynamic are part of it.)
                ev.tweaks.retain_mut(|(o, t)| {
                    *t = crate::tweak::texts_only(Some(t)).map(|t| *t).unwrap_or_default();
                    matches!(o, crate::tweak::Obj::Dynamic(_)) && !t.texts.is_empty()
                });
                ev.texts.iter_mut().for_each(|m| m.tweak = None);
                ev.lyrics.iter_mut().flatten().for_each(|l| l.tweak = None);
                ev.graces.iter_mut().for_each(|g| g.tweak = None);
                // Its own texts follow the cued part's rules; what the
                // engraver adds follows those here.
                (ev.scope, ev.chord_scope) = (req.scope, req.scope);
                ev.ottava = 0;
                ev.ottava_by_hand = None;
                ev.labels.clear();
                if !set.lines {
                    ev.pedal = None;
                }
                ev.arts.retain(|a| keep_articulation(*a, &set));
                if !set.techniques {
                    ev.techniques.clear();
                    // A harmonic is cued as the note it sounds.
                    ev.heads.retain(|h| h.harm.as_ref().is_none_or(|m| !m.extra));
                    for h in &mut ev.heads {
                        if let Some(m) = h.harm.take() {
                            (h.pitch, h.head) = (m.sounding, Notehead::Normal);
                        }
                    }
                }
                ev.sounding.clear();
                if !set.dynamics {
                    ev.dynamics.clear();
                    ev.dynamic_spans.clear();
                }
                // What is written at a barline is for the cued part's own bars.
                ev.texts.retain(|m| m.bar.is_none());
                // Technique words follow `techniques`; other text follows `text`.
                ev.texts.retain(|m| if is_technique(&m.text) { set.techniques } else { set.text });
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
                        l.scope = req.scope;
                    }
                } else {
                    ev.lyrics.clear();
                }
                // The cued player's fingering is not the host's.
                ev.texts.retain(|m| !matches!(m.role, "position" | "hand" | crate::extension::ROLE));
                ev.hands.clear();
                for h in ev.heads.iter_mut().chain(ev.graces.iter_mut().flat_map(|g| g.heads.iter_mut())) {
                    h.fingers.clear();
                    let mut w = cue_pitch(h.pitch, &set.transpose, host_trans, src_trans);
                    if octave != 0 {
                        w = w.transpose(Interval::new(7 * octave, 12 * octave));
                    }
                    h.written = w;
                    h.accidental = None;
                    (h.acc, h.tie_tweak, h.look.tweak) = (None, None, None);
                }
                if on_tab {
                    // The staff cued from may be notation, where techniques
                    // add notes that are not played.
                    ev.heads.retain(|h| h.harm.as_ref().is_none_or(|m| !m.extra));
                    ev.graces.retain(|g| !g.prebend);
                }
                map[ei] = picked.len();
                picked.push(ev);
            }
            if picked.is_empty() {
                warn(req.span, format!("`{}` plays nothing during this cue", req.spec.part));
                continue;
            }
            // Chord symbols, wherever they fall in the cue, unless the part
            // showing it has its own there.
            if set.chord_symbols && !shows_chords(staves, &parts[host_part], host_part, full, chord_staves, req) {
                let c = cue_pitch(Pitch::new(0, 0, 4), &set.transpose, host_trans, src_trans);
                let iv = Interval::new(c.diatonic() - Pitch::new(0, 0, 4).diatonic(), c.semitones() - Pitch::new(0, 0, 4).semitones());
                let symbols = cued_chords(full, pi, src_index, req);
                for (n, (t, text, span)) in symbols.iter().enumerate() {
                    let end = symbols.get(n + 1).map_or(req.end, |s| s.0);
                    if *t > chords_to {
                        chords.events.push(Event::new(chords_to, *t - chords_to, 3, 0, EvKind::Skip, req.span));
                    }
                    let mut ev = Event::new(*t, end - *t, 3, 0, EvKind::Skip, req.span);
                    ev.chord_symbol = Some(crate::chord_symbols::transpose(text, iv, &style.chords));
                    (ev.chord_span, ev.scope, ev.chord_scope) = (*span, req.scope, req.scope);
                    ev.cue = Some(set.size);
                    chords.events.push(ev);
                    chords_to = end;
                }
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
            let mut shift = 0;
            if on_tab {
                shift = fret_cue(&mut picked, src_part, src_staff.percussion, &parts[host_part], octave, style);
            } else if set.clef == "host" {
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
                shift = if n > 0 && (sum / n).abs() > 6 { -((sum as f64 / n as f64) / 7.0).round() as i32 } else { 0 };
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
                let first = cued_clef(src_staff, src_part, req.start);
                let mut changed = first != host_at(req.start);
                if changed {
                    clef_changes.push((req.start, first));
                    if set.clef_position == "after" {
                        clef_after.push(req.start);
                    }
                }
                for (t, c) in src_staff.clefs.iter().filter(|_| src_staff.tab.is_none()) {
                    if *t > req.start && *t < req.end {
                        clef_changes.push((*t, *c));
                        changed = true;
                    }
                }
                if changed {
                    cue_clefs.push((req.start, req.end));
                }
                // Back to the host's clef after the cue, unless the music ends there.
                if changed && req.end < staff_end {
                    clef_changes.push((req.end, host_at(req.end)));
                }
            }
            // Stems up, over the part's own music, unless the cue lies lower:
            // below the part's notes, or below the middle line where it rests.
            let clef_for = |t: Frac| if set.clef == "host" { clef_in(&host_clefs, t) } else { cued_clef(src_staff, src_part, t) };
            let mean = |v: &[(i32, i32)]| v.iter().map(|x| x.0).sum::<i32>() as f64 / v.len().max(1) as f64;
            let cue_pos: Vec<(i32, i32)> = picked
                .iter()
                .flat_map(|e| { let m = clef_for(e.time).info().middle; e.heads.iter().map(move |h| (h.written.diatonic() - m, 0)) })
                .collect();
            let host_pos: Vec<(i32, i32)> = staves[si]
                .voices
                .iter()
                .filter(|v| !v.cue)
                .flat_map(|v| v.events.iter())
                .filter(|e| e.kind == EvKind::Note && e.time < req.end && e.end() > req.start)
                .flat_map(|e| { let m = clef_in(&host_clefs, e.time).info().middle; e.heads.iter().map(move |h| (h.pitch.transpose(host_trans.neg()).diatonic() - m, 0)) })
                .collect();
            let up = if on_tab {
                // Fret numbers have no height to follow.
                style.tab.stem_direction != "down"
            } else if host_pos.is_empty() { mean(&cue_pos) >= 0.0 } else { mean(&cue_pos) >= mean(&host_pos) };
            for e in &mut picked {
                e.stem = Some(if up { Dir::Up } else { Dir::Down });
                // Its texts go outside the staff at the stem end, whatever
                // side the cued part has them on.
                for m in &mut e.texts {
                    m.placement = if up { Placement::Above } else { Placement::Below };
                }
            }
            // The label, on the stem side (or always above).
            let mode = set.transpose.as_str();
            let mut octaves = -octave - shift;
            if matches!(mode, "auto" | "written") && !on_tab {
                octaves += src_trans.octaves().unwrap_or(0);
            }
            if let Some(l) = cue_label(&set, src_part, req.start, src_trans, octaves) {
                picked[0].cue_label = Some((l, up || set.label_placement == "above"));
                picked[0].cue_span = req.span;
                if let Some(t) = &req.tweak {
                    picked[0].adjust(crate::tweak::Obj::CueLabel, t);
                }
            }
            // A label on the part's own next entry, such as "Play".
            if !set.end_label.is_empty() {
                if let Some(e) = staves[si].voices.iter_mut().filter(|v| !v.cue).flat_map(|v| v.events.iter_mut()).filter(|e| e.kind == EvKind::Note && e.time >= req.end).min_by_key(|e| e.time) {
                    // One label, however many cues lead up to the entry.
                    if e.cue_end {
                        e.labels[0] = set.end_label.clone();
                    } else {
                        e.labels.insert(0, set.end_label.clone());
                        e.cue_end = true;
                    }
                }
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
                        voice.hairpins.push(Hairpin { start: a, end: b, cresc: h.cresc, span: h.span, look: h.look.clone(), tweak: crate::tweak::texts_only(h.tweak.as_deref()) });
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
                        voice.tuplets.push(Tuplet { num: t.num, den: t.den, first: a, last: b, span: t.span, tweak: None });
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
            for (a, b) in cue_clefs {
                let after = staff.clefs_by_hand.iter().rev().find(|r| r.0 <= b).is_some_and(|r| r.1);
                staff.clefs_by_hand.retain(|r| r.0 < a || r.0 > b);
                staff.clefs_by_hand.extend([(a, true), (b, after)]);
                staff.clefs_by_hand.sort_by_key(|r| r.0);
            }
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
            staff.clefs_after.extend(clef_after);
            staff.voices.push(voice);
            if !chords.events.is_empty() {
                staff.voices.push(chords);
            }
        }
        let _ = parts;
        i = j;
    }
}

/// The clef a cued staff is read in: a tab staff has none of its own, so its
/// instrument's.
fn cued_clef(staff: &Staff, part: &Part, t: Frac) -> ClefKind {
    if staff.tab.is_some() { part.instrument_at(t).clefs[0] } else { staff.clef_at(t) }
}

/// Put a cue on the strings of the tab staff that shows it: the frets where
/// its own player finds the notes, moved by whole octaves if they are out of
/// reach or high on the neck (the octaves moved are returned). Notes with no place on the strings
/// (unpitched percussion, or a range too wide) become rhythmic slashes.
fn fret_cue(picked: &mut [Event], from: &Part, unpitched: bool, host: &Part, octave: i32, style: &Style) -> i32 {
    let Some(frets) = &host.frets else { return 0 };
    let shape = &style.noteheads.shape;
    let at = picked[0].time;
    let same_strings = from.frets.as_ref().is_some_and(|f| f.tuning_at(at) == frets.tuning_at(at) && f.capo_at(at) == frets.capo_at(at));
    for h in picked.iter_mut().flat_map(|e| e.heads.iter_mut().chain(e.graces.iter_mut().flat_map(|g| g.heads.iter_mut()))) {
        // Another player's strings, where the two are strung alike.
        h.string = h.fret.map(|f| f.string).filter(|_| same_strings && octave == 0);
    }
    // Not steered by the host's own `#position`s.
    let frets = Frets { positions: vec![], ..frets.clone() };
    let prefs = FretPrefs { max_span: style.tab.max_span.min(12) as u8, prefer_open: style.tab.prefer_open_strings };
    if !unpitched {
        // Within the first octave of the strings if it can be, as a cue in the
        // host's clef sits near the staff; a like guitar's frets stay as they are.
        const SHIFTS: [i32; 7] = [0, -1, 1, -2, 2, -3, 3];
        let near = if same_strings { 24 } else { 12 };
        for (shift, highest) in SHIFTS.map(|s| (s, near)).into_iter().chain(SHIFTS.map(|s| (s, u8::MAX))) {
            let mut voice = Voice { events: picked.to_vec(), ..Voice::default() };
            for h in voice.events.iter_mut().flat_map(|e| e.heads.iter_mut().chain(e.graces.iter_mut().flat_map(|g| g.heads.iter_mut()))) {
                h.pitch = h.pitch.transpose(Interval::new(7 * (octave + shift), 12 * (octave + shift)));
                if shift != 0 {
                    h.string = None;
                }
                if octave + shift != 0 {
                    h.harm = None;
                }
            }
            assign_frets(&mut [&mut voice], &frets, prefs, shape);
            let reached = |e: &Event| e.is_rhythmic_slash(shape) || e.heads.iter().chain(e.graces.iter().flat_map(|g| &g.heads)).all(|h| h.fret.is_some_and(|f| f.fret <= highest) || h.dead);
            if voice.events.iter().all(reached) {
                picked.clone_from_slice(&voice.events);
                return shift;
            }
        }
    }
    for e in picked {
        e.heads.truncate(1);
        e.graces.clear();
        e.techniques.clear();
        for h in &mut e.heads {
            h.look.shape = Some("slash".into());
        }
    }
    0
}

/// The clef in force at `t`.
fn clef_in(clefs: &[(Frac, ClefKind)], t: Frac) -> ClefKind {
    let mut c = clefs[0].1;
    for (ct, k) in clefs {
        if *ct <= t {
            c = *k;
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Diagnostic, Options};

    /// Build the score for an output: the full score, or `part`'s part score.
    fn build(src: &str, part: Option<&str>) -> (crate::model::Built, Vec<Diagnostic>) {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        crate::check_outputs(&doc, &sources, &mut diags);
        let opts = Options { part: part.map(String::from), ..Default::default() };
        let (doc, opts) = crate::for_output(&doc, &sources, &opts, &mut diags).expect("output");
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        let score = crate::model::build(&sources, &doc, &opts, &style, &mut diags);
        (score, diags)
    }

    fn errors(d: &[Diagnostic]) -> Vec<String> {
        d.iter().filter(|d| d.is_error()).map(|d| d.full_text()).collect()
    }

    fn cue_names(s: &Score) -> Vec<String> {
        let v = s.staves[0].voices.iter().find(|v| v.cue).expect("a cue voice");
        v.events.iter().filter(|e| e.kind == EvKind::Note).flat_map(|e| e.heads.iter().map(|h| h.written.name())).collect()
    }

    const BAND: &str = "#meter(4/4)
#part(oboe)[ c4 d e f | g1 ]
#part(horn)[ R | #cue(@oboe)[R] ]
#part(cello)[ c1 | d ]
#part(clarinet)[ #cue(@cello)[R] | c1 ]";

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
        assert_eq!(first.cue_label.as_ref().unwrap().0, "Ob.");
        assert!(first.cue.is_some());
        // Also in the score, when asked.
        let (full, _) = build(&format!("#set cues(in-score: on)\n{BAND}"), None);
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
        let src = BAND.replace("#cue(@cello)", "#cue(@cello, clef: host)");
        let (cl, _) = build(&src, Some("clarinet"));
        assert_eq!(cl.staves[0].clefs.len(), 1);
        assert_eq!(cue_names(&cl), vec!["d5"]);
    }

    #[test]
    fn cue_settings_filter() {
        let src = "#part(oboe)[ c4-p( ds> e f) ]\n#part(flute)[ #cue(@oboe, slurs: false, dynamics: off)[R] ]";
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
        assert!(v.events.iter().all(|e| e.cue_label.is_none()));
    }

    #[test]
    fn cues_on_tab() {
        let shown = |src: &str| {
            let (s, d) = build(src, Some("guitar"));
            assert!(errors(&d).is_empty(), "{d:?}");
            // The cue brings no clef to a tab staff.
            assert_eq!(s.staves[0].clefs, [(Frac::ZERO, ClefKind::Tab)]);
            let v = cue_voice(&s);
            let label = v.events.iter().find_map(|e| e.cue_label.as_ref().map(|l| l.0.clone())).unwrap_or_default();
            let frets: Vec<_> = v.events.iter().filter(|e| e.kind == EvKind::Note).map(|e| e.heads[0].fret.map(|f| (f.string, f.fret))).collect();
            (label, frets, v.events.iter().any(|e| e.is_rhythmic_slash("normal")))
        };
        let host = "#part(guitar)[ #tab(show: tab) #cue(@XX)[R] ]";
        // Where the guitar finds the notes; high on the neck, octaves lower.
        assert_eq!(shown(&format!("#part(oboe)[ e4 c r2 ]\n{}", host.replace("XX", "oboe"))), ("Ob.".into(), vec![Some((1, 12)), Some((1, 8))], false));
        assert_eq!(shown(&format!("#part(flute)[ e''4 g r2 ]\n{}", host.replace("XX", "flute"))).0, "Fl. 22ma");
        // Another guitar's own strings, tab or not.
        for tab in ["", "#tab(show: tab)", "#tab(show: notation)"] {
            let src = format!("#part(electric-guitar)[ {tab} 5v2 4 9v3 r2 ]\n{}", host.replace("XX", "electric-guitar"));
            assert_eq!(shown(&src).1, [Some((2, 5)), Some((3, 9))], "{tab}");
        }
        // Drums have no pitch: a rhythm in slashes.
        assert!(shown(&format!("#part(drums)[ bd4 sn bd sn ]\n{}", host.replace("XX", "drums"))).2);
        // Cued from a tab staff, the notes are in the instrument's clef.
        let (s, _) = build("#part(guitar)[ #tab(show: tab) e4 g b e ]\n#part(flute)[ #cue(@guitar)[R] ]", Some("flute"));
        assert_eq!(s.staves[0].clefs[0].1, ClefKind::Treble8vb);
    }

    fn cue_voice(s: &Score) -> &Voice {
        s.staves[0].voices.iter().find(|v| v.cue).expect("a cue voice")
    }

    #[test]
    fn cue_notation_defaults() {
        use Articulation::*;
        let src = r#"#part(violin1)[ g4^"pizz." trill fermata upbow harmonic b*^"dolce" d'-> f ]
#part(flute)[ #cue(@violin1)[R] ]"#;
        let (s, d) = build(src, Some("flute"));
        assert!(errors(&d).is_empty(), "{d:?}");
        let v = cue_voice(&s);
        let n: Vec<&Event> = v.events.iter().filter(|e| e.kind == EvKind::Note).collect();
        // Ornaments and techniques in, fermatas and bowings out.
        assert_eq!(n[0].arts, vec![Trill, Harmonic]);
        assert_eq!(n[0].texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), vec!["pizz."]);
        assert!(n[1].texts.is_empty());
        assert_eq!(n[1].arts, vec![Staccato]);
        assert_eq!(n[0].cue, Some(0.75));
        let (s, _) = build(&src.replace("violin1)", "violin1, ornaments: off, techniques: off, fermatas: on, text: on)"), Some("flute"));
        let n: Vec<&Event> = cue_voice(&s).events.iter().filter(|e| e.kind == EvKind::Note).collect();
        assert_eq!(n[0].arts, vec![Fermata]);
        assert!(n[0].texts.is_empty());
        assert_eq!(n[1].texts[0].text, "dolce");
        // Slides and bends follow `techniques`.
        let src = "#part(guitar)[ c4 #slide g' #vibrato r2 ]\n#part(flute)[ #cue(@guitar)[R] ]";
        let shown = |src: &str| cue_voice(&build(src, Some("flute")).0).events.iter().map(|e| e.techniques.len()).sum::<usize>();
        assert_eq!(shown(src), 1);
        assert_eq!(shown(&src.replace("@guitar", "@guitar, techniques: off")), 0);
        // Lyrics are in by default.
        let (s, _) = build("#part(soprano)[ c4 d e f #lyrics[ Glo- ri- a, oh ] ]\n#part(flute)[ #cue(@soprano)[R] ]", Some("flute"));
        assert!(cue_voice(&s).events.iter().any(|e| !e.lyrics.is_empty()));
    }

    #[test]
    fn accidentals_after_cues() {
        // The part's own notes, after a cue that wrote F♯ in the same bar.
        let own = |style: &str| -> Vec<Option<(i8, bool)>> {
            let src = format!("{style}#meter(4/4)\n#part(oboe)[ fs4 g a b ]\n#part(flute)[ #cue(@oboe)[r2] fs4 fs ]");
            let (s, d) = build(&src, Some("flute"));
            assert!(errors(&d).is_empty(), "{d:?}");
            let v = s.staves[0].voices.iter().find(|v| !v.cue).expect("the part's voice");
            v.events.iter().filter(|e| e.kind == EvKind::Note).flat_map(|e| e.heads.iter().map(|h| h.accidental.map(|a| (a, h.cautionary)))).collect()
        };
        // A reminder on the first F♯ only, shown by default.
        assert_eq!(own(""), [Some((1, false)), None]);
        assert_eq!(own("#set cautionary(after-cue: parentheses)\n"), [Some((1, true)), None]);
        assert_eq!(own("#set cautionary(after-cue: none)\n"), [None, None]);
        // Cue notes do not remind each other.
        let (s, _) = build("#part(oboe)[ fs4 g fs a ]\n#part(flute)[ #cue(@oboe)[R] ]", Some("flute"));
        let acc: Vec<_> = cue_voice(&s).events.iter().filter(|e| e.kind == EvKind::Note).map(|e| e.heads[0].accidental).collect();
        assert_eq!(acc, [Some(1), None, None, None]);
    }

    #[test]
    fn cue_direction_and_label() {
        // A low cue over a resting part points its stems down, label below.
        let (s, d) = build("#part(cello)[ c,4 d e f ]\n#part(violin)[ #cue(@cello)[R] ]", Some("violin"));
        assert!(errors(&d).is_empty(), "{d:?}");
        let v = cue_voice(&s);
        assert!(v.events.iter().filter(|e| e.kind == EvKind::Note).all(|e| e.stem == Some(Dir::Down)));
        let first = v.events.iter().find(|e| e.kind == EvKind::Note).unwrap();
        assert_eq!(first.cue_label, Some(("Vc.".to_string(), false)));
        // `label-placement: above` keeps it above.
        let (s, _) = build("#part(cello)[ c,4 d e f ]\n#part(violin)[ #cue(@cello, label-placement: above)[R] ]", Some("violin"));
        assert!(cue_voice(&s).events[0].cue_label.as_ref().unwrap().1);
        // A high cue goes up.
        let (s, _) = build("#part(oboe)[ c''4 d e f ]\n#part(violin)[ #cue(@oboe)[R] ]", Some("violin"));
        assert!(cue_voice(&s).events.iter().filter(|e| e.kind == EvKind::Note).all(|e| e.stem == Some(Dir::Up)));
    }

    fn label_of(src: &str, part: &str) -> Option<String> {
        let (s, d) = build(src, Some(part));
        assert!(errors(&d).is_empty(), "{d:?}");
        cue_voice(&s).events.iter().find_map(|e| e.cue_label.as_ref().map(|l| l.0.clone()))
    }

    #[test]
    fn cue_label_pitch_and_octave() {
        let src = "#part(clarinet-eb)[ c''1 ]\n#part(horn)[ c''1 ]\n#part(piccolo)[ c'''1 ]\n#part(contrabassoon)[ c1 ]
#part(oboe)[ #cue(@XX)[R] ]";
        // Pitch left out by default, and added back on request.
        assert_eq!(label_of(&src.replace("XX", "clarinet-eb"), "oboe").as_deref(), Some("Cl."));
        assert_eq!(label_of(&src.replace("XX", "clarinet-eb, label-pitch: on"), "oboe").as_deref(), Some("E♭ Cl."));
        assert_eq!(label_of(&src.replace("XX", "horn, label-pitch: on"), "oboe").as_deref(), Some("F Hn."));
        assert_eq!(label_of(&src.replace("XX", "horn, label: full"), "oboe").as_deref(), Some("Horn"));
        assert_eq!(label_of(&src.replace("XX", "horn, label: full, label-pitch: on"), "oboe").as_deref(), Some("Horn in F"));
        // Octave-transposing instruments, drawn as written, say so.
        assert_eq!(label_of(&src.replace("XX", "piccolo"), "oboe").as_deref(), Some("Picc. 8va"));
        assert_eq!(label_of(&src.replace("XX", "contrabassoon"), "oboe").as_deref(), Some("Cbsn. 8vb"));
        assert_eq!(label_of(&src.replace("XX", "contrabassoon, octave: 1"), "oboe").as_deref(), Some("Cbsn. 15mb"));
        assert_eq!(label_of(&src.replace("XX", "piccolo, label-octave: off"), "oboe").as_deref(), Some("Picc."));
        assert_eq!(label_of(&src.replace("XX", "piccolo, transpose: concert"), "oboe").as_deref(), Some("Picc."));
    }

    #[test]
    fn cue_end_label_and_clef_position() {
        let src = "#part(cello)[ c,1 | d ]\n#part(flute)[ #cue(@cello)[R] | c''1 ]";
        let (s, _) = build(src, Some("flute"));
        assert!(s.staves[0].voices[0].events.iter().all(|e| e.labels.is_empty()));
        assert!(s.staves[0].clefs_after.is_empty());
        let (s, d) = build(&src.replace("@cello)", "@cello, end-label: Play)"), Some("flute"));
        assert!(errors(&d).is_empty(), "{d:?}");
        let host = &s.staves[0].voices[0];
        assert_eq!(host.events.iter().find(|e| e.kind == EvKind::Note).unwrap().labels, vec!["Play".to_string()]);
        // Two cues before one entry label it once.
        let two = "#part(cello)[ c,1 | d | e ]\n#part(flute)[ #cue(@cello, end-label: Play)[R] | #cue(@cello, end-label: Play)[R] | c''1 ]";
        let (s, _) = build(two, Some("flute"));
        assert_eq!(s.staves[0].voices[0].events.iter().flat_map(|e| e.labels.clone()).collect::<Vec<_>>(), vec!["Play".to_string()]);
        let src2 = "#part(cello)[ c,1 | d | e ]\n#part(flute)[ c''1 | #cue(@cello, clef-position: after)[R] | c''1 ]";
        let (s, d) = build(src2, Some("flute"));
        assert!(errors(&d).is_empty(), "{d:?}");
        assert_eq!(s.staves[0].clefs_after, vec![Frac::int(1)]);
        let (_, d) = build(&src2.replace("after", "middle"), Some("flute"));
        assert!(errors(&d).iter().any(|m| m.contains("before or after")), "{d:?}");
    }

    #[test]
    fn cue_mistakes() {
        let (_, d) = build("#part(oboe)[ c1 ]\n#part(horn)[ #cue(@obeo)[R] ]", Some("horn"));
        assert!(errors(&d).iter().any(|m| m.contains("similar label exists: `#cue(@oboe)")), "{d:?}");
        let (_, d) = build("#part(oboe)[ #cue(@oboe)[R] ]", None);
        assert!(errors(&d).iter().any(|m| m.contains("cannot cue itself")), "{d:?}");
        let (doc, d, _) = crate::parser::parse("#part(oboe)[ c1 ]\n#part(horn)[ #cue(oboe)[R] ]");
        let _ = doc;
        assert!(errors(&d).iter().any(|m| m.contains("refer to the part with `@`: `#cue(@oboe)")), "{d:?}");
    }

    #[test]
    fn output_blocks_and_only() {
        let src = "#set info(title: [Suite])
#part(oboe)[ c1 #only(in: parts)[break] d1 ]
#part(horn)[ c1 | d1 ]
#set score(info: (subtitle: [Full score]), bar-numbers: (show: all))
#set part(page: (paper: \"a5\"))
#set part(@horn, info: (subtitle: [Horn in F]))";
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
        let (doc, mut d, sources) = crate::parser::parse("#part(oboe)[ c1 ]\n#set part(@oboe, @hron)");
        crate::check_outputs(&doc, &sources, &mut d);
        assert!(errors(&d).iter().any(|m| m.contains("`@hron`")), "{d:?}");
        assert_eq!(crate::part_scores(&doc), vec!["oboe"]);
    }

    /// Build with the parts template, as a shared part-score file is.
    fn build_template(src: &str, template: &str) -> (crate::model::Built, Vec<Diagnostic>) {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        crate::check_outputs(&doc, &sources, &mut diags);
        let opts = Options { template: Some(template.into()), ..Default::default() };
        let (doc, opts) = crate::for_output(&doc, &sources, &opts, &mut diags).expect("output");
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        let score = crate::model::build(&sources, &doc, &opts, &style, &mut diags);
        (score, diags)
    }

    #[test]
    fn hidden_parts_are_cued_but_not_shown() {
        let src = "#meter(4/4)
#part(flute1)[ R | #cue(@oboe)[R] ]
#part(flute2)[ c1 | d1 ]
#part(oboe)[ c4 d e f | g1 ]
#show @oboe: none";
        let (s, d) = build_template(src, "parts");
        assert!(errors(&d).is_empty(), "{d:?}");
        let labels: Vec<&str> = s.parts.iter().map(|p| p.handle.as_str()).collect();
        assert_eq!(labels, vec!["flute1", "flute2"]);
        assert_eq!(cue_names(&s), vec!["g5"]);
        // Hidden parts get no part score, and a full score leaves them out too.
        let (doc, _, _) = crate::parser::parse(src);
        assert_eq!(crate::part_scores(&doc), vec!["flute1", "flute2"]);
        let (full, _) = build(src, None);
        assert_eq!(full.parts.len(), 2);
        // A named part score always shows its player.
        let (ob, _) = build(src, Some("oboe"));
        assert_eq!(ob.parts.len(), 1);
        // In `#set score(…)`, only the full score hides it.
        let src = "#part(oboe)[ c1 ]\n#part(horn)[ #cue(@oboe)[ R1 ] ]\n#show score: it => { show @oboe: none; it }";
        let (full, _) = build(src, None);
        assert_eq!(full.parts.len(), 1);
        let (doc, _, _) = crate::parser::parse(src);
        assert_eq!(crate::part_scores(&doc), vec!["oboe", "horn"]);
    }

    #[test]
    fn no_clef_change_after_a_cue_that_ends_the_music() {
        let src = "#part(bass-guitar)[ d8 8 8 8 8 8 8 8 ]\n#part(drums)[ #cue(@bass-guitar)[ R ] ]";
        let (drums, d) = build(src, Some("drums"));
        assert!(errors(&d).is_empty(), "{d:?}");
        assert_eq!(cue_names(&drums).len(), 8);
        // Bass clef for the cue, and no percussion clef back after the last note.
        assert_eq!(drums.staves[0].clefs.len(), 1, "{:?}", drums.staves[0].clefs);
        // With music after the cue, the drums' own clef returns.
        let src = "#part(bass-guitar)[ d1 | R ]\n#part(drums)[ #cue(@bass-guitar)[ R ] | R ]";
        let (drums, _) = build(src, Some("drums"));
        assert_eq!(drums.staves[0].clefs.len(), 2, "{:?}", drums.staves[0].clefs);
        // The part's own notes inside the cue's brackets are warned about.
        let src = "#part(bass-guitar)[ d1 ]\n#part(drums)[ #cue(@bass-guitar)[ R | bd1 ] ]";
        let (_, d) = build(src, Some("drums"));
        assert_eq!(d.iter().filter(|d| d.code == crate::codes::W0020).count(), 1, "{d:?}");
        let (_, d) = build(src, None);
        assert_eq!(d.iter().filter(|d| d.code == crate::codes::W0020).count(), 1, "{d:?}");
        let src = "#part(bass-guitar)[ d1 ]\n#part(drums)[ #cue(@bass-guitar)[ R ] | bd1 ]";
        let (_, d) = build(src, Some("drums"));
        assert!(d.iter().all(|d| d.code != crate::codes::W0020), "{d:?}");
    }

    #[test]
    fn hidden_part_in_full_score_warns() {
        let src = "#part(bass-guitar)[ d1 ]\n#part(drums)[ #cue(@bass-guitar)[ R ] ]\n#show @bass-guitar: none";
        let w = |src: &str| crate::engrave(src, &Options::default()).unwrap().diagnostics.iter().filter(|d| d.code == crate::codes::W0019).count();
        assert_eq!(w(src), 1);
        assert_eq!(w(&format!("#set layout(template: \"parts\")\n{src}")), 0);
        assert_eq!(w(&format!("#set cues(in-score: on)\n{src}")), 0);
        assert_eq!(w(&src.replace("#show @bass-guitar: none", "#show score: it => { show @bass-guitar: none; it }")), 0);
        let opts = Options { part: Some("drums".into()), ..Default::default() };
        assert!(crate::engrave(src, &opts).unwrap().diagnostics.iter().all(|d| d.code != crate::codes::W0019));
    }

    #[test]
    fn hidden_part_mistakes() {
        let (_, d) = build_template("#part(oboe)[ c1 ]\n#part(fl)[ c1 ]\n#show @obo: none", "parts");
        assert!(errors(&d).iter().any(|m| m.contains("no part is labelled `@obo`")), "{d:?}");
        let (_, d, _) = crate::parser::parse("#part(oboe)[ c1 #show @oboe: none\n d1 ]");
        assert!(errors(&d).iter().any(|m| m.contains("hidden from a whole output")), "{d:?}");
        let (_, d, _) = crate::parser::parse("#part(oboe)[ c1 ]\n#show @oboe: upper");
        assert!(errors(&d).iter().any(|m| m.contains("can only be hidden")), "{d:?}");
        let e = crate::engrave("#part(oboe)[ c1 ]\n#show @oboe: none", &Options::default()).unwrap_err();
        assert!(e.iter().any(|d| d.code == "E0118"), "{e:?}");
    }

    #[test]
    fn duplicate_labels() {
        let (_, d) = build("#part(violin)[ c1 ]\n#part(violin)[ c1 ]", None);
        assert!(errors(&d).iter().any(|m| m.contains("`violin1` … `violin2`")), "{d:?}");
        let (_, d, _) = crate::parser::parse("#part(<violin>)[ c1 ]");
        assert!(errors(&d).iter().any(|m| m.contains("without angle brackets; help: write the label bare: `#part(violin)")), "{d:?}");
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
