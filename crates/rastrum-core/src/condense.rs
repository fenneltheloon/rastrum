//! Condensing: several players of the same instrument share one staff.
//!
//! Each bar of a condensed group is engraved in one of these modes, chosen by
//! comparing the players' music in that bar (following common orchestral
//! practice, as in Dorico's condensing):
//!
//! * **rest** – nobody plays: one set of rests.
//! * **solo** – one player plays: their music alone, labelled `1.` / `2.` when
//!   the player changes.
//! * **unison** – all players play the same notes: one line, labelled `a2` only
//!   straight after a solo (`condense.unison-labels`).
//! * **chords** – same rhythm, different pitches: chords on shared stems.
//! * **voices** – independent lines: player 1 stems up, player 2 stems down.
//!
//! Lines of spacers (`#dynamics[ … ]`, `#chords[ … ]`) are not voices: they come
//! along with their player's music. Where two players share a bar but their
//! dynamics disagree, the bar is in two voices, with the first player's
//! dynamics above the staff and the second's below (Gould, p. 323: dynamics
//! of independent lines go at the stem end of each part).
//!
//! Groups of more than two players are condensed only when every bar fits one
//! of the first four modes (or has at most two active players).

use std::collections::HashMap;

use crate::ast::DynPlace;
use crate::model::{Dir, EvKind, Event, Hairpin, Line, Part, Score, Staff, Tuplet, VLine, Voice};
use crate::pitch::Frac;
use crate::style::Style;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Rest,
    Solo(usize),
    Unison,
    Chord,
    Voices(usize, usize),
}

pub fn condense(score: &mut Score, style: &Style) {
    let groups = find_groups(score, style);
    if groups.iter().all(|g| g.len() < 2) {
        return;
    }
    let old_parts = std::mem::take(&mut score.parts);
    let old_staves = std::mem::take(&mut score.staves);
    let mut done = vec![false; old_parts.len()];
    for pi in 0..old_parts.len() {
        if done[pi] {
            continue;
        }
        let group = groups.iter().find(|g| g.first() == Some(&pi)).cloned().unwrap_or_else(|| vec![pi]);
        let merged = if group.len() > 1 { merge(&old_parts, &old_staves, &group, style, score.measures.len(), score.concert) } else { None };
        let new_index = score.parts.len();
        match merged {
            Some((mut part, mut staff)) => {
                for &g in &group {
                    done[g] = true;
                }
                staff.part = new_index;
                part.staves = score.staves.len()..score.staves.len() + 1;
                score.staves.push(staff);
                score.parts.push(part);
            }
            None => {
                done[pi] = true;
                let p = &old_parts[pi];
                let first = score.staves.len();
                for st in &old_staves[p.staves.clone()] {
                    let mut st = st.clone();
                    st.part = new_index;
                    score.staves.push(st);
                }
                let mut p = p.clone();
                p.staves = first..score.staves.len();
                score.parts.push(p);
            }
        }
    }
}

/// Groups of part indices to condense (each sorted by score order).
fn find_groups(score: &Score, style: &Style) -> Vec<Vec<usize>> {
    let cs = &style.condense;
    let parts = &score.parts;
    let mut used = vec![false; parts.len()];
    let mut groups: Vec<Vec<usize>> = vec![];
    // Explicit groups first.
    for g in &cs.groups {
        let mut idx: Vec<usize> = g
            .iter()
            .filter_map(|id| {
                parts.iter().enumerate().position(|(i, p)| {
                    !used[i] && (p.name == *id || p.short == *id || p.instrument.id == id.as_str() || i.to_string() == *id)
                })
            })
            .collect();
        idx.sort();
        idx.dedup();
        if idx.len() > 1 {
            for &i in &idx {
                used[i] = true;
            }
            groups.push(idx);
        }
    }
    if !cs.pair_same_instruments {
        return groups;
    }
    // Runs of the same instrument.
    let excluded = |p: &Part| {
        let fam = format!("{:?}", p.family).to_lowercase();
        cs.exclude_families.iter().any(|f| f.eq_ignore_ascii_case(&fam) || (f == "plucked-strings" && fam == "pluckedstrings"))
    };
    let mut i = 0;
    while i < parts.len() {
        if used[i] || excluded(&parts[i]) || parts[i].staves.len() != 1 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < parts.len() && !used[j + 1] && parts[j + 1].instrument.id == parts[i].instrument.id && parts[j + 1].staves.len() == 1 {
            j += 1;
        }
        let run: Vec<usize> = (i..=j).collect();
        if run.len() > 1 {
            let max = cs.max_players.max(2) as usize;
            if run.len() == 4 && parts[i].instrument.id == "horn" && cs.horn_pairing.replace(' ', "") == "1.3,2.4" {
                groups.push(vec![run[0], run[2]]);
                groups.push(vec![run[1], run[3]]);
            } else {
                for chunk in run.chunks(max) {
                    groups.push(chunk.to_vec());
                }
            }
        }
        i = j + 1;
    }
    groups
}

fn measure_events(v: &Voice, m: usize) -> Vec<usize> {
    v.events.iter().enumerate().filter(|(_, e)| e.measure == m).map(|(i, _)| i).collect()
}

fn rhythm(v: &Voice, idx: &[usize]) -> Vec<(Frac, Frac, bool, Option<usize>)> {
    idx.iter()
        .filter(|&&i| v.events[i].kind != EvKind::Skip)
        .map(|&i| {
            let e = &v.events[i];
            (e.time, e.dur, e.kind == EvKind::Note, e.tuplet.map(|_| 1))
        })
        .collect()
}

fn pitches(v: &Voice, idx: &[usize]) -> Vec<Vec<i32>> {
    idx.iter().map(|&i| v.events[i].heads.iter().map(|h| h.written.semitones()).collect()).collect()
}

/// Merge the parts of `group` into one part with one staff, or `None` if the
/// music cannot be condensed.
fn merge(parts: &[Part], staves: &[Staff], group: &[usize], style: &Style, nmeasures: usize, concert: bool) -> Option<(Part, Staff)> {
    // One notation staff each. A tab staff is one player's hands: two players'
    // fret numbers would land on the same strings, so tab alone is never
    // shared, and a linked tab staff is left out of a shared staff.
    let mut players: Vec<&Staff> = vec![];
    for &p in group {
        let mut notation = staves[parts[p].staves.clone()].iter().filter(|s| s.tab.is_none());
        players.push(notation.next()?);
        if notation.next().is_some() {
            return None;
        }
    }
    // Strung alike: with another tuning or capo, the written notes of one
    // player are not the other's.
    let strung = |p: usize| parts[p].frets.as_ref().map(|f| (&f.tunings, &f.capos));
    if group.iter().any(|&p| strung(p) != strung(group[0])) {
        return None;
    }
    let bar_starts: Vec<Frac> = players[0].bars.iter().map(|b| b.start).collect();
    if players.iter().any(|s| s.bars.iter().map(|b| b.start).collect::<Vec<_>>() != bar_starts) {
        return None;
    }
    // Octave lines added for one player are not the other's: read in place,
    // then chosen again for the shared staff.
    let players: Vec<Staff> = players
        .into_iter()
        .map(|s| {
            let mut s = s.clone();
            crate::clefs::without_lines(&mut s);
            s
        })
        .collect();
    // Each player's music, and the lines of spacers beside it.
    let (mut voices, mut lines): (Vec<&Voice>, Vec<Vec<&Voice>>) = (vec![], vec![]);
    for s in &players {
        let (music, beside) = music_and_lines(s)?;
        voices.push(music);
        lines.push(beside);
    }
    let marks: Vec<Marks> = voices.iter().zip(&lines).map(|(v, l)| Marks::of(v, l)).collect();

    // Choose a mode per measure.
    let mut modes = vec![];
    // Bars where the players' dynamics disagree.
    let mut disagree = vec![];
    for m in 0..nmeasures {
        let idx: Vec<Vec<usize>> = voices.iter().map(|v| measure_events(v, m)).collect();
        let playing: Vec<usize> = (0..voices.len()).filter(|&p| idx[p].iter().any(|&i| voices[p].events[i].kind == EvKind::Note)).collect();
        let span = idx[0].first().zip(idx[0].last()).map(|(&a, &b)| (voices[0].events[a].time, voices[0].events[b].end()));
        let differ = span.is_some_and(|(from, to)| playing.iter().enumerate().any(|(k, &a)| playing[k + 1..].iter().any(|&b| marks[a].disagree(&marks[b], from, to))));
        disagree.push(differ);
        let mode = match playing.len() {
            0 => Mode::Rest,
            1 => Mode::Solo(playing[0]),
            n => {
                let r0 = rhythm(voices[playing[0]], &idx[playing[0]]);
                let same_rhythm = playing.iter().all(|&p| rhythm(voices[p], &idx[p]) == r0) && n == voices.len() && !differ;
                let p0 = pitches(voices[playing[0]], &idx[playing[0]]);
                if same_rhythm && playing.iter().all(|&p| pitches(voices[p], &idx[p]) == p0) {
                    Mode::Unison
                } else if same_rhythm && style.condense.chords && no_crossing(&voices, &idx, &playing) {
                    Mode::Chord
                } else if n == 2 {
                    Mode::Voices(playing[0], playing[1])
                } else {
                    return None;
                }
            }
        };
        modes.push(mode);
    }

    let labels: Vec<String> = group.iter().enumerate().map(|(k, &p)| player_number(&parts[p].name).unwrap_or(k + 1).to_string()).collect();
    let mut out = vec![Voice::default(), Voice::default()];
    // (player, src event) → (dst voice, dst event)
    let mut map: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    let mut prev_label: Option<String> = None;
    let mut after_some = false;
    for (m, mode) in modes.iter().enumerate() {
        let idx: Vec<Vec<usize>> = voices.iter().map(|v| measure_events(v, m)).collect();
        let Some(&first) = idx[0].first() else { continue };
        let m_start = voices[0].events[first].time;
        let m_end = idx[0].last().map(|&i| voices[0].events[i].end()).unwrap_or(m_start);
        let (label, primary, secondary): (Option<String>, usize, Option<usize>) = match *mode {
            Mode::Rest => (None, 0, None),
            Mode::Solo(p) => (style.condense.player_labels.then(|| format!("{}.", labels[p])), p, None),
            Mode::Unison => (Some(unison_label(&style.condense.unison_label, labels.len())), 0, None),
            Mode::Chord => (Some(labels.join(".") + "."), 0, None),
            // Two of three or more: which two.
            Mode::Voices(a, b) if labels.len() > 2 => (style.condense.player_labels.then(|| format!("{}.{}.", labels[a], labels[b])), a, Some(b)),
            Mode::Voices(a, b) => (Some(labels.join(".") + "."), a, Some(b)),
        };
        // Copy the primary player's events into voice 0.
        let mut first_copied = None;
        for &i in &idx[primary] {
            let mut e = voices[primary].events[i].clone();
            e.stem = if secondary.is_some() { Some(Dir::Up) } else { None };
            if secondary.is_some() && disagree[m] {
                e.dyn_above = Some(true);
            }
            if *mode == Mode::Chord {
                for (p, pidx) in idx.iter().enumerate() {
                    if p == primary {
                        continue;
                    }
                    if let Some(&j) = pidx.iter().find(|&&j| voices[p].events[j].time == e.time) {
                        let other = &voices[p].events[j];
                        for h in &other.heads {
                            if !e.heads.iter().any(|x| x.written == h.written) {
                                e.heads.push(h.clone());
                            }
                        }
                        take_dynamics(&mut e, other);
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
                        map.insert((p, j), (0, out[0].events.len()));
                    }
                }
                e.heads.sort_by_key(|h| h.pos);
            }
            map.insert((primary, i), (0, out[0].events.len()));
            first_copied.get_or_insert(out[0].events.len());
            out[0].events.push(e);
        }
        if *mode == Mode::Unison {
            for (p, pidx) in idx.iter().enumerate() {
                for (k, &j) in pidx.iter().enumerate() {
                    if p != primary {
                        if let Some(&(_, d)) = idx[primary].get(k).and_then(|&pi| map.get(&(primary, pi))) {
                            map.insert((p, j), (0, d));
                            take_dynamics(&mut out[0].events[d], &voices[p].events[j]);
                        }
                    }
                }
            }
        }
        // Voice 1: the second player, or an invisible spacer.
        match secondary {
            Some(b) => {
                for &i in &idx[b] {
                    let mut e = voices[b].events[i].clone();
                    e.stem = Some(Dir::Down);
                    // The same dynamic is printed once.
                    if disagree[m] {
                        e.dyn_above = Some(false);
                    } else if let Some(a) = out[0].events.iter().rev().find(|x| x.time == e.time) {
                        let keep: Vec<bool> = e.dynamics.iter().map(|d| !a.dynamics.contains(d)).collect();
                        let mut k = keep.iter();
                        e.dynamics.retain(|_| *k.next().unwrap());
                        if e.dynamic_spans.len() == keep.len() {
                            let mut k = keep.iter();
                            e.dynamic_spans.retain(|_| *k.next().unwrap());
                        }
                    }
                    map.insert((b, i), (1, out[1].events.len()));
                    out[1].events.push(e);
                }
            }
            None => {
                let mut s = Event::new(m_start, m_end - m_start, 1, 0, EvKind::Skip, Default::default());
                s.measure = m;
                s.bar = voices[0].events[first].bar;
                out[1].events.push(s);
            }
        }
        // Labels say which players play when some rest. When all play, the
        // staff's name says so; only one line straight after such a passage
        // would read as going on with fewer players, so it is marked `a2`.
        if *mode != Mode::Rest {
            let some_rest = matches!(mode, Mode::Solo(_)) || matches!(mode, Mode::Voices(..)) && labels.len() > 2;
            let changed = match (&label, &prev_label) {
                (Some(l), Some(p)) => l != p,
                (Some(_), None) => some_rest || *mode == Mode::Unison,
                _ => false,
            };
            let show = changed
                && match style.condense.unison_labels.as_str() {
                    _ if some_rest => true,
                    "always" => true,
                    "never" => false,
                    _ => *mode == Mode::Unison && after_some && prev_label.is_some(),
                };
            if let (true, Some(l), Some(fc)) = (show, &label, first_copied) {
                out[0].events[fc].labels.push(l.clone());
            }
            after_some = some_rest;
            prev_label = label;
        }
    }

    // Spans: keep those whose ends land in the same voice.
    for (p, v) in voices.iter().enumerate() {
        for &(a, b) in &v.slurs {
            if let (Some(&(va, ea)), Some(&(vb, eb))) = (map.get(&(p, a)), map.get(&(p, b))) {
                if va == vb && ea < eb && !out[va].slurs.contains(&(ea, eb)) {
                    out[va].slurs.push((ea, eb));
                }
            }
        }
        for h in &v.hairpins {
            if let (Some(&(va, ea)), Some(&(vb, eb))) = (map.get(&(p, h.start)), map.get(&(p, h.end))) {
                if va == vb && ea < eb && !out[va].hairpins.iter().any(|x| x.start == ea && x.end == eb) {
                    out[va].hairpins.push(Hairpin { start: ea, end: eb, cresc: h.cresc, span: h.span, look: h.look.clone() });
                }
            }
        }
        for l in &v.lines {
            if let (Some(&(va, ea)), Some(&(vb, eb))) = (map.get(&(p, l.start)), map.get(&(p, l.end))) {
                if va == vb && ea <= eb && !out[va].lines.iter().any(|x| x.start == ea && x.end == eb && x.spec == l.spec) {
                    out[va].lines.push(Line { start: ea, end: eb, spec: l.spec.clone(), span: l.span });
                }
            }
        }
        for l in &v.vlines {
            if let Some(&(va, ea)) = map.get(&(p, l.at)) {
                if !out[va].vlines.iter().any(|x| x.at == ea) {
                    out[va].vlines.push(VLine { at: ea, spec: l.spec.clone(), span: l.span });
                }
            }
        }
        for (ti, t) in v.tuplets.iter().enumerate() {
            let mapped: Vec<(usize, usize)> = (t.first..=t.last).filter_map(|i| map.get(&(p, i)).copied()).collect();
            if mapped.len() != t.last - t.first + 1 || mapped.iter().any(|m| m.0 != mapped[0].0) {
                continue;
            }
            let dv = mapped[0].0;
            let (f, l) = (mapped[0].1, mapped.last().unwrap().1);
            if out[dv].tuplets.iter().any(|x| x.first == f) {
                continue;
            }
            let nt = out[dv].tuplets.len();
            out[dv].tuplets.push(Tuplet { num: t.num, den: t.den, first: f, last: l, span: t.span });
            for e in &mut out[dv].events[f..=l] {
                if e.tuplet.is_some() {
                    e.tuplet = Some(nt);
                }
            }
            let _ = ti;
        }
    }
    // Events whose tuplet was not carried over lose their tuplet reference.
    for v in &mut out {
        let valid: Vec<(usize, usize)> = v.tuplets.iter().map(|t| (t.first, t.last)).collect();
        for (i, e) in v.events.iter_mut().enumerate() {
            if e.tuplet.is_some() && !valid.iter().any(|&(f, l)| i >= f && i <= l) {
                e.tuplet = None;
            }
        }
    }

    // The lines of spacers, after the music.
    for (p, beside) in lines.iter().enumerate() {
        for line in beside {
            if let Some(v) = shared_line(line, p, &modes, &disagree, &out) {
                out.push(v);
            }
        }
    }

    let base = &parts[group[0]];
    let nums = labels.join(".");
    let name = format!("{} {}", strip_number(&base.name), nums);
    let short = format!("{} {}", strip_number(&base.short), nums);
    let mut staff = players[0].clone();
    staff.voices = out;
    crate::clefs::choose_again(&mut staff, base, concert, style);
    Some((Part { name, short, ..base.clone() }, staff))
}

/// The label of a unison of `n` players: `a2` for two, `a3` for three.
fn unison_label(label: &str, n: usize) -> String {
    label.strip_suffix('2').map_or(label.to_string(), |a| format!("{a}{n}"))
}

/// A dynamic that only one player has holds for the others.
fn take_dynamics(e: &mut Event, other: &Event) {
    if e.dynamics.is_empty() {
        e.dynamics = other.dynamics.clone();
        e.dynamic_spans = other.dynamic_spans.clone();
    }
}

/// A staff's one voice of music and its lines of spacers, or `None` if it has
/// several voices of music.
fn music_and_lines(staff: &Staff) -> Option<(&Voice, Vec<&Voice>)> {
    let is_line = |v: &Voice| v.dyn_line.is_some() || v.chords.is_some() || v.events.iter().all(|e| e.kind == EvKind::Skip);
    let mut music = staff.voices.iter().enumerate().filter(|(_, v)| !is_line(v)).map(|(i, _)| i);
    let main = music.next().unwrap_or(0);
    if music.next().is_some() {
        return None;
    }
    let lines = staff.voices.iter().enumerate().filter(|(i, _)| *i != main).map(|(_, v)| v).collect();
    Some((staff.voices.get(main)?, lines))
}

/// A player's dynamics and hairpins, on notes and in dynamics lines.
struct Marks<'a> {
    dynamics: Vec<(Frac, &'a [String])>,
    /// Start, end, crescendo.
    hairpins: Vec<(Frac, Frac, bool)>,
}

impl<'a> Marks<'a> {
    fn of(music: &'a Voice, lines: &[&'a Voice]) -> Self {
        let voices = || std::iter::once(music).chain(lines.iter().copied());
        Marks {
            dynamics: voices().flat_map(|v| &v.events).filter(|e| !e.dynamics.is_empty()).map(|e| (e.time, e.dynamics.as_slice())).collect(),
            hairpins: voices().flat_map(|v| v.hairpins.iter().map(|h| hairpin_times(v, h))).collect(),
        }
    }

    /// Do the marks of two players contradict each other between `from` and
    /// `to`? A mark that only one of them has holds for both.
    fn disagree(&self, other: &Marks, from: Frac, to: Frac) -> bool {
        let here = |t: Frac| t >= from && t < to;
        let inside = |a: &Marks, b: &Marks| a.dynamics.iter().any(|(t, _)| here(*t) && b.hairpins.iter().any(|h| h.0 < *t && *t < h.1));
        self.dynamics.iter().any(|(t, d)| here(*t) && other.dynamics.iter().any(|(u, e)| t == u && d != e))
            || inside(self, other)
            || inside(other, self)
            || self.hairpins.iter().any(|a| a.0 < to && a.1 > from && other.hairpins.iter().any(|b| b.0 < to && b.1 > from && a != b && a.0 < b.1 && b.0 < a.1))
    }
}

fn hairpin_times(v: &Voice, h: &Hairpin) -> (Frac, Frac, bool) {
    (v.events[h.start].time, v.events[h.end].time, h.cresc)
}

/// Player `p`'s line of spacers for the shared staff: without the bars where
/// the player's music is not shown, and without what is already on the staff
/// (`out`). `None` if nothing is left of it.
fn shared_line(line: &Voice, p: usize, modes: &[Mode], disagree: &[bool], out: &[Voice]) -> Option<Voice> {
    let shown = |m: usize| match modes.get(m) {
        Some(Mode::Solo(q)) => p == *q,
        Some(Mode::Voices(a, b)) => p == *a || p == *b,
        _ => true,
    };
    // Both players' dynamics are printed in full, on either side.
    let apart = |m: usize| disagree.get(m) == Some(&true) && matches!(modes.get(m), Some(Mode::Voices(..)));
    let mut v = line.clone();
    for e in &mut v.events {
        if !shown(e.measure) {
            let mut blank = Event::new(e.time, e.dur, e.log, e.dots, EvKind::Skip, e.span);
            (blank.measure, blank.bar, blank.tuplet) = (e.measure, e.bar, e.tuplet);
            *e = blank;
            continue;
        }
        let printed: Vec<&Event> = out.iter().flat_map(|o| &o.events).filter(|x| x.time == e.time).collect();
        if apart(e.measure) {
            if line.dyn_line.is_none_or(|place| place == DynPlace::Auto) {
                e.dyn_above = Some(matches!(modes[e.measure], Mode::Voices(a, _) if a == p));
            }
        } else if printed.iter().any(|x| x.dynamics == e.dynamics) {
            e.dynamics.clear();
            e.dynamic_spans.clear();
        }
        e.texts.retain(|t| !printed.iter().any(|x| x.texts.iter().any(|u| u.text == t.text)));
        if printed.iter().any(|x| x.chord_symbol == e.chord_symbol) {
            e.chord_symbol = None;
        }
        if printed.iter().any(|x| x.pedal == e.pedal) {
            e.pedal = None;
        }
    }
    let starts = |i: usize| shown(line.events[i].measure);
    let time = |v: &Voice, i: usize| v.events[i].time;
    v.hairpins.retain(|h| {
        let t = hairpin_times(line, h);
        starts(h.start) && (apart(line.events[h.start].measure) || !out.iter().any(|o| o.hairpins.iter().any(|x| hairpin_times(o, x) == t)))
    });
    v.lines.retain(|l| {
        let t = (time(line, l.start), time(line, l.end));
        starts(l.start) && !out.iter().any(|o| o.lines.iter().any(|x| x.spec == l.spec && (time(o, x.start), time(o, x.end)) == t))
    });
    v.text_lines.retain(|l| starts(l.start) && !out.iter().any(|o| o.text_lines.iter().any(|x| x.label == l.label && time(o, x.start) == time(line, l.start))));
    v.vlines.retain(|l| starts(l.at));
    v.counts.retain(|n| !out.iter().any(|o| o.counts.iter().any(|x| (x.start, x.end) == (n.start, n.end))));
    let spans = v.hairpins.len() + v.lines.len() + v.text_lines.len() + v.vlines.len() + v.counts.len();
    let marked = |e: &Event| {
        !(e.dynamics.is_empty() && e.texts.is_empty() && e.labels.is_empty() && e.arts.is_empty() && e.drawbars.is_empty()) || e.chord_symbol.is_some() || e.pedal.is_some() || e.harp_pedals.is_some()
    };
    (spans > 0 || v.events.iter().any(marked)).then_some(v)
}

/// The players' pitches never cross (each player at or below the previous).
fn no_crossing(voices: &[&Voice], idx: &[Vec<usize>], playing: &[usize]) -> bool {
    for w in playing.windows(2) {
        let (a, b) = (w[0], w[1]);
        for (&i, &j) in idx[a].iter().zip(idx[b].iter()) {
            let lo_a = voices[a].events[i].heads.iter().map(|h| h.written.semitones()).min();
            let hi_b = voices[b].events[j].heads.iter().map(|h| h.written.semitones()).max();
            if let (Some(x), Some(y)) = (lo_a, hi_b) {
                if y > x {
                    return false;
                }
            }
        }
    }
    true
}

fn player_number(name: &str) -> Option<usize> {
    name.rsplit(' ').next()?.trim_end_matches('.').parse().ok()
}

fn strip_number(name: &str) -> String {
    match name.rsplit_once(' ') {
        Some((head, tail)) if tail.trim_end_matches('.').parse::<usize>().is_ok() => head.to_string(),
        _ => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use crate::{engrave, Options};
    use serde_json::json;

    fn condensed(src: &str) -> crate::model::Score {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let opts = Options { style: json!({"condense.enabled": true}), ..Default::default() };
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        crate::model::build(&sources, &doc, &opts, &style, &mut diags)
    }

    #[test]
    fn pairs_merge_with_modes() {
        let s = condensed(
            "#part(horn1, name: \"Horn 1\")[ c4 d e f | g1 | c4 d e f | R | ]\n\
             #part(horn2, name: \"Horn 2\")[ c4 d e f | R  | a,4 b c d | e1 | ]\n\
             #part(trumpet)[ c1 | d | e | f | ]",
        );
        assert_eq!(s.parts.len(), 2);
        assert_eq!(s.parts[0].name, "Horn 1.2");
        let v0 = &s.staves[0].voices[0];
        // Only the solos are labelled.
        let labels: Vec<_> = v0.events.iter().flat_map(|e| e.labels.clone()).collect();
        assert_eq!(labels, vec!["1.", "2."]);
        // Chords in bar 3: two heads per event.
        let bar3: Vec<_> = v0.events.iter().filter(|e| e.measure == 2).collect();
        assert!(bar3.iter().all(|e| e.heads.len() == 2));
    }

    #[test]
    fn independent_lines_become_voices() {
        let s = condensed("#part(flute1, name: \"Flute 1\")[ c'4 d e f ]\n#part(flute2, name: \"Flute 2\")[ a2 g ]");
        assert_eq!(s.staves.len(), 1);
        assert_eq!(s.staves[0].voices[1].events.len(), 2);
        assert!(s.staves[0].voices[1].events.iter().all(|e| e.stem == Some(crate::model::Dir::Down)));
    }

    /// The dynamics on the first staff: (time in quarters, dynamic, side).
    fn dynamics(s: &crate::model::Score) -> Vec<(f64, String, Option<bool>)> {
        let mut all: Vec<_> = s.staves[0].voices.iter().flat_map(|v| &v.events).flat_map(|e| e.dynamics.iter().map(|d| (e.time.f64() * 4.0, d.clone(), e.dyn_above))).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all
    }

    fn flutes(one: &str, two: &str) -> crate::model::Score {
        condensed(&format!("#part(flute1, name: \"Flute 1\")[ {one} ]\n#part(flute2, name: \"Flute 2\")[ {two} ]"))
    }

    #[test]
    fn lines_of_spacers_are_not_voices() {
        let d = |t: f64, s: &str, side| (t, s.to_string(), side);
        let hairpins = |s: &crate::model::Score| s.staves[0].voices.iter().map(|v| v.hairpins.len()).sum::<usize>();
        // The same line for both players is printed once.
        let line = "#dynamics[ 2-p 2-< | 1-f ]";
        let s = flutes(&format!("{line} c1 | d1"), &format!("{line} c1 | d1"));
        assert_eq!((s.staves.len(), hairpins(&s)), (1, 1));
        assert_eq!(dynamics(&s), [d(0.0, "p", None), d(4.0, "f", None)]);
        // One player's line holds for both, and the same mark on a note and in a line is one mark.
        let s = flutes(&format!("{line} c1 | d1"), "c1-p | d1-f");
        assert_eq!((s.staves.len(), hairpins(&s)), (1, 1));
        assert_eq!(dynamics(&s).len(), 2);
        let s = flutes("c1 | d1", "c1-p | b1-f");
        assert_eq!(dynamics(&s).len(), 2);
        // Only the marks of the player shown in a solo bar.
        let s = flutes("#dynamics[ 1-p | 1-f ] c1 | R", "#dynamics[ 1-mf | 1-f ] R | d1");
        assert_eq!(dynamics(&s), [d(0.0, "p", None), d(4.0, "f", None)]);
        // Chord symbols and voices of spacers do not count either.
        assert_eq!(flutes("#chords[ C 1 ] c1", "c1").staves.len(), 1);
        assert_eq!(flutes("#voices[ c1 ][ s1 ]", "c1").staves.len(), 1);
        // Two voices of music still do.
        assert_eq!(flutes("#voices[ e1 ][ c1 ]", "c1").staves.len(), 2);
    }

    #[test]
    fn labels_when_all_play() {
        let labels = |set: &str, one: &str, two: &str| -> Vec<String> {
            let s = condensed(&format!("{set}\n#part(flute1)[ {one} ]\n#part(flute2)[ {two} ]"));
            assert_eq!(s.staves.len(), 1);
            s.staves[0].voices[0].events.iter().flat_map(|e| e.labels.clone()).collect()
        };
        let always = "#set condense(unison-labels: always)";
        let never = "#set condense(unison-labels: never)";
        // Unison, chord, unison: the staff's name says that both play.
        let (one, two) = ("c1 | e | c", "c1 | c | c");
        assert!(labels("", one, two).is_empty());
        assert_eq!(labels(always, one, two), ["a2", "1.2.", "a2"]);
        // One line after a solo would read as the solo going on, across rests too.
        let (one, two) = ("c1 | R | c", "R | R | c1");
        assert_eq!(labels("", one, two), ["1.", "a2"]);
        assert_eq!(labels(never, one, two), ["1."]);
        // Two notes after a solo speak for themselves.
        assert_eq!(labels("", "c1 | e | c", "R | c1 | c"), ["1."]);
        // Three players: which two play.
        let s = condensed("#set condense(max-players: 3)\n#part(flute1)[ e1 | c ]\n#part(flute2)[ R | c1 ]\n#part(flute3)[ c1 | c ]");
        let all: Vec<String> = s.staves[0].voices[0].events.iter().flat_map(|e| e.labels.clone()).collect();
        assert_eq!(all, ["1.3.", "a3"]);
    }

    #[test]
    fn dynamics_that_disagree_go_on_either_side() {
        let d = |t: f64, s: &str, side| (t, s.to_string(), side);
        for (one, two) in [("#dynamics[ 1-p | 1-f ] c1 | d1", "#dynamics[ 1-mf | 1-f ] c1 | d1"), ("c1-p | d1-f", "c1-mf | d1-f")] {
            let s = flutes(one, two);
            assert_eq!(dynamics(&s), [d(0.0, "p", Some(true)), d(0.0, "mf", Some(false)), d(4.0, "f", None)], "{one}");
            assert_eq!(s.staves[0].voices[1].events[0].kind, crate::model::EvKind::Note);
        }
        let s = flutes("#dynamics[ 2-< 2-f ] c1", "#dynamics[ 2-> 2-p ] c1");
        assert_eq!(s.staves[0].voices.iter().map(|v| v.hairpins.len()).sum::<usize>(), 2);
        // Three players who disagree keep their staves.
        let s = condensed(
            "#set condense(max-players: 3)\n#part(flute1)[ #dynamics[ 1-p ] c1 ]\n#part(flute2)[ #dynamics[ 1-f ] c1 ]\n#part(flute3)[ c1 ]",
        );
        assert_eq!(s.staves.len(), 3);
    }

    #[test]
    fn fretted_parts_share_notation_only() {
        let two = |tab: &str, more: &str| {
            condensed(&format!(
                "{more}\n#part(guitar1, name: \"Guitar 1\")[ {tab} e4 g b e ]\n#part(guitar2, name: \"Guitar 2\")[ {tab} c4 e g c ]"
            ))
        };
        let group = "#set condense(groups: [[\"Guitar 1\", \"Guitar 2\"]])";
        // Notation is shared as for any instrument; tab never is.
        assert_eq!(two("#tab(show: notation)", "").staves.len(), 1);
        assert_eq!(two("#tab(show: tab)", "").staves.len(), 2);
        assert_eq!(two("#tab(show: tab)", group).staves.len(), 2);
        // Linked staves stay as they are, unless asked: then without the tab.
        assert_eq!(two("", "").staves.len(), 4);
        let s = two("", group);
        assert_eq!((s.parts.len(), s.staves.len()), (1, 1));
        assert!(s.staves[0].tab.is_none());
        // Players with different tunings or capos do not share a staff.
        let s = condensed("#part(guitar1)[ #tab(show: notation) e4 g b e ]\n#part(guitar2)[ #tab(show: notation) #capo(fret: 2) e4 g b e ]");
        assert_eq!(s.staves.len(), 2);
    }

    #[test]
    fn strings_are_not_condensed() {
        let s = condensed("#part(violin1)[ c1 ]\n#part(violin2)[ c1 ]");
        assert_eq!(s.staves.len(), 2);
        let out = engrave("#set condense(enabled: true)\n#part(violin1)[ c1 ]\n#part(violin2)[ c1 ]", &Options::default()).unwrap();
        assert_eq!(out.systems[0].staves.len(), 2);
    }
}
