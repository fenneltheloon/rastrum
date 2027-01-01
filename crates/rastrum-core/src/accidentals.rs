//! Which accidentals are printed, and which notes get cautionary ones.
//!
//! The rules follow the `accidentals`, `cautionary`, `modernist` and
//! `second-viennese` style groups. One staff is processed at a time, or with
//! `accidentals.scope: instrument` all the staves of an instrument together,
//! in time order across their voices: grace notes before the notes they lead
//! to, and a trill's upper note right after the note that carries the trill.
//!
//! Two maps drive every rule. `seen` holds, for each staff position (diatonic
//! index, so one octave), the last alteration written there in the current
//! bar and where it came from; `prev` holds the positions the previous bar
//! left altered against its key. Under common practice `seen` is also the
//! accidental state that decides which accidentals are required.
//!
//! A tied note is the note before it going on, so it prints no accidental, and
//! over a barline none lasts beyond it (Gould, p. 80): the next note at that
//! position shows its own, or is reminded of the tied one's as if that had
//! been in the bar before. `cautionary.tied` prints them after a barline.
//!
//! A key change in the middle of a bar starts the accidental state afresh,
//! like a barline: the new signature replaces what was written before it.
//! What was altered before it, and the letters the change altered, are
//! remembered for `cautionary.mid-bar-key-change`.

use std::collections::{HashMap, HashSet};

use crate::ast::Articulation;
use crate::instruments::ClefKind;
use crate::model::{EvKind, Event, Head, Staff};
use crate::pitch::{Key, Pitch};
use crate::style::Style;

/// How a cautionary is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Caution {
    None,
    Paren,
    Show,
}

impl Caution {
    fn parse(s: &str) -> Caution {
        match s {
            "show" => Caution::Show,
            "parentheses" => Caution::Paren,
            _ => Caution::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    Common,
    Viennese,
    /// Modernist; `true` when accidentals persist to the end of the bar.
    Modernist(bool),
}

/// What wrote an alteration at a position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Note,
    Grace,
    Trill,
    /// A cue note (another part's notes, drawn small): `cautionary.after-cue`.
    Cue,
}

#[derive(Clone, Copy, Debug)]
struct Mark {
    pitch: Pitch,
    /// The voice, numbered across the staves processed together.
    voice: usize,
    /// The staff, among the staves processed together.
    staff: usize,
    src: Source,
    /// An accidental was printed for it.
    shown: bool,
    /// Order of the note on the staff, to look at what was played after it.
    seq: usize,
    /// The clef and octave line it was written in.
    read: (ClefKind, i8),
}

struct Settings {
    rule: Rule,
    archaic: bool,
    trill_key_interval: bool,
    other_octave: Caution,
    next_bar: Caution,
    next_bar_other_octave: Caution,
    next_bar_first: Caution,
    restate: bool,
    after_grace: Caution,
    after_trill: Caution,
    after_cue: Caution,
    /// A note written with an accidental in the markup: `cautionary.written`.
    written: Caution,
    /// A note tied over a barline: `cautionary.tied`.
    tied: Caution,
    key_change: Caution,
    mid_bar_key_change: Caution,
    restate_after_cancellation: bool,
    after_enharmonic: bool,
    augmented_diminished: Caution,
    /// Melodic intervals reach back over the barline.
    augmented_diminished_across_bars: bool,
    suppress_other_voices: bool,
    /// Modernist: restate a note repeated straight away.
    immediate_always: bool,
    /// Modernist / Second Viennese: restate repeats within a beamed group.
    beamed_always: bool,
    /// Second Viennese: restate repeats anywhere in the bar.
    bar_always: bool,
    cancel_conflicting: bool,
    same_octave: Caution,
}

impl Settings {
    fn new(style: &Style) -> Settings {
        let c = &style.cautionary;
        let m = &style.modernist;
        let rule = match style.accidentals.duration.as_str() {
            "second-viennese" => Rule::Viennese,
            "modernist" => Rule::Modernist(m.persist == "bar"),
            _ => Rule::Common,
        };
        let mut s = Settings {
            rule,
            archaic: style.accidentals.double_cancellation == "archaic",
            trill_key_interval: style.accidentals.trill_key_interval,
            other_octave: Caution::parse(&c.other_octave),
            next_bar: Caution::parse(&c.next_bar),
            next_bar_other_octave: Caution::parse(&c.next_bar_other_octave),
            next_bar_first: Caution::parse(&c.next_bar_first),
            restate: c.restate,
            after_grace: Caution::parse(&c.after_grace),
            after_trill: Caution::parse(&c.after_trill),
            after_cue: Caution::parse(&c.after_cue),
            written: Caution::parse(&c.written),
            tied: Caution::parse(&c.tied),
            key_change: Caution::parse(&c.key_change),
            mid_bar_key_change: Caution::parse(&c.mid_bar_key_change),
            restate_after_cancellation: c.restate_after_cancellation,
            after_enharmonic: c.after_enharmonic,
            augmented_diminished: Caution::parse(&c.augmented_diminished),
            augmented_diminished_across_bars: c.augmented_diminished_across_bars,
            suppress_other_voices: c.suppress_other_voices,
            immediate_always: true,
            beamed_always: true,
            bar_always: true,
            cancel_conflicting: false,
            same_octave: Caution::None,
        };
        s.apply_rule(style);
        s
    }

    /// The rule for bars without a meter and cadenzas, which have few
    /// barlines to cancel an accidental (Gould, p. 87): it lasts for its
    /// note, for the same note straight after it and in its beamed group.
    fn without_meter(style: &Style) -> Settings {
        let mut s = Settings::new(style);
        if s.rule == Rule::Common && style.free_meter.accidentals != "bar" {
            s.rule = Rule::Modernist(false);
            s.other_octave = Caution::None;
            s.same_octave = Caution::Show;
            s.immediate_always = false;
            s.beamed_always = false;
            s.cancel_conflicting = true;
        }
        s
    }

    /// The settings that depend on the duration rule.
    fn apply_rule(&mut self, style: &Style) {
        let s = self;
        let (m, v) = (&style.modernist, &style.second_viennese);
        match s.rule {
            Rule::Common => {}
            Rule::Modernist(persist_bar) => {
                // The common-practice reminders do not apply; the modernist ones do.
                s.other_octave = Caution::parse(&m.other_octave);
                s.next_bar = Caution::parse(&m.next_bar);
                s.next_bar_other_octave = Caution::parse(&m.next_bar_other_octave);
                s.same_octave = Caution::parse(&m.same_octave);
                s.next_bar_first = Caution::None;
                s.after_grace = Caution::None;
                s.after_trill = Caution::None;
                s.after_cue = Caution::None;
                s.key_change = Caution::None;
                s.mid_bar_key_change = Caution::None;
                s.restate_after_cancellation = false;
                s.augmented_diminished = Caution::None;
                s.suppress_other_voices = true;
                if !persist_bar {
                    s.immediate_always = m.immediate_repeats != "after-change";
                    s.beamed_always = m.beamed_repeats != "once";
                    s.cancel_conflicting = m.cancel_conflicting;
                }
            }
            Rule::Viennese => {
                s.bar_always = v.bar_repeats != "once";
                if s.bar_always {
                    s.immediate_always = v.immediate_repeats != "after-change";
                    s.beamed_always = v.beamed_repeats != "once";
                }
            }
        }
    }

    /// Accidentals last to the end of the bar.
    fn persists(&self) -> bool {
        matches!(self.rule, Rule::Common | Rule::Modernist(true))
    }
}

/// Is the interval between two pitches augmented or diminished? Unisons and
/// octaves do not count, nor do tritones (augmented fourths, diminished
/// fifths) unless `tritones` is set: a melodic tritone is too common to need a
/// reminder, a harmonic one is not.
fn augmented_or_diminished(a: Pitch, b: Pitch, tritones: bool) -> bool {
    let (lo, hi) = if (a.diatonic(), a.semitones()) <= (b.diatonic(), b.semitones()) { (a, b) } else { (b, a) };
    let steps = hi.diatonic() - lo.diatonic();
    if steps <= 0 {
        return false;
    }
    let n = steps % 7;
    let s = hi.semitones() - lo.semitones() - 12 * (steps / 7);
    match n {
        0 => false,
        3 | 4 => {
            let perfect = if n == 3 { 5 } else { 7 };
            s != perfect && (tritones || s != 6)
        }
        _ => {
            let (minor, major) = match n {
                1 => (1, 2),
                2 => (3, 4),
                5 => (8, 9),
                _ => (10, 11),
            };
            s < minor || s > major
        }
    }
}

fn pc(p: Pitch) -> i32 {
    p.semitones().rem_euclid(12)
}

/// Work out the printed accidentals of every note on (pitched) staves that
/// share their accidentals: one staff, or every staff of an instrument with
/// `accidentals.scope: instrument`. The staves have the same bars.
pub(crate) fn compute(staves: &mut [&mut Staff], style: &Style) {
    let (metered, unmetered) = (Settings::new(style), Settings::without_meter(style));
    let any_free = staves.iter().any(|s| s.bars.iter().any(|b| b.free));

    // Every voice of the staves, numbered in turn: (staff, voice on it).
    let vids: Vec<(usize, usize)> = staves.iter().enumerate().flat_map(|(si, st)| (0..st.voices.len()).map(move |vi| (si, vi))).collect();

    // Beamed groups per voice: event index → group number.
    let mut beam_of: Vec<HashMap<usize, usize>> = vec![];
    for &(si, vi) in &vids {
        let mut m = HashMap::new();
        if !metered.beamed_always || any_free && !unmetered.beamed_always {
            for (gi, g) in crate::layout::beam_event_groups(staves[si], vi, &style.beams).into_iter().enumerate() {
                for ei in g {
                    m.insert(ei, gi);
                }
            }
        }
        beam_of.push(m);
    }

    // Visit order: by time; at one time grace notes first, then notes.
    let mut order: Vec<(crate::pitch::Frac, u8, usize, usize)> = vec![];
    for (gv, &(si, vi)) in vids.iter().enumerate() {
        for (ei, e) in staves[si].voices[vi].events.iter().enumerate() {
            if !e.graces.is_empty() {
                order.push((e.time, 0, gv, ei));
            }
            order.push((e.time, 1, gv, ei));
        }
    }
    order.sort();

    let mut seq = 0usize;
    // The bar, and where the stretch of it between barlines starts.
    let mut cur_bar = usize::MAX;
    let mut cur_start = crate::pitch::Frac::ZERO;
    let mut seen: HashMap<i32, Mark> = HashMap::new();
    let mut prev: HashMap<i32, Mark> = HashMap::new();
    // Alterations that ties brought over the barline into this bar.
    let mut held: HashMap<i32, Mark> = HashMap::new();
    // Positions where a note got a reminder (cautionary) this bar.
    let mut stated: HashSet<i32> = HashSet::new();
    // Letters (steps) already played this bar.
    let mut letters: HashSet<u8> = HashSet::new();
    // Every pitch played, for the enharmonic rule.
    let mut sounded: Vec<(usize, i32, u8)> = vec![];
    // Written pitches already printed this bar, per staff (Second Viennese `once`).
    let mut bar_pitches: HashSet<(usize, i32, i8)> = HashSet::new();
    // Alterations printed this bar, per staff and position: a note on
    // another staff that repeats an accidental shows it again.
    let mut printed_on: HashMap<(usize, i32), i8> = HashMap::new();
    let mut beam_pitches: HashMap<(usize, usize), HashSet<(i32, i8)>> = HashMap::new();
    // Last note event of each voice.
    let mut last_note: Vec<Option<usize>> = vec![None; vids.len()];
    // The key change inside the bar in effect: its time, new and old key.
    let mut cur_inner: Option<(crate::pitch::Frac, crate::pitch::Key, crate::pitch::Key)> = None;
    // What was written before that key change, in the bar.
    let mut before_change: HashMap<i32, Mark> = HashMap::new();

    for (_, phase, gv, ei) in order {
        let (si, vi) = vids[gv];
        let staff: &mut Staff = &mut *staves[si];
        let bi = staff.voices[vi].events[ei].bar;
        let cfg = if staff.bars[bi].free { &unmetered } else { &metered };
        let start = staff.stretch_start(bi, staff.voices[vi].events[ei].time);
        if bi != cur_bar || start != cur_start {
            // What the bar that just ended left altered against its key.
            prev.clear();
            if cur_bar != usize::MAX && (bi == cur_bar + 1 || bi == cur_bar) {
                let old_key = if bi == cur_bar { staff.key_at(cur_start) } else { staff.end_key(cur_bar) };
                // A note written after a tied one at its position replaces it.
                held.retain(|d, _| !seen.contains_key(d));
                for (d, m) in seen.iter().chain(&held) {
                    if m.pitch.alter != old_key.alter_for(m.pitch.step) {
                        prev.insert(*d, *m);
                    }
                }
            }
            seen.clear();
            held.clear();
            stated.clear();
            letters.clear();
            bar_pitches.clear();
            printed_on.clear();
            cur_bar = bi;
            cur_start = start;
            cur_inner = None;
            before_change.clear();
        }
        let ev_time = staff.voices[vi].events[ei].time;
        let bar_start = staff.bars[bi].start;
        let inner = staff.inner_keys.iter().rev().find(|k| k.0 <= ev_time && k.0 > bar_start).copied();
        if inner.map(|k| k.0) != cur_inner.map(|k| k.0) {
            // A key change in the middle of the bar: start afresh.
            before_change = std::mem::take(&mut seen);
            stated.clear();
            bar_pitches.clear();
            printed_on.clear();
            beam_pitches.clear();
            cur_inner = inner;
        }
        let key = staff.key_at(ev_time);
        let read = (staff.clef_at(ev_time), staff.voices[vi].events[ei].ottava);
        // Key change at the start of this bar: the key it replaced.
        let old_key = (staff.bars[bi].key_change && bi > 0).then(|| staff.end_key(bi - 1));

        let expected = |seen: &HashMap<i32, Mark>, p: Pitch| -> i8 {
            match seen.get(&p.diatonic()) {
                Some(m) if cfg.persists() => m.pitch.alter,
                _ => key.alter_for(p.step),
            }
        };
        // The alteration a new accidental replaces (for archaic cancellation).
        let replaced = |seen: &HashMap<i32, Mark>, p: Pitch| -> i8 { seen.get(&p.diatonic()).map_or(key.alter_for(p.step), |m| m.pitch.alter) };

        if phase == 0 {
            // Grace notes: they set the state like notes, without reminders.
            let mut graces = std::mem::take(&mut staff.voices[vi].events[ei].graces);
            for g in &mut graces {
                for h in &mut g.heads {
                    let p = h.written;
                    let required = match cfg.rule {
                        Rule::Viennese => true,
                        Rule::Modernist(false) => p.alter != key.alter_for(p.step),
                        _ => p.alter != expected(&seen, p) || from_other_staff(&seen, &printed_on, si, p) || read_otherwise(&seen, si, read, p, key),
                    };
                    let written = if h.written_accidental && !required { cfg.written } else { Caution::None };
                    let show = required || h.force || h.ask_cautionary || written != Caution::None;
                    set_head(h, show, h.ask_cautionary || !h.force && written == Caution::Paren, cfg.archaic && show && p.alter.abs() == 1 && replaced(&seen, p) == 2 * p.alter);
                    seq += 1;
                    let src = if staff.voices[vi].cue { Source::Cue } else { Source::Grace };
                    seen.insert(p.diatonic(), Mark { pitch: p, voice: gv, staff: si, src, shown: show, seq, read });
                    if show {
                        printed_on.insert((si, p.diatonic()), p.alter);
                    }
                    sounded.push((seq, pc(p), p.step));
                    letters.insert(p.step);
                }
            }
            staff.voices[vi].events[ei].graces = graces;
            continue;
        }

        let e = &staff.voices[vi].events[ei];
        if e.kind != EvKind::Note || e.heads.is_empty() {
            continue;
        }
        // The heads that go on from the note before, and whether that is over
        // a barline.
        let tied: Vec<bool> = e.heads.iter().map(|h| staff.voices[vi].tied_from(ei, h).is_some()).collect();
        let over_barline = ei > 0 && staff.voices[vi].events[ei - 1].time < start;
        // A piece of a note divided at a barline has the marks of the whole,
        // which are for its start.
        let piece = e.tie_in;
        // Cue notes set the state like notes; the reminders they call for
        // are for the part's own notes after them, not for later cue notes.
        let is_cue = staff.voices[vi].cue || e.cue.is_some();
        let src = if is_cue { Source::Cue } else { Source::Note };
        // The note before in this voice, within the bar.
        let prev_heads: Vec<Pitch> = last_note[gv]
            .map(|pi| &staff.voices[vi].events[pi])
            .filter(|pe| pe.bar == bi)
            .map(|pe| pe.heads.iter().map(|h| h.written).collect())
            .unwrap_or_default();
        let beam = beam_of[gv].get(&ei).copied();
        let before = seen.clone();
        let n = e.heads.len();
        // (show, parentheses, archaic natural, is a reminder) per head.
        let mut decisions: Vec<(bool, bool, bool, bool)> = Vec::with_capacity(n);
        for (h, &tied) in e.heads.iter().zip(&tied) {
            if tied {
                // Only `!` and `?` on the tied note itself, or the setting.
                let (force, ask) = (h.force && !piece, h.ask_cautionary && !piece);
                let altered = h.written.alter != key.alter_for(h.written.step);
                let again = if over_barline && altered { cfg.tied } else { Caution::None };
                decisions.push((force || ask || again != Caution::None, ask || !force && again == Caution::Paren, false, false));
                continue;
            }
            let p = h.written;
            let d = p.diatonic();
            let same_pitch = |q: &Pitch| q.diatonic() == d && q.alter == p.alter;
            let prior = before.get(&d);

            // Required accidentals.
            let required = match cfg.rule {
                Rule::Common | Rule::Modernist(true) => p.alter != expected(&before, p) || from_other_staff(&before, &printed_on, si, p) || read_otherwise(&before, si, read, p, key),
                Rule::Modernist(false) | Rule::Viennese => {
                    let base = cfg.rule == Rule::Viennese || p.alter != key.alter_for(p.step);
                    let repeat_in_bar = !cfg.bar_always && bar_pitches.contains(&(si, d, p.alter));
                    let immediate = !cfg.immediate_always && prev_heads.iter().any(same_pitch);
                    let in_beam = beam.map_or(false, |g| beam_pitches.get(&(gv, g)).map_or(false, |s| s.contains(&(d, p.alter))));
                    base && !repeat_in_bar && !immediate && !(in_beam && !cfg.beamed_always)
                }
            };

            // Cautionary reminders, strongest wins.
            let mut caution = Caution::None;
            if !required && cfg.rule != Rule::Viennese {
                // An earlier alteration still to be reminded of, unless an
                // enharmonic equivalent of it has been played since.
                let live = |m: &Mark| cfg.after_enharmonic || !sounded.iter().any(|&(s, c, st)| s > m.seq && c == pc(m.pitch) && st != m.pitch.step);
                let mut reasons = Caution::None;
                // Same position, earlier in the bar, other alteration (modernist).
                if let Some(m) = prior {
                    if m.pitch.alter != p.alter && live(m) {
                        reasons = reasons.max(cfg.same_octave);
                    }
                }
                // Other octaves earlier in the bar.
                for (d2, m) in &before {
                    if *d2 != d && m.pitch.step == p.step && m.pitch.alter != p.alter && live(m) {
                        reasons = reasons.max(cfg.other_octave);
                    }
                }
                // After grace notes, trills and cues that introduced this alteration.
                if let Some(m) = prior {
                    if m.pitch.alter == p.alter && m.shown {
                        reasons = reasons.max(match m.src {
                            Source::Grace => cfg.after_grace,
                            Source::Trill => cfg.after_trill,
                            Source::Cue if !is_cue => cfg.after_cue,
                            Source::Cue | Source::Note => Caution::None,
                        });
                        if m.src == Source::Note && m.voice != gv && !cfg.suppress_other_voices {
                            reasons = reasons.max(Caution::Show);
                        }
                    }
                }
                // The bar before.
                let unchanged = prior.map_or(true, |m| m.pitch.alter == p.alter);
                if unchanged {
                    let mut next = Caution::None;
                    if let Some(m) = prev.get(&d) {
                        if m.pitch.alter != p.alter && live(m) {
                            next = next.max(cfg.next_bar);
                        }
                    }
                    let other = prev.iter().any(|(d2, m)| *d2 != d && m.pitch.step == p.step && m.pitch.alter != p.alter && live(m));
                    if other {
                        next = next.max(cfg.next_bar_other_octave);
                    }
                    if cfg.next_bar_first != Caution::None {
                        // Only the first note of the letter, in any octave.
                        let any = prev.values().any(|m| m.pitch.step == p.step && m.pitch.alter != p.alter && live(m));
                        next = if any && !letters.contains(&p.step) { cfg.next_bar_first } else { Caution::None };
                    }
                    reasons = reasons.max(next);
                    // A change of key at the start of the bar, or in the bar.
                    let change = match cur_inner {
                        Some((_, _, old)) => Some((old, cfg.mid_bar_key_change)),
                        None => old_key.map(|old| (old, cfg.key_change)),
                    };
                    if let Some((old, setting)) = change {
                        if old.alter_for(p.step) != key.alter_for(p.step) {
                            let mode = if old.shows_cancellation(key) {
                                if cfg.restate_after_cancellation { setting.max(Caution::Paren) } else { Caution::None }
                            } else {
                                setting
                            };
                            reasons = reasons.max(mode);
                        }
                    }
                    // An accidental before a key change in the bar.
                    if cur_inner.is_some() && before_change.values().any(|m| m.pitch.step == p.step && m.pitch.alter != p.alter && live(m)) {
                        reasons = reasons.max(cfg.mid_bar_key_change);
                    }
                }
                // A reminder is given once per position and bar.
                if !stated.contains(&d) || cfg.restate || staff.bars[bi].free {
                    caution = reasons;
                }
                // Modernist: cancel a conflicting accidental on the note before.
                if cfg.cancel_conflicting && prev_heads.iter().any(|q| q.step == p.step && q.alter != p.alter) {
                    caution = caution.max(Caution::Show);
                }
            }
            // An accidental written in the markup is always printed.
            if h.written_accidental && !required {
                caution = caution.max(cfg.written);
            }
            let show = required || h.force || h.ask_cautionary || caution != Caution::None;
            let paren = h.ask_cautionary || (!required && !h.force && caution == Caution::Paren);
            let natural = cfg.archaic && show && p.alter.abs() == 1 && replaced(&before, p) == 2 * p.alter;
            decisions.push((show, paren, natural, !required && !h.force && !h.ask_cautionary && caution != Caution::None));
        }

        let e = &mut staff.voices[vi].events[ei];
        let mut reminded = vec![];
        for (h, (show, paren, natural, reminder)) in e.heads.iter_mut().zip(decisions) {
            set_head(h, show, paren, natural);
            if reminder {
                reminded.push(h.written.diatonic());
            }
        }
        stated.extend(reminded);
        // The same letter at two alterations in one chord: show both, but for
        // one that is tied.
        for i in 0..n {
            for j in 0..n {
                if i != j && !tied[i] && e.heads[i].written.diatonic() == e.heads[j].written.diatonic() && e.heads[i].written.alter != e.heads[j].written.alter && e.heads[i].accidental.is_none() {
                    let a = e.heads[i].written.alter;
                    e.heads[i].accidental = Some(a);
                }
            }
        }
        for (h, &tied) in e.heads.iter().zip(&tied) {
            let p = h.written;
            // An accidental in parentheses on a tied note is for that note alone.
            if tied && (h.accidental.is_none() || h.cautionary) {
                if over_barline || held.contains_key(&p.diatonic()) {
                    seq += 1;
                    let mark = Mark { pitch: p, voice: gv, staff: si, src, shown: false, seq, read };
                    held.insert(p.diatonic(), mark);
                    if p.alter != key.alter_for(p.step) {
                        prev.insert(p.diatonic(), mark);
                    }
                }
                continue;
            }
            seq += 1;
            seen.insert(p.diatonic(), Mark { pitch: p, voice: gv, staff: si, src, shown: h.accidental.is_some(), seq, read });
            if h.accidental.is_some() {
                bar_pitches.insert((si, p.diatonic(), p.alter));
                printed_on.insert((si, p.diatonic()), p.alter);
                if let Some(g) = beam {
                    beam_pitches.entry((gv, g)).or_default().insert((p.diatonic(), p.alter));
                }
            }
            sounded.push((seq, pc(p), p.step));
            letters.insert(p.step);
        }

        // The trill's upper note.
        if e.arts.contains(&Articulation::Trill) {
            let top = e.heads.last().unwrap().written;
            let du = top.diatonic() + 1;
            let natural_upper = Pitch::from_diatonic(du, 0);
            let in_key = key.alter_for(natural_upper.step);
            let expect = match seen.get(&du) {
                Some(m) if cfg.persists() => m.pitch.alter,
                _ => in_key,
            };
            let given = e.trill_upper.map(|u| u.alter);
            let alter = given.unwrap_or(expect);
            let differs = given.is_some() && alter != expect;
            let in_key_shown = cfg.trill_key_interval && alter == in_key && alter != 0;
            e.trill_acc = (differs || in_key_shown).then_some(alter);
            if differs {
                seq += 1;
                let up = Pitch { alter, ..natural_upper };
                printed_on.insert((si, du), alter);
                seen.insert(du, Mark { pitch: up, voice: gv, staff: si, src: if is_cue { Source::Cue } else { Source::Trill }, shown: true, seq, read });
                sounded.push((seq, pc(up), up.step));
            }
        }
        if !tied.iter().all(|&t| t) {
            last_note[gv] = Some(ei);
        }
    }

    let cfg = &metered;
    if cfg.rule == Rule::Common && cfg.augmented_diminished != Caution::None {
        for staff in staves.iter_mut() {
            augmented_diminished_pass(staff, cfg.augmented_diminished, cfg.augmented_diminished_across_bars);
        }
    }
}

/// Is `p` on staff `si` the repeat of an accidental printed earlier in the bar
/// on another staff of the instrument, and not yet on this one? It shows the
/// accidental again: a player reads each staff on its own.
fn from_other_staff(seen: &HashMap<i32, Mark>, printed_on: &HashMap<(usize, i32), i8>, si: usize, p: Pitch) -> bool {
    let d = p.diatonic();
    seen.get(&d).map_or(false, |m| m.staff != si && m.shown && m.pitch.alter == p.alter && printed_on.get(&(si, d)) != Some(&p.alter))
}

/// Is `p` altered, and was its alteration written earlier in the bar in
/// another clef or under another octave line? "An accidental holds good only
/// in the clef in which it is written" (Gould, pp. 78–79).
fn read_otherwise(seen: &HashMap<i32, Mark>, si: usize, read: (ClefKind, i8), p: Pitch, key: Key) -> bool {
    p.alter != key.alter_for(p.step) && seen.get(&p.diatonic()).is_some_and(|m| m.staff == si && m.pitch.alter == p.alter && m.read != read)
}

fn set_head(h: &mut Head, show: bool, paren: bool, natural: bool) {
    h.accidental = show.then_some(h.written.alter);
    // `#accidental(parentheses: …)` has the last word.
    h.cautionary = show && h.acc.as_ref().and_then(|t| t.flag("parentheses")).unwrap_or(paren);
    h.natural_prefix = show && natural;
}

/// Reminders on notes forming augmented or diminished intervals with a note
/// that shows an accidental. Harmonic intervals are with the notes sounding
/// with it on the staff, tritones included. Melodic intervals are with the
/// note before it in each voice on the staff, tritones excepted: within the
/// bar, or with `across_bars` also from the bar before, for the first note of
/// a bar in its voice. Notes that already show an accidental, such as a
/// next-bar reminder, are left as they are.
fn augmented_diminished_pass(staff: &mut Staff, mode: Caution, across_bars: bool) {
    let mut add: Vec<(usize, usize, usize)> = vec![];
    for (vi, v) in staff.voices.iter().enumerate() {
        // The bar of the last note before in this voice, tied ones included.
        let mut last_bar: Option<usize> = None;
        for (ei, e) in v.events.iter().enumerate() {
            if e.kind != EvKind::Note {
                continue;
            }
            let reach_back = across_bars && last_bar != Some(e.bar);
            last_bar = Some(e.bar);
            let mut harmonic: Vec<&Head> = e.heads.iter().collect();
            let mut melodic: Vec<&Head> = vec![];
            for (ovi, ov) in staff.voices.iter().enumerate() {
                let mut before: Option<&Event> = None;
                for (oei, oe) in ov.events.iter().enumerate() {
                    let in_reach = oe.bar == e.bar || reach_back && oe.bar + 1 == e.bar;
                    if oe.kind != EvKind::Note || !in_reach || (ovi == vi && oei == ei) {
                        continue;
                    }
                    if oe.time <= e.time && e.time < oe.end() {
                        harmonic.extend(oe.heads.iter());
                    } else if oe.end() <= e.time && before.is_none_or(|b| b.end() <= oe.end()) {
                        before = Some(oe);
                    }
                }
                if let Some(b) = before {
                    melodic.extend(b.heads.iter());
                }
            }
            for (hi, h) in e.heads.iter().enumerate() {
                let shown = |q: &&Head, tritones: bool| q.accidental.is_some() && augmented_or_diminished(h.written, q.written, tritones);
                if h.accidental.is_none() && v.tied_from(ei, h).is_none() && (harmonic.iter().any(|q| shown(q, true)) || melodic.iter().any(|q| shown(q, false))) {
                    add.push((vi, ei, hi));
                }
            }
        }
    }
    for (vi, ei, hi) in add {
        let h = &mut staff.voices[vi].events[ei].heads[hi];
        set_head(h, true, mode == Caution::Paren, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{build, Score};
    use serde_json::json;

    fn score(src: &str, style: serde_json::Value) -> crate::model::Built {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let (st, problems) = Style::resolve(&[&style]);
        assert!(problems.is_empty(), "{problems:?}");
        let s = build(&sources, &doc, &crate::Options::default(), &st, &mut diags);
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        s
    }

    /// Each note of the first voice as `fs4:#`: written pitch, then what is
    /// printed (`-` nothing, `(n)` in parentheses, a leading `n` for an
    /// archaic natural).
    fn marks(src: &str, style: serde_json::Value) -> Vec<String> {
        let s = score(src, style);
        let mut out = vec![];
        for e in &s.staves[0].voices[0].events {
            for h in &e.heads {
                let a = match h.accidental {
                    None => "-".to_string(),
                    Some(a) => {
                        let g = match a {
                            -2 => "bb",
                            -1 => "b",
                            1 => "#",
                            2 => "x",
                            _ => "n",
                        };
                        let g = if h.natural_prefix { format!("n{g}") } else { g.to_string() };
                        if h.cautionary { format!("({g})") } else { g }
                    }
                };
                out.push(format!("{}:{a}", h.written.name()));
            }
        }
        out
    }

    fn m(src: &str) -> Vec<String> {
        marks(src, json!({}))
    }

    #[test]
    fn common_practice_defaults() {
        // Same octave, same bar: no reminder needed after the bar's own accidental.
        assert_eq!(m("#part(violin)[ fs4 g fs f ]"), ["fs4:#", "g4:-", "fs4:-", "f4:n"]);
        // Other octave in the same bar.
        assert_eq!(m("#meter(2/4) #part(violin)[ fs4 f' ]"), ["fs4:#", "f5:n"]);
        // Same and other octave in the next bar.
        assert_eq!(m("#meter(2/4) #part(violin)[ fs4 g | a f ]")[3], "f4:n");
        assert_eq!(m("#meter(2/4) #part(violin)[ fs4 g | a f' ]")[3], "f5:n");
        // A reminder is given once per position and bar.
        assert_eq!(m("#meter(3/4) #part(violin)[ fs4 g a | f a f ]"), ["fs4:#", "g4:-", "a4:-", "f4:n", "a4:-", "f4:-"]);
        // Two bars later: no reminder.
        assert_eq!(m("#meter(2/4) #part(violin)[ fs4 g | a2 | f2 ]")[3], "f4:-");
    }

    #[test]
    fn tied_notes() {
        // No accidental on the note a tie goes to; the next one shows it again.
        let src = "#part(violin)[ g2 fs~ | fs4 g fs f ]";
        assert_eq!(m(src)[2..], ["fs4:-", "g4:-", "fs4:#", "f4:n"]);
        // The same as a note that is divided at the barline.
        assert_eq!(m("#part(violin)[ g2. fs2 g4 fs f ]")[2..], ["fs4:-", "g4:-", "fs4:#", "f4:n"]);
        for rule in ["modernist", "second-viennese"] {
            assert_eq!(marks(src, json!({"accidentals.duration": rule}))[2], "fs4:-", "{rule}");
            assert_eq!(marks("#part(violin)[ fs4~ fs r2 ]", json!({"accidentals.duration": rule})), ["fs4:#", "fs4:-"]);
        }
        // Without a tie, or with one that is not drawn or goes elsewhere, it is needed.
        assert_eq!(m("#part(violin)[ fs1 | fs ]"), ["fs4:#", "fs4:#"]);
        assert_eq!(m("#part(violin)[ fs1 #tie(hide: true) | fs ]"), ["fs4:#", "fs4:#"]);
        assert_eq!(m("#part(violin)[ gs1~ | af ]")[1], "af4:b");
        // Only the tied notes of a chord go without.
        assert_eq!(m("#part(violin)[ <fs as~>1 | <fs as> ]")[2..], ["fs4:#", "as4:-"]);
        assert_eq!(m("#part(violin)[ <f fs>1~ | <f fs> ]")[2..], ["f4:-", "fs4:-"]);
        // Written with the key's own accidental, and asked for.
        assert_eq!(m("#key(d, major) #part(violin)[ f1~ | fs ]"), ["fs4:-", "fs4:-"]);
        assert_eq!(m("#part(violin)[ fs1~ | fs! ]")[1], "fs4:#");
        assert_eq!(m("#part(violin)[ fs1~ | fs? ]")[1], "fs4:(#)");
    }

    #[test]
    fn after_tied_notes() {
        // However many bars it is held, the natural after it is a reminder.
        assert_eq!(m("#part(violin)[ fs1~ | fs~ | fs2 f ]")[3], "f4:n");
        assert_eq!(m("#part(violin)[ fs1~ | fs~ | fs | f ]")[3], "f4:n");
        assert_eq!(marks("#part(violin)[ fs1~ | fs~ | fs2 f ]", json!({"cautionary.next-bar": "none"}))[3], "f4:-");
        // The last note at the position counts.
        assert_eq!(m("#part(violin)[ fs1~ | fs2 f | f1 ]")[2..], ["f4:n", "f4:-"]);
    }

    #[test]
    fn tied_setting() {
        let src = "#part(violin)[ g2 fs~ | fs4~ fs fs f ]";
        assert_eq!(marks(src, json!({"cautionary.tied": "show"}))[2..], ["fs4:#", "fs4:-", "fs4:-", "f4:n"]);
        // In parentheses it is for that note only: a repeat shows it (Gould, p. 80).
        assert_eq!(marks(src, json!({"cautionary.tied": "parentheses"}))[2..], ["fs4:(#)", "fs4:-", "fs4:#", "f4:n"]);
        assert_eq!(marks("#part(violin)[ g2. fs2 g2. ]", json!({"cautionary.tied": "show"}))[2], "fs4:#");
        // The key's own accidentals are not repeated.
        assert_eq!(marks("#key(d, major) #part(violin)[ f1~ | f ]", json!({"cautionary.tied": "show"}))[1], "fs4:-");
    }

    #[test]
    fn cautionary_modes() {
        let src = "#meter(2/4) #part(violin)[ fs4 g | a f ]";
        assert_eq!(marks(src, json!({"cautionary.next-bar": "parentheses"}))[3], "f4:(n)");
        assert_eq!(marks(src, json!({"cautionary.next-bar": "none"}))[3], "f4:-");
        // Restate on later notes in the bar.
        let src = "#meter(3/4) #part(violin)[ fs4 g a | f a f ]";
        assert_eq!(marks(src, json!({"cautionary.restate": true}))[5], "f4:n");
        // First note of the letter only, in any octave.
        let src = "#meter(2/4) #part(violin)[ fs4 g | f f' ]";
        assert_eq!(m(src)[2..], ["f4:n", "f5:n"]);
        assert_eq!(marks(src, json!({"cautionary.next-bar-first": "parentheses"}))[2..], ["f4:(n)", "f5:-"]);
    }

    #[test]
    fn grace_trill_and_voices() {
        // A grace note's accidental lasts the bar; the reminder is optional.
        let src = "#meter(2/4) #part(violin)[ #grace[e16 fs g] a4 fs ]";
        assert_eq!(m(src)[1], "fs5:-");
        assert_eq!(marks(src, json!({"cautionary.after-grace": "show"}))[1], "fs5:#");
        // A trill's interval: ♭ above the sign, then a reminder on D♭.
        let src = "#key(ef, major) #meter(2/4) #part(violin)[ c4 #trill(upper: flat) df ]";
        let s = score(src, json!({}));
        assert_eq!(s.staves[0].voices[0].events[0].trill_acc, Some(-1));
        assert_eq!(m(src)[1], "df5:b");
        assert_eq!(marks(src, json!({"cautionary.after-trill": "none"}))[1], "df5:-");
        // A trill on F♯ in E major: G♯ is in the key, shown only on request.
        let src = "#key(e, major) #part(violin)[ e4 f4 trill g ]";
        let s = score(src, json!({}));
        assert_eq!(s.staves[0].voices[0].events[1].trill_acc, None);
        let s = score(src, json!({"accidentals.trill-key-interval": true}));
        assert_eq!(s.staves[0].voices[0].events[1].trill_acc, Some(1));
        // Same pitch in another voice: no reminder unless asked for.
        let src = "#part(piano)[ #voices[ fs4 r fs r ][ r f r fs ] ]";
        let s = score(src, json!({}));
        let lower: Vec<_> = s.staves[0].voices[1].events.iter().flat_map(|e| e.heads.iter().map(|h| h.accidental)).collect();
        assert_eq!(lower, [Some(0), None]);
        let src = "#part(piano)[ #voices[ fs4 r2. ][ r fs r2 ] ]";
        let lower = |st| score(src, st).staves[0].voices[1].events.iter().flat_map(|e| e.heads.iter().map(|h| h.accidental)).collect::<Vec<_>>();
        assert_eq!(lower(json!({})), [None]);
        assert_eq!(lower(json!({"cautionary.suppress-other-voices": false})), [Some(1)]);
    }

    #[test]
    fn instrument_scope() {
        // Each staff of the piano marks the notes of the staff with its own accidentals.
        let heads = |s: &Score, st: usize| -> Vec<Option<i8>> { s.staves[st].voices[0].events.iter().flat_map(|e| e.heads.iter().map(|h| h.accidental)).collect() };
        let src = "#part(piano)[ #staff[ fs4 r fs4 r ] #staff[ r f4 r fs4 ] ]";
        let s = score(src, json!({}));
        assert_eq!(heads(&s, 1), [None, Some(1)]);
        // Shared across the staves: the F in the left hand is cancelled, and
        // the F♯ it then plays shows its sharp again.
        let s = score(src, json!({"accidentals.scope": "instrument"}));
        assert_eq!(heads(&s, 0), [Some(1), Some(1)]);
        assert_eq!(heads(&s, 1), [Some(0), Some(1)]);
        // A repeat on another staff shows the accidental again, once.
        let src = "#part(piano)[ #staff[ fs4 r fs r ] #staff[ r fs r fs ] ]";
        let s = score(src, json!({"accidentals.scope": "instrument"}));
        assert_eq!(heads(&s, 0), [Some(1), None]);
        assert_eq!(heads(&s, 1), [Some(1), None]);
        // Other-octave and next-bar reminders look across the staves.
        let src = "#meter(2/4) #part(piano)[ #staff[ fs'4 r | r2 ] #staff[ r4 f | f2 ] ]";
        assert_eq!(heads(&score(src, json!({})), 1), [None, None]);
        assert_eq!(heads(&score(src, json!({"accidentals.scope": "instrument"})), 1), [Some(0), Some(0)]);
        let src = "#meter(2/4) #part(piano)[ #staff[ fs4 r | r2 ] #staff[ r2 | f2 ] ]";
        assert_eq!(heads(&score(src, json!({"accidentals.scope": "instrument"})), 1), [Some(0)]);
        // Different instruments never share.
        let src = "#part(violin)[ fs4 r2. ] #part(flute)[ r4 f r2 ]";
        assert_eq!(heads(&score(src, json!({"accidentals.scope": "instrument"})), 1), [None]);
    }

    #[test]
    fn key_changes() {
        // E♭ major to D major: B and A changed letter alteration.
        let src = "#key(ef, major) #part(violin)[ g4 af bf c | #key(d, major) d b a fn ]";
        assert_eq!(m(src)[4..], ["d5:-", "b4:-", "a4:-", "f4:n"]);
        assert_eq!(marks(src, json!({"cautionary.key-change": "show"}))[4..], ["d5:-", "b4:n", "a4:n", "f4:n"]);
        // To C major the signature cancels with naturals: reminders only on request.
        let src = "#key(af, major) #part(violin)[ a4 b c d | #key(c, major) a b c d ]";
        assert_eq!(m(src)[4..], ["a4:-", "b4:-", "c5:-", "d5:-"]);
        assert_eq!(marks(src, json!({"cautionary.restate-after-cancellation": true}))[4..], ["a4:(n)", "b4:(n)", "c5:-", "d5:(n)"]);
    }

    #[test]
    fn mid_bar_key_changes() {
        // The new key's notes need no accidental from the change on.
        let src = "#part(violin)[ f4 c #key(d, major) f c ]";
        assert_eq!(m(src), ["f4:-", "c4:-", "fs4:-", "cs4:-"]);
        // An accidental before the change does not carry past it.
        let src = "#part(violin)[ fs4 g #key(bf, major) b f ]";
        assert_eq!(m(src), ["fs4:#", "g4:-", "bf4:-", "f4:-"]);
        // Reminders with `cautionary.mid-bar-key-change`: on letters the
        // change altered, and after an accidental before the change.
        let src = "#key(ef, major) #part(violin)[ b4 c #key(d, major) b f ]";
        assert_eq!(m(src)[2..], ["b4:-", "fs4:-"]);
        assert_eq!(marks(src, json!({"cautionary.mid-bar-key-change": "parentheses"}))[2..], ["b4:(n)", "fs4:(#)"]);
        let src = "#part(violin)[ fs4 g #key(bf, major) b f ]";
        assert_eq!(marks(src, json!({"cautionary.mid-bar-key-change": "show"}))[2..], ["bf4:b", "f4:n"]);
        // The bar after continues in the new key.
        let src = "#part(violin)[ c4 d #key(d, major) e f | f g a b ]";
        assert_eq!(m(src)[4..], ["fs5:-", "g5:-", "a5:-", "b5:-"]);
        // `cautionary.key-change` is for changes at a barline only.
        let src = "#key(ef, major) #part(violin)[ b4 c #key(d, major) b f ]";
        assert_eq!(marks(src, json!({"cautionary.key-change": "show"}))[2..], ["b4:-", "fs4:-"]);
    }

    #[test]
    fn enharmonic_and_intervals() {
        let src = "#meter(3/4) #part(violin)[ f4 ef bf | r as b ]";
        assert_eq!(m(src)[4], "b3:n");
        assert_eq!(marks(src, json!({"cautionary.after-enharmonic": false}))[4], "b3:-");
        // A♯ and D together: D forms a diminished fourth.
        let src = "#part(violin)[ <as d>4 ]";
        assert_eq!(m(src), ["as4:#", "d5:-"]);
        assert_eq!(marks(src, json!({"cautionary.augmented-diminished": "parentheses"})), ["as4:#", "d5:(n)"]);
        let ad = || json!({"cautionary.augmented-diminished": "parentheses"});
        // A harmonic tritone counts: F♯ and C together.
        assert_eq!(marks("#part(violin)[ <fs c'>4 ]", ad()), ["fs4:#", "c5:(n)"]);
        // A melodic tritone does not: F♯ then C.
        assert_eq!(marks("#part(violin)[ fs4 c' ]", ad()), ["fs4:#", "c5:-"]);
        // A melodic interval from another voice counts: A♯ in the upper
        // voice, then D in the lower.
        let src = "#part(piano)[ #voices[ as4 r2. ][ r4 d' r2 ] ]";
        let lower = score(src, ad()).staves[0].voices[1].events.iter().flat_map(|e| e.heads.iter().map(|h| (h.accidental, h.cautionary))).collect::<Vec<_>>();
        assert_eq!(lower, [(Some(0), true)]);
        // ... but a melodic tritone from another voice does not.
        let src = "#part(piano)[ #voices[ fs4 r2. ][ r4 c' r2 ] ]";
        let lower = score(src, ad()).staves[0].voices[1].events.iter().flat_map(|e| e.heads.iter().map(|h| h.accidental)).collect::<Vec<_>>();
        assert_eq!(lower, [None]);
    }

    #[test]
    fn melodic_intervals_across_bars() {
        let across = |mode: &str| json!({"cautionary.augmented-diminished": mode, "cautionary.augmented-diminished-across-bars": true});
        // A♯, then D in the next bar: only when asked, and only its first note.
        let src = "#meter(2/4) #part(violin)[ b4 as | d d ]";
        assert_eq!(marks(src, json!({"cautionary.augmented-diminished": "parentheses"}))[2..], ["d5:-", "d5:-"]);
        assert_eq!(marks(src, across("parentheses"))[2..], ["d5:(n)", "d5:-"]);
        // Nothing without the reminders themselves.
        assert_eq!(marks(src, across("none"))[2..], ["d5:-", "d5:-"]);
        // Only the last note of the bar before counts, and only that bar.
        assert_eq!(marks("#meter(2/4) #part(violin)[ as4 b | d2 ]", across("show"))[2], "d5:-");
        assert_eq!(marks("#meter(2/4) #part(violin)[ b4 as | r2 | d2 ]", across("show"))[2], "d5:-");
        // Melodic tritones stay out.
        assert_eq!(marks("#meter(2/4) #part(violin)[ g4 fs | c'2 ]", across("show"))[2], "c5:-");
        // The next-bar reminder takes precedence: F♮ is also a diminished
        // third from D♯, but keeps the next-bar style.
        assert_eq!(marks("#meter(2/4) #part(violin)[ fs4 ds | f2 ]", across("parentheses"))[2], "f4:n");
        // From another voice, for the first note of the bar in its own voice.
        let src = "#meter(2/4) #part(piano)[ #voices[ b4 as | r2 ][ r2 | d'4 d ] ]";
        let lower = score(src, across("show")).staves[0].voices[1].events.iter().flat_map(|e| e.heads.iter().map(|h| h.accidental)).collect::<Vec<_>>();
        assert_eq!(lower, [Some(0), None]);
    }

    #[test]
    fn archaic_cancellation() {
        assert_eq!(m("#part(violin)[ fss4 fs ]"), ["fss4:x", "fs4:#"]);
        assert_eq!(marks("#part(violin)[ fss4 fs eff' ef ]", json!({"accidentals.double-cancellation": "archaic"})), ["fss4:x", "fs4:n#", "eff5:bb", "ef5:nb"]);
    }

    #[test]
    fn modernist() {
        let st = || json!({"accidentals.duration": "modernist"});
        // One note only; naturals that only cancel are left out.
        assert_eq!(marks("#part(violin)[ cs4 c ds c ]", st()), ["cs5:#", "c5:-", "ds5:#", "c5:-"]);
        // Key-signature notes show nothing.
        assert_eq!(marks("#key(g, major) #part(violin)[ f4 f fn ]", st()), ["fs4:-", "fs4:-", "f4:n"]);
        assert_eq!(marks("#part(violin)[ bf4 bf a bf ]", st()), ["bf4:b", "bf4:b", "a4:-", "bf4:b"]);
        let after = json!({"accidentals.duration": "modernist", "modernist.immediate-repeats": "after-change"});
        assert_eq!(marks("#part(violin)[ bf4 bf a bf ]", after), ["bf4:b", "bf4:-", "a4:-", "bf4:b"]);
        // Repeats are counted within a bar.
        let after = json!({"accidentals.duration": "modernist", "modernist.immediate-repeats": "after-change"});
        assert_eq!(marks("#meter(2/4) #part(violin)[ a4 bf | bf2 ]", after), ["a4:-", "bf4:b", "bf4:b"]);
        let beams = json!({"accidentals.duration": "modernist", "modernist.beamed-repeats": "once"});
        assert_eq!(marks("#part(violin)[ bf8 bf a bf cs cs cs ef ]", beams), ["bf4:b", "bf4:-", "a4:-", "bf4:-", "cs5:#", "cs5:-", "cs5:-", "ef5:b"]);
        let cancel = json!({"accidentals.duration": "modernist", "modernist.cancel-conflicting": true});
        assert_eq!(marks("#part(violin)[ cs4 c bf b ]", cancel), ["cs5:#", "c5:n", "bf4:b", "b4:n"]);
        let caution = json!({"accidentals.duration": "modernist", "modernist.same-octave": "parentheses"});
        assert_eq!(marks("#part(violin)[ fs4 g f ]", caution), ["fs4:#", "g4:-", "f4:(n)"]);
        // Persisting to the end of the bar.
        let bar = json!({"accidentals.duration": "modernist", "modernist.persist": "bar"});
        assert_eq!(marks("#part(violin)[ cs4 c ds ds ]", bar), ["cs5:#", "c5:n", "ds5:#", "ds5:-"]);
    }

    #[test]
    fn written_key_accidentals_print_reminders() {
        // `fs` in D major asks for a reminder; `f` does not.
        let src = "#key(d, major) #part(violin)[ f4 fs fn fs ]";
        assert_eq!(m(src), ["fs4:-", "fs4:#", "f4:n", "fs4:#"]);
        assert_eq!(marks(src, json!({"cautionary.written": "parentheses"})), ["fs4:-", "fs4:(#)", "f4:n", "fs4:#"]);
        assert_eq!(marks(src, json!({"cautionary.written": "none"})), ["fs4:-", "fs4:-", "f4:n", "fs4:#"]);
        // `bn` in C major, after a B♭ in the bar needs its natural anyway.
        assert_eq!(m("#part(violin)[ bn4 bf bn b ]"), ["b4:n", "bf4:b", "b4:n", "b4:-"]);
        // Under the modernist rule too.
        assert_eq!(marks("#key(g, major) #part(violin)[ f4 fs ]", json!({"accidentals.duration": "modernist"})), ["fs4:-", "fs4:#"]);
    }

    #[test]
    fn second_viennese() {
        let st = || json!({"accidentals.duration": "second-viennese"});
        assert_eq!(marks("#key(g, major) #part(violin)[ c4 f g c ]", st()), ["c5:n", "fs5:#", "g5:n", "c6:n"]);
        let once = json!({"accidentals.duration": "second-viennese", "second-viennese.bar-repeats": "once"});
        assert_eq!(marks("#part(violin)[ c4 fs g c, ]", once), ["c5:n", "fs5:#", "g5:n", "c5:-"]);
        let imm = json!({"accidentals.duration": "second-viennese", "second-viennese.immediate-repeats": "after-change"});
        assert_eq!(marks("#part(violin)[ cs4 cs d cs ]", imm), ["cs5:#", "cs5:-", "d5:n", "cs5:#"]);
    }

    #[test]
    fn transposition_spelling() {
        // Concert B major on a B♭ clarinet: written D♭ major, not C♯ major.
        let s = score("#key(b, major) #part(clarinet)[ b4 ]", json!({}));
        assert_eq!(s.staves[0].keys[0].fifths(), -5);
        assert_eq!(s.staves[0].voices[0].events[0].heads[0].written.name(), "df5");
        let s = score("#key(b, major) #part(clarinet)[ b4 ]", json!({"transposition.fewer-key-accidentals": false}));
        assert_eq!(s.staves[0].keys[0].fifths(), 7);
        assert_eq!(s.staves[0].voices[0].events[0].heads[0].written.name(), "cs5");
        // Concert E♯ would be written F𝄪: respelled G.
        let s = score("#part(clarinet)[ es4 ]", json!({}));
        assert_eq!(s.staves[0].voices[0].events[0].heads[0].written.step, 4);
        let s = score("#part(clarinet)[ es4 ]", json!({"transposition.simpler-accidentals": false}));
        assert_eq!(s.staves[0].voices[0].events[0].heads[0].written.alter, 2);
    }

    fn p(step: u8, alter: i8, octave: i8) -> Pitch {
        Pitch::new(step, alter, octave)
    }

    #[test]
    fn interval_qualities() {
        // A♯4–D5: diminished fourth.
        assert!(augmented_or_diminished(p(5, 1, 4), p(1, 0, 5), false));
        // D♭4–B4: augmented sixth.
        assert!(augmented_or_diminished(p(1, -1, 4), p(6, 0, 4), false));
        // A♯4 down to G4: diminished third.
        assert!(augmented_or_diminished(p(5, 1, 4), p(4, 0, 4), false));
        // F♯5–C5: diminished fifth, a tritone: counted only when asked.
        assert!(!augmented_or_diminished(p(3, 1, 5), p(0, 0, 5), false));
        assert!(augmented_or_diminished(p(3, 1, 5), p(0, 0, 5), true));
        // F4–B4: augmented fourth, harmonic.
        assert!(augmented_or_diminished(p(3, 0, 4), p(6, 0, 4), true));
        // Major and minor intervals, octaves and unisons.
        assert!(!augmented_or_diminished(p(4, 0, 4), p(3, 1, 5), false));
        assert!(!augmented_or_diminished(p(0, 0, 4), p(0, 1, 5), false));
        assert!(!augmented_or_diminished(p(0, 0, 4), p(0, 1, 4), false));
        assert!(!augmented_or_diminished(p(2, 0, 4), p(0, 0, 5), false));
    }
}
