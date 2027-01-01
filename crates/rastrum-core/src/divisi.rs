//! Divisi: a section splits into two or more lines (`#divisi[ … ][ … ]`).
//!
//! Following Gould (*Behind Bars*, "Divisi") and Dorico, a passage is
//! notated in one of three ways:
//!
//! * **chords** – the divisions share a rhythm: one stem per chord, on the
//!   section's staff, marked `div.` (`div. a 3` for three).
//! * **voices** – two lines that keep clear of each other: the first stems
//!   up, the second stems down, on the section's staff.
//! * **staves** – one staff per division. The number of staves changes only
//!   at a system break: a system that holds any of the passage shows the
//!   divided staves from its start to its end, and the music before and
//!   after the divisi in that system is written on every staff.
//!
//! `auto` chooses from the music. Solo divisions are labelled `solo`, the
//! rest of the section `gli altri`, and `tutti` marks where everyone plays
//! together again (`unis.` after a divisi without a solo).
//!
//! A part with divisi on separate staves gets, after its own staff, one
//! staff per division (as many as its largest divisi on staves needs). The
//! own staff carries the undivided music, with the other passages as chords
//! or voices; each divided staff carries the undivided music and its
//! division of every passage. Layout shows one or the other per system (see
//! [`crate::model::Part::divided_staves`]).

use std::collections::HashMap;

use crate::ast::{DivisiMode, Span};
use crate::model::{bar_index, decompose, measure_index, BarCount, Dir, DivisiPassage, DivisiSrc, EvKind, Event, Hairpin, Line, Measure, Part, Staff, TextLine, Tuplet, VLine, Voice};
use crate::pitch::Frac;
use crate::style::Style;

/// A passage being worked out: its divisions' events, by (voice, event).
pub(crate) struct Passage {
    src: DivisiSrc,
    /// Per division: the events it holds, in order.
    divs: Vec<Vec<(usize, usize)>>,
    mode: DivisiMode,
}

pub fn apply(parts: &mut [Part], staves: &mut Vec<Staff>, measures: &[Measure], style: &Style, warn: &mut dyn FnMut(Span, String)) {
    if staves.iter().all(|s| s.divisi_src.is_empty()) {
        return;
    }
    let old = std::mem::take(staves);
    for (pi, part) in parts.iter_mut().enumerate() {
        let range = part.staves.clone();
        let first = staves.len();
        let has = old[range.clone()].iter().any(|s| !s.divisi_src.is_empty());
        if has && range.len() == 1 && old[range.start].tab.is_none() {
            let (new, passages, merged) = split(&old[range.start], measures, style, warn);
            part.divisi_merged = merged;
            for mut s in new {
                s.part = pi;
                staves.push(s);
            }
            part.divisi = passages;
        } else {
            for s in &old[range.clone()] {
                for d in &s.divisi_src {
                    warn(d.span, "divisi splits a one-staff part: in a part with several staves its divisions are drawn as voices".into());
                }
                let mut s = s.clone();
                s.divisi_src.clear();
                for v in &mut s.voices {
                    v.divisi = None;
                }
                staves.push(s);
            }
        }
        part.staves = first..staves.len();
    }
}

/// Is voice `v` one of the music voices that every divided staff repeats?
fn is_music(v: &Voice) -> bool {
    !v.cue && v.dyn_line.is_none() && v.chords.is_none() && v.ossia.is_none()
}

/// The written pitches of an event, in semitones.
fn semis(e: &Event) -> impl Iterator<Item = i32> + '_ {
    e.heads.iter().map(|h| h.pitch.semitones())
}

/// The rhythm of a division: (time, duration, is a note, in a tuplet).
fn rhythm(st: &Staff, div: &[(usize, usize)]) -> Vec<(Frac, Frac, bool, bool)> {
    div.iter()
        .map(|&(v, i)| &st.voices[v].events[i])
        .filter(|e| e.kind != EvKind::Skip)
        .map(|e| (e.time, e.dur, e.is_note(), e.tuplet.is_some()))
        .collect()
}

/// The divisions never cross: each one's notes are at or below those of the
/// one above wherever they sound together.
fn no_crossing(st: &Staff, divs: &[Vec<(usize, usize)>]) -> bool {
    for w in divs.windows(2) {
        for &(va, ia) in &w[0] {
            let a = &st.voices[va].events[ia];
            if !a.is_note() {
                continue;
            }
            let Some(lo) = semis(a).min() else { continue };
            for &(vb, ib) in &w[1] {
                let b = &st.voices[vb].events[ib];
                if b.is_note() && b.time < a.end() && a.time < b.end() && semis(b).max().is_some_and(|hi| hi > lo) {
                    return false;
                }
            }
        }
    }
    true
}

/// Choose how a passage is notated.
fn choose(st: &Staff, p: &DivisiSrc, divs: &[Vec<(usize, usize)>], style: &Style, warn: &mut dyn FnMut(Span, String)) -> DivisiMode {
    let asked = p.spec.mode.or_else(|| DivisiMode::parse(&style.divisi.mode)).unwrap_or(DivisiMode::Auto);
    let n = divs.len();
    let r0 = rhythm(st, &divs[0]);
    let single = divs.iter().flatten().all(|&(v, i)| st.voices[v].events[i].heads.len() <= 1);
    let crossing = !no_crossing(st, divs);
    let chordable = p.spec.solo.is_empty() && single && !crossing && divs.iter().all(|d| rhythm(st, d) == r0) && r0.iter().any(|x| x.2);
    let auto = |chords: bool| {
        if chords && n <= style.divisi.max_chord_notes.max(2) as usize {
            DivisiMode::Chords
        } else if n == 2 && !crossing {
            DivisiMode::Voices
        } else {
            DivisiMode::Staves
        }
    };
    match asked {
        DivisiMode::Auto => auto(chordable),
        DivisiMode::Chords if !chordable => {
            let why = if !p.spec.solo.is_empty() {
                "a solo division cannot share a chord with the section"
            } else if !single {
                "its divisions already have chords"
            } else if crossing {
                "its divisions cross"
            } else {
                "its divisions have different rhythms"
            };
            let alt = auto(false);
            warn(p.span, format!("this divisi cannot be chords: {why}; it is drawn as {}", alt.name()));
            alt
        }
        m => m,
    }
}

/// Events covering `from..to` that hold nothing (spacers) or rests, split
/// at measure and bar boundaries.
fn fill(st: &Staff, measures: &[Measure], from: Frac, to: Frac, kind: EvKind, span: Span) -> Vec<Event> {
    let mut out = vec![];
    let mut t = from;
    while t < to && !measures.is_empty() {
        let mi = measure_index(measures, t);
        let m = &measures[mi];
        let bi = bar_index(&st.bars, t);
        let mut end = (m.start + m.len).min(to);
        if let Some(b) = st.bars.get(bi) {
            end = end.min(b.end());
        }
        if end <= t {
            break;
        }
        let pieces = if kind == EvKind::Skip { vec![(0, 0, end - t)] } else { decompose(end - t) };
        let mut at = t;
        for (log, dots, d) in pieces {
            let mut e = Event::new(at, d, log, dots, kind, span);
            e.measure = mi;
            e.bar = bi;
            e.scope = st.scope_at(at).unwrap_or(0);
            out.push(e);
            at = at + d;
        }
        t = end;
    }
    out
}

/// A voice being assembled from the events of a staff's voices.
#[derive(Default)]
pub(crate) struct Out {
    voice: Voice,
    /// (source voice, source event) → event here.
    map: HashMap<(usize, usize), usize>,
    /// Each event's source, if it has one.
    from: Vec<Option<(usize, usize)>>,
}

impl Out {
    pub(crate) fn push(&mut self, src: Option<(usize, usize)>, e: Event) -> usize {
        let i = self.voice.events.len();
        if let Some(s) = src {
            self.map.insert(s, i);
        }
        self.from.push(src);
        self.voice.events.push(e);
        i
    }
    pub(crate) fn copy(&mut self, st: &Staff, src: (usize, usize)) -> usize {
        let e = st.voices[src.0].events[src.1].clone();
        self.push(Some(src), e)
    }
    pub(crate) fn end(&self) -> Frac {
        self.voice.events.last().map_or(Frac::ZERO, |e| e.end())
    }
    /// Carry over the spans of the source voices whose ends are both here.
    pub(crate) fn finish(mut self, st: &Staff) -> Voice {
        let map = &self.map;
        let get = |v: usize, i: usize| map.get(&(v, i)).copied();
        let out = &mut self.voice;
        for (vi, v) in st.voices.iter().enumerate() {
            for &(a, b) in &v.slurs {
                if let (Some(x), Some(y)) = (get(vi, a), get(vi, b)) {
                    if x < y && !out.slurs.contains(&(x, y)) {
                        out.slurs.push((x, y));
                    }
                }
            }
            for h in &v.hairpins {
                if let (Some(x), Some(y)) = (get(vi, h.start), get(vi, h.end)) {
                    if x < y && !out.hairpins.iter().any(|o| o.start == x && o.end == y) {
                        out.hairpins.push(Hairpin { start: x, end: y, ..h.clone() });
                    }
                }
            }
            for l in &v.lines {
                if let (Some(x), Some(y)) = (get(vi, l.start), get(vi, l.end)) {
                    if x <= y && !out.lines.iter().any(|o| o.start == x && o.end == y && o.spec == l.spec) {
                        out.lines.push(Line { start: x, end: y, ..l.clone() });
                    }
                }
            }
            for l in &v.vlines {
                if let Some(x) = get(vi, l.at) {
                    if !out.vlines.iter().any(|o| o.at == x) {
                        out.vlines.push(VLine { at: x, ..l.clone() });
                    }
                }
            }
            for l in &v.text_lines {
                if let (Some(x), Some(y)) = (get(vi, l.start), get(vi, l.end)) {
                    if x <= y {
                        out.text_lines.push(TextLine { start: x, end: y, ..l.clone() });
                    }
                }
            }
            for t in &v.tuplets {
                let mapped: Vec<usize> = (t.first..=t.last).filter_map(|i| get(vi, i)).collect();
                let whole = mapped.len() == t.last - t.first + 1 && mapped.windows(2).all(|w| w[1] == w[0] + 1);
                if whole && !out.tuplets.iter().any(|o| o.first == mapped[0]) {
                    out.tuplets.push(Tuplet { first: mapped[0], last: *mapped.last().unwrap(), ..t.clone() });
                }
            }
            if self.from.iter().flatten().any(|s| s.0 == vi) {
                for c in &v.counts {
                    if !out.counts.iter().any(|o: &BarCount| o.start == c.start && o.end == c.end) {
                        out.counts.push(c.clone());
                    }
                }
            }
        }
        // Tuplet and lyric references by index.
        let tuplets: Vec<(usize, usize)> = out.tuplets.iter().map(|t| (t.first, t.last)).collect();
        for (i, e) in out.events.iter_mut().enumerate() {
            e.tuplet = tuplets.iter().position(|&(f, l)| i >= f && i <= l).filter(|_| e.tuplet.is_some());
            let src = self.from[i];
            for l in e.lyrics.iter_mut().flatten() {
                l.extend_until = match (l.extend_until, src) {
                    (Some(x), Some((vi, _))) => map.get(&(vi, x)).copied(),
                    _ => None,
                };
            }
        }
        self.voice
    }
}

/// A division's label in the music: `solo`, `gli altri`, or none.
fn division_label(p: &DivisiSrc, d: usize, style: &Style) -> Option<String> {
    if p.spec.solo.is_empty() {
        None
    } else if p.spec.solo.contains(&(d + 1)) {
        Some(style.divisi.solo_label.clone())
    } else {
        Some(style.divisi.others_label.clone())
    }
}

/// The name of each division's staff, after the part's name.
/// Which division each divided staff shows: solo divisions first.
fn staff_order(p: &DivisiSrc) -> Vec<usize> {
    let (mut solo, others): (Vec<usize>, Vec<usize>) = (0..p.divisions).partition(|d| p.spec.solo.contains(&(d + 1)));
    solo.extend(others);
    solo
}

/// The name of each divided staff (in staff order), after the part's name.
fn staff_names(p: &DivisiSrc, style: &Style) -> Vec<String> {
    let solos = p.spec.solo.len();
    let sections = p.divisions - solos.min(p.divisions);
    let mut section_no = 0;
    let mut solo_no = 0;
    (0..p.divisions)
        .map(|d| {
            if p.spec.solo.contains(&(d + 1)) {
                solo_no += 1;
                if solos > 1 { format!("{} {solo_no}", style.divisi.solo_label) } else { style.divisi.solo_label.clone() }
            } else {
                section_no += 1;
                if solos > 0 && sections == 1 { style.divisi.others_label.clone() } else { section_no.to_string() }
            }
        })
        .collect()
}

/// The text where the section divides, on one staff.
fn split_label(p: &DivisiSrc, before: usize, one_staff: bool, style: &Style) -> String {
    if let Some(l) = &p.spec.label {
        return l.clone();
    }
    // Back to two lines straight after a greater division: `div. a 2`.
    if one_staff && (p.divisions >= 3 || before > p.divisions) {
        style.divisi.count_label.replace("{n}", &p.divisions.to_string())
    } else {
        style.divisi.label.clone()
    }
}

/// The number of divisions of the passage right before passage `pi`, if
/// it ends where `pi` starts (else 0).
fn prev_divisions(passages: &[Passage], pi: usize) -> usize {
    match pi.checked_sub(1).map(|i| &passages[i]) {
        Some(q) if q.src.end == passages[pi].src.start => q.src.divisions,
        _ => 0,
    }
}

/// What marks the return to one line after a passage (Gould, "Divided string
/// ensemble"): `unis.` after equal divisions or solo and gli altri; `tutti`
/// where some players were silent (a section division with only rests);
/// `tutti, unis.` where, besides, the others were divided.
pub(crate) fn return_label(st: &Staff, p: &Passage, style: &Style) -> String {
    if p.src.spec.solo.is_empty() {
        return style.divisi.unison_label.clone();
    }
    let sections: Vec<usize> = (0..p.src.divisions).filter(|d| !p.src.spec.solo.contains(&(d + 1))).collect();
    let silent = sections.iter().any(|&d| !p.divs[d].iter().any(|&(v, i)| st.voices[v].events[i].is_note()));
    // Lines played, solos included: more than one is a division to undo.
    let playing = (0..p.src.divisions).filter(|&d| p.divs[d].iter().any(|&(v, i)| st.voices[v].events[i].is_note())).count();
    match (silent, playing > 1) {
        (true, true) => format!("{}, {}", style.divisi.tutti_label, style.divisi.unison_label),
        (true, false) => style.divisi.tutti_label.clone(),
        _ => style.divisi.unison_label.clone(),
    }
}

/// Put `label` on the first note of `events[from..]` (else its first event).
fn label_first(events: &mut [Event], from: usize, to: usize, label: String) {
    if from >= to.min(events.len()) {
        return;
    }
    let at = (from..to.min(events.len())).find(|&i| events[i].is_note()).unwrap_or(from);
    if !events[at].labels.contains(&label) {
        events[at].labels.push(label);
    }
}

/// Work out the divisi of a one-staff part: its own staff, then its divided
/// staves if any passage is on staves; and the passages as notated.
fn split(st: &Staff, measures: &[Measure], style: &Style, warn: &mut dyn FnMut(Span, String)) -> (Vec<Staff>, Vec<DivisiPassage>, Vec<Event>) {
    let mut merged = vec![];
    // ── gather each passage's divisions ──
    let mut passages: Vec<Passage> = vec![];
    for (pid, src) in st.divisi_src.iter().enumerate() {
        let (start, end) = (src.start, src.end);
        let mut divs: Vec<Vec<(usize, usize)>> = vec![vec![]; src.divisions];
        divs[0] = (0..st.voices[0].events.len()).filter(|&i| st.voices[0].events[i].time >= start && st.voices[0].events[i].time < end).map(|i| (0, i)).collect();
        for (vi, v) in st.voices.iter().enumerate() {
            if let Some((p, d)) = v.divisi {
                if p != pid {
                    continue;
                }
                let evs: Vec<usize> = (0..v.events.len()).filter(|&i| v.events[i].time >= start).collect();
                let reach = evs.last().map_or(start, |&i| v.events[i].end());
                if reach > end && end > start {
                    warn(src.span, format!("division {} lasts longer than the first; its music past the first's end is left out", d + 1));
                } else if reach < end {
                    warn(src.span, format!("division {} is shorter than the first; it is filled with rests", d + 1));
                }
                divs[d] = evs.into_iter().filter(|&i| v.events[i].time < end).map(|i| (vi, i)).collect();
            }
        }
        if end <= start || divs[0].is_empty() {
            continue;
        }
        let mode = choose(st, src, &divs, style, warn);
        passages.push(Passage { src: src.clone(), divs, mode });
    }
    passages.sort_by_key(|p| p.src.start);
    // Two passages may not overlap: a later one inside an earlier one is dropped.
    let mut last_end = Frac::ZERO;
    passages.retain(|p| {
        let ok = p.src.start >= last_end;
        if ok {
            last_end = p.src.end;
        }
        ok
    });

    let in_passage = |t: Frac| passages.iter().position(|p| t >= p.src.start && t < p.src.end);
    let staves_n = passages.iter().filter(|p| p.mode == DivisiMode::Staves).map(|p| p.src.divisions).max().unwrap_or(0);
    let voices_n = passages.iter().filter(|p| p.mode == DivisiMode::Voices).map(|p| p.src.divisions).max().unwrap_or(0);
    let others: Vec<usize> = (1..st.voices.len()).filter(|&vi| st.voices[vi].divisi.is_none()).collect();

    // A division's events, padded with rests to the passage's end.
    let division = |out: &mut Out, p: &Passage, d: usize, stem: Option<Option<Dir>>| -> (usize, usize) {
        let from = out.voice.events.len();
        for &src in &p.divs[d] {
            let i = out.copy(st, src);
            if let Some(s) = stem {
                out.voice.events[i].stem = s;
            }
        }
        let reach = out.end().max(p.src.start);
        for e in fill(st, measures, reach, p.src.end, EvKind::Rest, Span::default()) {
            out.push(None, e);
        }
        (from, out.voice.events.len())
    };

    // ── the section's own staff ──
    let mut main = Out::default();
    let mut after_labels: Vec<(usize, String)> = vec![];
    // Where each passage ends, and the label for the return on the section's
    // own staff (none after a divisi on staves: the system after it is
    // marked at its start).
    let ends: Vec<(Frac, Option<String>)> = passages
        .iter()
        .map(|p| (p.src.end, (p.mode != DivisiMode::Staves).then(|| return_label(st, p, style))))
        .collect();
    let mut done = vec![false; passages.len()];
    let mut lower: Vec<Out> = (1..voices_n.max(1)).map(|_| Out::default()).collect();
    for i in 0..st.voices[0].events.len() {
        let t = st.voices[0].events[i].time;
        match in_passage(t) {
            Some(pi) if !done[pi] => {
                done[pi] = true;
                let p = &passages[pi];
                match p.mode {
                    DivisiMode::Chords => {
                        let from = main.voice.events.len();
                        for (k, &src) in p.divs[0].iter().enumerate() {
                            let mut e = st.voices[src.0].events[src.1].clone();
                            let mut also = vec![];
                            for d in &p.divs[1..] {
                                let Some(&o) = d.iter().filter(|&&(v, j)| st.voices[v].events[j].kind != EvKind::Skip).nth(rank(st, &p.divs[0], k)) else { continue };
                                let other = &st.voices[o.0].events[o.1];
                                if other.time != e.time {
                                    continue;
                                }
                                for h in &other.heads {
                                    if !e.heads.iter().any(|x| x.written == h.written) {
                                        e.heads.push(h.clone());
                                    }
                                }
                                e.sounding.extend(other.sounding.iter().cloned());
                                for t in &other.techniques {
                                    if !e.techniques.iter().any(|x| x.0 == t.0) {
                                        e.techniques.push(t.clone());
                                    }
                                }
                                for a in &other.arts {
                                    if !e.arts.contains(a) {
                                        e.arts.push(*a);
                                    }
                                }
                                crate::tweak::merge_marks(&mut e.tweaks, &other.tweaks);
                                also.push(o);
                            }
                            e.heads.sort_by_key(|h| (h.pos, h.written.alter));
                            let at = main.push(Some(src), e);
                            for o in also {
                                merged.push(st.voices[o.0].events[o.1].clone());
                                main.map.insert(o, at);
                            }
                        }
                        let to = main.voice.events.len();
                        label_first(&mut main.voice.events, from, to, split_label(&p.src, prev_divisions(&passages, pi), true, style));
                    }
                    DivisiMode::Voices => {
                        let n = p.src.divisions;
                        let dir = |d: usize| if d == 0 { Some(Dir::Up) } else if d == n - 1 { Some(Dir::Down) } else { None };
                        let (from, to) = division(&mut main, p, 0, Some(dir(0)));
                        match division_label(&p.src, 0, style) {
                            Some(l) => label_first(&mut main.voice.events, from, to, l),
                            None => label_first(&mut main.voice.events, from, to, split_label(&p.src, prev_divisions(&passages, pi), true, style)),
                        }
                        for (k, out) in lower.iter_mut().enumerate() {
                            let d = k + 1;
                            let reach = out.end();
                            for e in fill(st, measures, reach, p.src.start, EvKind::Skip, Span::default()) {
                                out.push(None, e);
                            }
                            if d < n {
                                let (from, to) = division(out, p, d, Some(dir(d)));
                                if let Some(l) = division_label(&p.src, d, style) {
                                    label_first(&mut out.voice.events, from, to, l);
                                }
                            } else {
                                for e in fill(st, measures, p.src.start, p.src.end, EvKind::Skip, Span::default()) {
                                    out.push(None, e);
                                }
                            }
                        }
                    }
                    DivisiMode::Staves | DivisiMode::Auto => {
                        // Never shown: a system that holds it shows the divided staves.
                        division(&mut main, p, 0, None);
                    }
                }
            }
            Some(_) => {}
            None => {
                let at = main.copy(st, (0, i));
                if let Some((_, Some(l))) = ends.iter().rev().find(|(end, _)| *end <= t) {
                    after_labels.push((at, l.clone()));
                }
            }
        }
    }
    let mark_returns = |out: &mut Out, marks: &[(usize, String)]| {
        let ends: Vec<(Frac, ())> = ends.iter().map(|e| (e.0, ())).collect();
        // `unis.` (or `tutti`) on the first note after each passage.
        let mut seen: Vec<Frac> = vec![];
        for (at, l) in marks {
            let e = &out.voice.events[*at];
            let end = ends.iter().rev().find(|(end, _)| *end <= e.time).map(|x| x.0).unwrap();
            if seen.contains(&end) || !e.is_note() {
                continue;
            }
            seen.push(end);
            if !out.voice.events[*at].labels.contains(l) {
                out.voice.events[*at].labels.push(l.clone());
            }
        }
    };
    mark_returns(&mut main, &after_labels);

    let mut own = st.clone();
    own.divisi_src.clear();
    own.voices = vec![main.finish(st)];
    own.voices.extend(lower.into_iter().map(|o| o.finish(st)));
    for &vi in &others {
        let mut v = st.voices[vi].clone();
        v.divisi = None;
        own.voices.push(v);
    }
    let mut out = vec![own];

    // ── the divided staves ──
    for k in 0..staves_n {
        let mut o = Out::default();
        let mut done = vec![false; passages.len()];
        for i in 0..st.voices[0].events.len() {
            let t = st.voices[0].events[i].time;
            match in_passage(t) {
                Some(pi) if !done[pi] => {
                    done[pi] = true;
                    let p = &passages[pi];
                    // Solo divisions take the top staves (Gould: soloists at the
                    // top of their section).
                    let order = staff_order(&p.src);
                    let d = order[k.min(p.src.divisions - 1)];
                    let (from, to) = division(&mut o, p, d, None);
                    // Sung divisions without words of their own take the
                    // first division's, where a note starts with one there.
                    if d > 0 && st.verses > 0 {
                        for e in &mut o.voice.events[from..to] {
                            if e.is_note() && e.lyrics.iter().all(|l| l.is_none()) {
                                if let Some(&(v, j)) = p.divs[0].iter().find(|&&(v, j)| st.voices[v].events[j].time == e.time && st.voices[v].events[j].is_note()) {
                                    e.lyrics = st.voices[v].events[j].lyrics.iter().map(|l| l.clone().map(|mut l| { l.extend_until = None; l })).collect();
                                }
                            }
                        }
                    }
                    // Divided staves are marked at system starts (layout),
                    // not where the music divides.
                }
                Some(_) => {}
                None => {
                    o.copy(st, (0, i));
                }
            }
        }
        let mut s = st.clone();
        s.divisi = Some(k);
        s.divisi_src.clear();
        s.voices = vec![o.finish(st)];
        for &vi in &others {
            let v = &st.voices[vi];
            // Every staff repeats the other voices and dynamics; the
            // first keeps cues and chord symbols.
            if v.ossia.is_none() && (k == 0 || is_music(v) || v.dyn_line.is_some()) {
                let mut v = v.clone();
                v.divisi = None;
                s.voices.push(v);
            }
        }
        for v in &mut s.voices {
            if k > 0 {
                for e in &mut v.events {
                    e.chord_symbol = None;
                }
            }
        }
        out.push(s);
    }

    let notated = passages
        .iter()
        .map(|p| {
            let names = staff_names(&p.src, style);
            let names = staff_order(&p.src).into_iter().map(|d| names[d].clone()).collect();
            DivisiPassage { start: p.src.start, end: p.src.end, mode: p.mode, divisions: p.src.divisions, names, unison: return_label(st, p, style), solo: !p.src.spec.solo.is_empty(), span: p.src.span }
        })
        .collect();
    (out, notated, merged)
}

/// The position of event `k` of a division among its events that are not
/// spacers.
fn rank(st: &Staff, div: &[(usize, usize)], k: usize) -> usize {
    div[..k].iter().filter(|&&(v, i)| st.voices[v].events[i].kind != EvKind::Skip).count()
}

#[cfg(test)]
mod tests {
    use crate::ast::DivisiMode;
    use crate::model::{Dir, EvKind, Score};
    use crate::{engrave, Options};

    fn build(src: &str) -> (crate::model::Built, Vec<crate::Diagnostic>) {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let opts = Options::default();
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        let s = crate::model::build(&sources, &doc, &opts, &style, &mut diags);
        (s, diags)
    }

    fn labels(s: &Score, si: usize, vi: usize) -> Vec<String> {
        s.staves[si].voices[vi].events.iter().flat_map(|e| e.labels.clone()).collect()
    }

    #[test]
    fn same_rhythm_becomes_chords() {
        let (s, d) = build("#part(violin1)[ c'4 d e f | #divisi[ e4 f g a ][ c4 d e f ] | g1 ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        assert_eq!(s.parts[0].divisi[0].mode, DivisiMode::Chords);
        assert_eq!(s.staves.len(), 1);
        let bar2: Vec<_> = s.staves[0].voices[0].events.iter().filter(|e| e.measure == 1).collect();
        assert_eq!(bar2.len(), 4);
        assert!(bar2.iter().all(|e| e.heads.len() == 2));
        assert_eq!(labels(&s, 0, 0), ["div.", "unis."]);
    }

    #[test]
    fn independent_lines_become_voices() {
        let (s, _) = build("#part(violin1)[ c'4 d e f | #divisi[ e4 f g a ][ c2 d ] | g1 ]");
        assert_eq!(s.parts[0].divisi[0].mode, DivisiMode::Voices);
        assert_eq!(s.staves.len(), 1);
        let st = &s.staves[0];
        assert!(st.voices.len() >= 2);
        let up: Vec<_> = st.voices[0].events.iter().filter(|e| e.measure == 1).collect();
        assert!(up.iter().all(|e| e.stem == Some(Dir::Up)));
        let down: Vec<_> = st.voices[1].events.iter().filter(|e| e.measure == 1 && e.is_note()).collect();
        assert_eq!(down.len(), 2);
        assert!(down.iter().all(|e| e.stem == Some(Dir::Down)));
        // The other voice is spacers before.
        assert!(st.voices[1].events.iter().filter(|e| e.measure == 0).all(|e| e.kind == EvKind::Skip));
    }

    #[test]
    fn crossing_or_many_lines_go_on_staves() {
        let (s, _) = build("#part(violin1)[ c'4 d e f | #divisi[ e4 f g a ][ c2 d ][ g,1 ][ e1 ] | g'1 ]");
        assert_eq!(s.parts[0].divisi[0].mode, DivisiMode::Staves);
        // The own staff and four divided staves.
        assert_eq!(s.staves.len(), 5);
        assert_eq!(s.parts[0].staves, 0..5);
        for k in 0..4 {
            let st = &s.staves[1 + k];
            assert_eq!(st.divisi, Some(k));
            // The undivided music is on every staff, before and after.
            let notes = st.voices[0].events.iter().filter(|e| e.is_note()).count();
            assert!(notes >= 5, "staff {k}: {notes}");
            assert_eq!(st.voices[0].events.first().unwrap().heads[0].pitch.name(), s.staves[0].voices[0].events[0].heads[0].pitch.name());
        }
        // Divided staves are marked at system starts, by layout.
        assert!(labels(&s, 1, 0).is_empty());
        assert!(labels(&s, 2, 0).is_empty());
    }

    #[test]
    fn solo_divisions_are_labelled() {
        // The solo staff goes on top, whichever division it is.
        let (s, _) = build("#part(violin1)[ c'1 | #divisi(solo: 2, mode: staves)[ e4 f g a ][ c2 d ] | g1 ]");
        assert_eq!(s.parts[0].divisi[0].names, ["solo", "gli altri"]);
        assert_eq!(s.staves[1].voices[0].events.iter().filter(|e| e.measure == 1).count(), 2);
        // Solo and gli altri join again in unison.
        assert_eq!(s.parts[0].divisi[0].unison, "unis.");
        let (s, _) = build("#part(violin1)[ c'1 | #divisi(solo: 1)[ e4 f g a ][ c2 d ] | g1 ]");
        assert_eq!(labels(&s, 0, 0), ["solo", "unis."]);
        assert_eq!(labels(&s, 0, 1), ["gli altri"]);
    }

    #[test]
    fn tutti_after_silent_players() {
        // The others rest while the soloist plays: `tutti` at the return.
        let (s, _) = build("#part(violin1)[ c'1 | #divisi(solo: 1)[ e4 f g a ][ R ] | g1 ]");
        assert_eq!(s.parts[0].divisi[0].unison, "tutti");
        assert!(labels(&s, 0, 0).contains(&"tutti".to_string()));
        // … and divided: `tutti, unis.`
        let (s, _) = build("#part(violin1)[ c'1 | #divisi(solo: 1)[ e4 f g a ][ R ][ c,2 d ] | g'1 ]");
        assert_eq!(s.parts[0].divisi[0].unison, "tutti, unis.");
    }

    #[test]
    fn back_to_two_lines_is_div_a_2() {
        let (s, _) = build("#part(violin1)[ #divisi[ g'2 a ][ e2 f ][ c2 d ] | #divisi[ g2 a ][ e2 f ] | c1 ]");
        assert_eq!(labels(&s, 0, 0), ["div. a 3", "div. a 2", "unis."]);
    }

    #[test]
    fn chords_need_one_rhythm() {
        let (s, d) = build("#part(violin1)[ #divisi(mode: chords)[ c'4 d e f ][ a2 b ] ]");
        assert!(d.iter().any(|d| d.code == "W0021"));
        assert_eq!(s.parts[0].divisi[0].mode, DivisiMode::Voices);
    }

    #[test]
    fn divided_staves_appear_from_a_system_start() {
        // Eight bars, a divisi on staves in bar 6: the systems that hold it
        // show the two divided staves and not the section's own.
        let src = "#set layout(bars-per-system: 4)\n#part(violin1)[ c'1 | d | e | f | g | #divisi(mode: staves)[ a1 ][ f1 ] | g | c |. ]\n#part(cello)[ c,1 | d | e | f | g | a | g | c |. ]";
        let out = engrave(src, &Options::default()).unwrap();
        assert_eq!(out.systems.len(), 2);
        assert_eq!(out.systems[0].staves.iter().filter(|y| y.is_finite()).count(), 2);
        assert_eq!(out.systems[1].staves.iter().filter(|y| y.is_finite()).count(), 3);
        let labels = |i: usize| out.systems[i].texts.iter().filter(|t| t.role == "label").map(|t| t.text.clone()).collect::<Vec<_>>();
        assert!(labels(0).is_empty());
        assert_eq!(labels(1), ["div."]);
    }

    #[test]
    fn several_staves_part_keeps_voices() {
        let (s, d) = build("#part(piano)[ #staff[ #divisi[ c'2 d ][ a2 b ] ] #staff[ c,1 ] ]");
        assert!(d.iter().any(|d| d.code == "W0021"));
        assert_eq!(s.staves.len(), 2);
        assert!(s.parts[0].divisi.is_empty());
    }
}
