//! Choosing clefs and octave lines to fit the music.
//!
//! Where a part does not write its own `#clef`, the clef is the one that suits
//! the music best among those its players read ([`Reading`]); where it does
//! not write its own `#ottava`, very high (or low) passages get an octave line
//! if the instrument uses them. Both follow Gould (*Behind Bars*, "Changing
//! clef", pp. 7–8, "Using ledger lines or octave signs", pp. 32–34, and each
//! instrument's own section):
//!
//! - stay in a clef as long as is practicable: up to three ledger lines
//!   rather than frequent changes, and the usual clef wherever it will do;
//! - an octave line only from the clef no higher (or lower) clef can relieve,
//!   and never for a few isolated notes;
//! - change at a barline, or inside the bar where that saves more reading:
//!   between beats, after rests or between phrases, and never within a tie
//!   (`clefs.changes: "barlines"` keeps clefs to the barlines).
//!
//! Every note that starts on the staff is read in each clef, with and without
//! an octave line, at a cost: its ledger lines, and a little for an unusual
//! clef. Changing costs too, by how well the place suits a change. The
//! cheapest way through the whole staff wins (a shortest path, found by
//! dynamic programming).

use crate::ast::BarType;
use crate::instruments::{ClefKind, Family, Instrument};
use crate::model::{EvKind, Event, Head, Part, Staff, Voice};
use crate::pitch::{Frac, Interval};
use crate::style::Style;

/// Ledger lines beyond which a passage would rather change, when
/// `clefs.ledger-lines` is left alone: the instruments' own limits
/// ([`crate::instruments::Reading`]) are relative to it.
const USUAL_LEDGERS: i32 = 3;
/// A change of clef, wherever it is.
const CLEF_CHANGE: f64 = 4.5;
/// The start or the end of an octave line.
const OCTAVE_CHANGE: f64 = 2.5;
/// Opening in a clef that is not the instrument's usual one.
const UNUSUAL_OPENING: f64 = 2.0;
/// Going back to the start of a repeat in another clef.
const REPEAT_MISMATCH: f64 = 12.0;
/// A change within a tie.
const NEVER: f64 = 1e6;

/// One way of reading the staff: a clef, and an octave line's octaves.
#[derive(Clone, Copy, PartialEq)]
struct State {
    clef: ClefKind,
    ottava: i8,
}

/// The notes that start together on the staff.
struct Slice {
    time: Frac,
    /// When the last note sounding by the end of this slice ends.
    end: Frac,
    /// The lowest and highest written pitch (diatonic), without octave lines.
    low: i32,
    high: i32,
    /// How much its reading counts: less for quick notes, more for long ones.
    weight: f64,
    /// Written `#clef` in force, if the clef is not to be chosen here.
    fixed: Option<ClefKind>,
    /// Whether an octave line may be added here.
    lines: bool,
    /// How badly the place before it suits a change.
    place: f64,
    /// Whether a new clef for it would go at a barline: it is the first in
    /// its bar, and nothing is held over from the bar before.
    at_barline: bool,
}

/// Takes part in the choice: the part's own music on this staff.
fn own(v: &Voice) -> bool {
    !v.cue && v.ossia.is_none()
}

/// The octave line of `e` was added here, not written in the music.
fn added(e: &Event) -> bool {
    e.ottava != 0 && e.ottava_by_hand != Some(true)
}

/// Ledger lines a note at staff position `pos` needs (either side).
fn ledgers(pos: i32) -> i32 {
    ((pos.abs() - 4) / 2).max(0)
}

/// What reading `n` ledger lines costs when `limit` are comfortable.
fn ledger_cost(n: i32, limit: i32) -> f64 {
    let over = n - limit;
    if over > 0 {
        over as f64 * 1.5 + (over - 1) as f64 * 0.5 + 0.6
    } else {
        0.8 * (n as f64 / limit.max(1) as f64).powi(2)
    }
}

/// The clefs players of `inst` read on staff `staff`, the usual one first.
/// In a concert-pitch score, a transposing wind instrument may use the bass
/// clef too (Gould, p. 505): there the clefs only have to suit the conductor.
fn clefs_read(inst: &Instrument, staff: usize, concert: bool) -> Vec<ClefKind> {
    let usual = inst.clefs[staff.min(inst.clefs.len() - 1)];
    let mut out = vec![usual];
    // An organ's pedal staff stays in the bass clef.
    if staff < 2 || inst.id != "organ" {
        out.extend(inst.reading.clefs.iter().filter(|c| **c != usual));
    }
    let wind = matches!(inst.family, Family::Woodwind | Family::Saxophone | Family::Brass);
    if concert && wind && inst.transposing() && inst.transposition.octaves().is_none() && !out.contains(&ClefKind::Bass) {
        out.push(ClefKind::Bass);
    }
    out
}

/// What reading `s` in `st` costs.
fn read_cost(s: &Slice, st: State, inst: &Instrument, clefs: &[ClefKind], style: &Style) -> f64 {
    let lines = style.clefs.ledger_lines as i32;
    let r = &inst.reading;
    let mid = |c: ClefKind| c.info().middle;
    let more = lines - USUAL_LEDGERS;
    let highest = clefs.iter().all(|c| mid(*c) <= mid(st.clef));
    let lowest = clefs.iter().all(|c| mid(*c) >= mid(st.clef));
    // Above the highest clef and below the lowest, only an octave line helps.
    let above = if highest && r.octave_above > 0 { r.octave_above as i32 + more } else { lines };
    let below = if lowest && r.octave_below > 0 {
        r.octave_below as i32 + more
    } else if st.clef == clefs[0] && r.low_ledgers > 0 {
        r.low_ledgers as i32 + more
    } else {
        lines
    };
    let shift = 7 * st.ottava as i32;
    let reading = |clef: ClefKind, shift: i32| {
        let (hi, lo) = (s.high - shift - mid(clef), s.low - shift - mid(clef));
        (ledgers(hi.max(0)), ledgers(lo.min(0)))
    };
    let (up, down) = reading(st.clef, shift);
    // Where the only other way is an octave line, ledger lines up to the
    // limit are as good as none: "always use ledger lines in preference to
    // octave signs" (Gould, p. 33).
    let side = |n: i32, limit: i32, line: bool| if line && n <= limit { 0.05 * n as f64 } else { ledger_cost(n, limit.max(1)) };
    let mut cost = side(up, above, highest && r.octave_above > 0) + side(down, below, lowest && r.octave_below > 0);
    // A less usual clef is for what the usual ones cannot take: "use the
    // lowest-pitched clef where possible" (Gould, p. 393).
    if s.fixed.is_none() {
        let rank = clefs.iter().position(|c| *c == st.clef).unwrap_or(0);
        if rank > 0 {
            cost += 0.15 * rank as f64;
            if clefs[..rank].iter().any(|c| {
                let (u, d) = reading(*c, 0);
                u <= 1 && d <= 1
            }) {
                cost += 1.0;
            }
        }
    }
    if st.ottava != 0 {
        // Two octaves only where one leaves many ledger lines.
        let (each, fits) = if st.ottava.abs() > 1 { (0.75, 2) } else { (0.25, 1) };
        cost += each;
        let nearer = 7 * (st.ottava - st.ottava.signum()) as i32;
        let (u, d) = reading(st.clef, nearer);
        if u <= fits && d <= fits {
            cost += 1.5;
        }
    }
    cost * s.weight
}

/// May `st` be used for `s`, by a player of `inst` reading `clefs`?
fn allowed(s: &Slice, st: State, inst: &Instrument, clefs: &[ClefKind]) -> bool {
    match s.fixed {
        Some(c) if c != st.clef => return false,
        None if !clefs.contains(&st.clef) => return false,
        _ => {}
    }
    if st.ottava == 0 {
        return true;
    }
    let mid = |c: ClefKind| c.info().middle;
    let r = &inst.reading;
    let reach = if r.two_octaves { 2 } else { 1 };
    s.lines
        && st.ottava.abs() <= reach
        && if st.ottava > 0 { r.octave_above > 0 && clefs.iter().all(|c| mid(*c) <= mid(st.clef)) } else { r.octave_below > 0 && clefs.iter().all(|c| mid(*c) >= mid(st.clef)) }
}

/// Whether the clef at `t` is written in the music (or chosen by a cue).
fn by_hand(staff: &Staff, t: Frac) -> bool {
    staff.clefs_by_hand.iter().rev().find(|r| r.0 <= t).is_some_and(|r| r.1)
}

/// How badly the start of `t` suits a change of clef or octave: 0 at a
/// barline, more between beats, most inside one (Gould, pp. 7–8).
fn place(staff: &Staff, t: Frac, last_end: Frac) -> f64 {
    let bar = &staff.bars[staff.bar_at(t)];
    let mut cost: f64 = if t == bar.start {
        0.0
    } else {
        let off = bar.offset(t);
        let whole = |unit: Frac| off == unit * Frac::int(off.floor_div(unit));
        if bar.time.beats().contains(&off) {
            // Between beats: best where no beam runs through.
            let beamed = staff.voices.iter().filter(|v| own(v)).any(|v| {
                let next = v.events.partition_point(|e| e.time < t);
                let short = |e: &Event| e.kind == EvKind::Note && e.log >= 3 && bar.beam_group_at(e.time, bar.groups_for(e, true)) == bar.beam_group_at(t, bar.groups_for(e, true));
                next > 0 && short(&v.events[next - 1]) && v.events.get(next).is_some_and(|e| short(e))
            });
            if beamed { 3.0 } else { 1.0 }
        } else if whole(Frac::new(1, 4)) || bar.free && whole(Frac::new(1, 8)) {
            3.0
        } else if whole(Frac::new(1, 8)) {
            4.5
        } else {
            9.0
        }
    };
    // After rests: the first note of an entry.
    if last_end < t {
        cost *= 0.5;
    }
    let mut slurred: f64 = 0.0;
    let mut new_phrase = false;
    for v in staff.voices.iter().filter(|v| own(v)) {
        // The first event of the voice from `t` on, and the one before it.
        let next = v.events.partition_point(|e| e.time < t);
        let before = next.checked_sub(1).map(|i| &v.events[i]);
        let starts = v.events.get(next).is_some_and(|e| e.time == t);
        let ended = before.is_some_and(|e| e.end() == t);
        for &(a, b) in &v.slurs {
            if a < next && next <= b {
                slurred = 3.0;
            } else if starts && a == next || ended && b + 1 == next {
                new_phrase = true;
            }
        }
        if v.tuplets.iter().any(|tu| tu.first < next && next <= tu.last) {
            cost += 8.0;
        }
        let Some(e) = before.filter(|e| e.kind == EvKind::Note) else { continue };
        if ended {
            if e.heads.iter().any(|h| h.tie) {
                return NEVER;
            }
            // A slide's slope shows the interval only in one clef.
            if e.techniques.iter().any(|x| x.0.to_next()) {
                cost += 6.0;
            }
        } else if e.end() > t {
            // Held in another voice.
            cost += 4.0;
        }
    }
    // "Between phrases, wherever this occurs in the bar."
    if slurred == 0.0 && new_phrase {
        cost *= 0.3;
    }
    cost + slurred
}

fn slices(staff: &Staff, style: &Style, written: &dyn Fn(&Event, &Head) -> i32) -> Vec<Slice> {
    let mut out: Vec<Slice> = vec![];
    let mut evs: Vec<&Event> = staff.voices.iter().filter(|v| own(v)).flat_map(|v| &v.events).filter(|e| e.kind == EvKind::Note && e.cue.is_none()).collect();
    evs.sort_by_key(|e| e.time);
    for e in evs {
        if e.is_rhythmic_slash(&style.noteheads.shape) {
            continue;
        }
        let hand = if e.ottava_by_hand == Some(true) { 7 * e.ottava as i32 } else { 0 };
        let mut low = i32::MAX;
        let mut high = i32::MIN;
        for h in e.heads.iter().chain(e.graces.iter().flat_map(|g| &g.heads)) {
            let d = written(e, h) - hand;
            low = low.min(d);
            high = high.max(d);
        }
        if low > high {
            continue;
        }
        let lines = match e.ottava_by_hand {
            Some(hand) => !hand,
            None => style.clefs.octave_lines,
        };
        let weight = match e.dur.f64() {
            d if d >= 0.75 => 2.0,
            d if d >= 0.5 => 1.5,
            d => (d * 8.0).sqrt().clamp(0.4, 1.0),
        };
        match out.last_mut() {
            Some(s) if s.time == e.time => {
                s.low = s.low.min(low);
                s.high = s.high.max(high);
                s.end = s.end.max(e.end());
                s.weight = s.weight.max(weight);
                s.lines &= lines;
            }
            last => {
                let end = last.map_or(e.end(), |s| s.end.max(e.end()));
                out.push(Slice { time: e.time, end, low, high, weight, fixed: by_hand(staff, e.time).then(|| staff.clef_at(e.time)), lines, place: 0.0, at_barline: false });
            }
        }
    }
    let mut last_end = Frac::ZERO;
    let mut before = Frac::new(-1, 1);
    for s in &mut out {
        s.place = place(staff, s.time, last_end);
        let bar = staff.bars[staff.bar_at(s.time)].start;
        s.at_barline = last_end <= bar && before < bar;
        last_end = s.end;
        before = s.time;
    }
    out
}

/// The repeated sections of the staff: where each starts and ends.
fn repeats(staff: &Staff) -> Vec<(Frac, Frac)> {
    let mut signs: Vec<(Frac, bool)> = vec![];
    for b in &staff.bars {
        if b.repeat_start {
            signs.push((b.start, true));
        }
        if matches!(b.bar_end, BarType::RepeatEnd | BarType::RepeatBoth) {
            signs.push((b.end(), false));
        }
    }
    for (t, k) in &staff.inner_bars {
        if matches!(k, BarType::RepeatEnd | BarType::RepeatBoth) {
            signs.push((*t, false));
        }
        if matches!(k, BarType::RepeatStart | BarType::RepeatBoth) {
            signs.push((*t, true));
        }
    }
    signs.sort();
    let mut from = Frac::ZERO;
    let mut out = vec![];
    for (t, start) in signs {
        if start {
            from = t;
        } else {
            out.push((from, t));
        }
    }
    out
}

/// Choose the clefs of `staff` and add its octave lines. `written` gives a
/// note's written pitch (diatonic) without any octave line.
///
/// Staff positions are left to the caller, as they follow from the clefs and
/// the events' `ottava`.
pub(crate) fn choose(staff: &mut Staff, part: &Part, concert: bool, style: &Style, written: &dyn Fn(&Event, &Head) -> i32) {
    if staff.percussion || staff.tab.is_some() || staff.bars.is_empty() {
        return;
    }
    // The staff's row, and the instruments played on it: not every one of a
    // player's, if they have staves of their own ([`crate::doubling`]).
    let place = staff.place.clone();
    let si = place.as_ref().map_or(staff.index_in_part, |p| p.row);
    let taken_up: Vec<(Frac, &Instrument)> = match &place {
        Some(p) => p.instruments.iter().filter(|i| !i.0.is_zero()).copied().collect(),
        None => part.changes.iter().map(|c| (c.time, c.instrument)).collect(),
    };
    // Nothing to choose: one clef, no octave lines.
    let insts: Vec<&Instrument> = std::iter::once(part.instrument_on(place.as_ref(), Frac::ZERO)).chain(taken_up.iter().map(|c| c.1)).collect();
    if insts.iter().all(|i| i.percussion || clefs_read(i, si, concert).len() == 1 && i.reading.octave_above == 0 && i.reading.octave_below == 0) {
        return;
    }
    let slices = slices(staff, style, written);
    if slices.is_empty() {
        return;
    }

    // Every clef in play, and every state.
    let mut kinds: Vec<ClefKind> = vec![];
    for c in insts.iter().flat_map(|i| clefs_read(i, si, concert)).chain(slices.iter().filter_map(|s| s.fixed)) {
        if !kinds.contains(&c) {
            kinds.push(c);
        }
    }
    let states: Vec<State> = kinds.iter().flat_map(|&clef| [0, 1, -1, 2, -2].map(|ottava| State { clef, ottava })).collect();
    let (ns, nk) = (states.len(), kinds.len());
    let clef_of = |s: usize| s / 5;

    // ── the cheapest way through ──
    // Kept for each state and each clef the repeated section began in.
    let reps = repeats(staff);
    let mut cost = vec![f64::INFINITY; ns * nk];
    let mut back: Vec<Vec<u32>> = Vec::with_capacity(slices.len());
    let mut chosen_inst: Option<&Instrument> = None;
    let barlines_only = style.clefs.changes == "barlines";
    for (i, s) in slices.iter().enumerate() {
        let inst = part.instrument_on(place.as_ref(), s.time);
        let clefs = clefs_read(inst, si, concert);
        let new_inst = chosen_inst.is_some_and(|p| !std::ptr::eq(p, inst));
        chosen_inst = Some(inst);
        let here: Vec<Option<f64>> = states.iter().map(|st| allowed(s, *st, inst, &clefs).then(|| read_cost(s, *st, inst, &clefs, style))).collect();
        let mut next = vec![f64::INFINITY; ns * nk];
        let mut from = vec![0u32; ns * nk];
        if i == 0 {
            for (b, st) in states.iter().enumerate() {
                if let Some(c) = here[b] {
                    let unusual = s.fixed.is_none() && st.clef != clefs[0];
                    next[b * nk + clef_of(b)] = c + if unusual { UNUSUAL_OPENING } else { 0.0 } + if st.ottava != 0 { OCTAVE_CHANGE } else { 0.0 };
                }
            }
        } else {
            let p = &slices[i - 1];
            let ends = reps.iter().any(|r| p.time < r.1 && r.1 <= s.time);
            let starts = reps.iter().any(|r| p.time < r.0 && r.0 <= s.time) || ends;
            // A long rest hides a change; written clefs and new instruments
            // change whatever it costs.
            let rested = s.time - p.end >= staff.bars[staff.bar_at(s.time)].len;
            let ease = if rested { 0.4 } else { 1.0 };
            let free = s.fixed.is_some() || p.fixed.is_some() || new_inst;
            for (b, st) in states.iter().enumerate() {
                let Some(c) = here[b] else { continue };
                for (a, pst) in states.iter().enumerate() {
                    let mut change = 0.0;
                    if st.clef != pst.clef && !free {
                        change += CLEF_CHANGE;
                        if barlines_only && !s.at_barline {
                            change += NEVER;
                        }
                    }
                    if st.ottava != pst.ottava {
                        change += OCTAVE_CHANGE * ((st.ottava != 0) as i32 + (pst.ottava != 0) as i32) as f64;
                    }
                    if change > 0.0 {
                        change = (change + s.place) * ease;
                    }
                    for r in 0..nk {
                        let before = cost[a * nk + r];
                        if !before.is_finite() {
                            continue;
                        }
                        let again = if ends && r != clef_of(a) { REPEAT_MISMATCH } else { 0.0 };
                        let to = b * nk + if starts { clef_of(b) } else { r };
                        let total = before + again + change + c;
                        if total < next[to] - 1e-9 {
                            next[to] = total;
                            from[to] = (a * nk + r) as u32;
                        }
                    }
                }
            }
        }
        cost = next;
        back.push(from);
    }
    // A repeat that ends with the music.
    let last = slices.last().unwrap().time;
    if reps.iter().any(|r| r.1 > last) {
        for a in 0..ns {
            for r in 0..nk {
                if r != clef_of(a) {
                    cost[a * nk + r] += REPEAT_MISMATCH;
                }
            }
        }
    }
    let mut at = (0..cost.len()).fold(0, |m, k| if cost[k] < cost[m] { k } else { m });
    let mut path = vec![states[0]; slices.len()];
    for i in (0..slices.len()).rev() {
        path[i] = states[at / nk];
        at = back[i][at] as usize;
    }

    // ── the clefs ──
    let old = std::mem::take(&mut staff.clefs);
    let regions = staff.clefs_by_hand.clone();
    let mut clefs: Vec<(Frac, ClefKind)> = vec![];
    // Written clefs stay as they are.
    for (k, &(t, hand)) in regions.iter().enumerate() {
        if hand {
            let until = regions.get(k + 1).map(|r| r.0);
            if let Some(c) = old.iter().rev().find(|c| c.0 <= t) {
                clefs.push((t, c.1));
            }
            clefs.extend(old.iter().filter(|c| c.0 > t && until.is_none_or(|u| c.0 < u)));
        }
    }
    for (i, s) in slices.iter().enumerate() {
        if s.fixed.is_some() {
            continue;
        }
        let region = regions.iter().rev().find(|r| r.0 <= s.time).map_or(Frac::ZERO, |r| r.0);
        let prev = i.checked_sub(1).map(|p| (&slices[p], path[p].clef));
        let t = match prev {
            // The opening clef, or the first after a written one.
            None => region,
            Some((p, _)) if p.time < region => region,
            Some((_, c)) if c == path[i].clef => continue,
            Some((p, _)) => match taken_up.iter().rev().find(|c| c.0 > p.time && c.0 <= s.time) {
                Some(c) => c.0,
                // Before the barline, even if rests come first.
                None => {
                    let bar = staff.bars[staff.bar_at(s.time)].start;
                    if s.at_barline { bar } else { s.time }
                }
            },
        };
        clefs.retain(|c| c.0 != t);
        clefs.push((t, path[i].clef));
    }
    clefs.sort_by_key(|c| c.0);
    if clefs.first().is_none_or(|c| !c.0.is_zero()) {
        clefs.insert(0, (Frac::ZERO, old[0].1));
    }
    // A clef already in force is not drawn again.
    clefs.dedup_by(|b, a| a.1 == b.1);
    // Except where the staff itself starts partway.
    for (t, _) in place.iter().flat_map(|p| &p.spans).filter(|s| !s.0.is_zero()) {
        let k = clefs.partition_point(|c| c.0 <= *t);
        if clefs[k - 1].0 != *t {
            clefs.insert(k, (*t, clefs[k - 1].1));
        }
    }
    staff.clefs = clefs;

    // ── the octave lines ──
    let mut lines: Vec<(Frac, Frac, i8)> = vec![];
    for (i, s) in slices.iter().enumerate() {
        let o = path[i].ottava;
        if o == 0 {
            continue;
        }
        let end = s.end;
        match lines.last_mut() {
            // It goes on across short rests (Gould, p. 30).
            Some(l) if i > 0 && path[i - 1] == path[i] && s.time - l.1 < staff.bars[staff.bar_at(s.time)].len => l.1 = end,
            _ => lines.push((s.time, end, o)),
        }
    }
    for k in 1..lines.len() {
        lines[k - 1].1 = lines[k - 1].1.min(lines[k].0);
    }
    // A note held from the line past its end does not stretch it over the
    // notes read in place.
    for l in &mut lines {
        if let Some((s, _)) = slices.iter().zip(&path).find(|(s, p)| s.time > l.0 && s.time < l.1 && p.ottava != l.2) {
            l.1 = s.time;
        }
    }
    for e in staff.voices.iter_mut().filter(|v| own(v)).flat_map(|v| &mut v.events) {
        if e.ottava_by_hand != Some(true) {
            e.ottava = lines.iter().find(|l| e.time >= l.0 && e.time < l.1).map_or(0, |l| l.2);
        }
    }
    staff.octave_lines = lines;
}

/// Take back the octave lines [`choose`] added: the notes' written pitches
/// are as they are read in place.
pub(crate) fn without_lines(staff: &mut Staff) {
    for e in staff.voices.iter_mut().flat_map(|v| &mut v.events) {
        if added(e) {
            let o = std::mem::take(&mut e.ottava) as i32;
            for h in e.heads.iter_mut().chain(e.graces.iter_mut().flat_map(|g| g.heads.iter_mut())).chain(&mut e.sounding) {
                h.written = h.written.transpose(Interval::new(7 * o, 12 * o));
            }
        }
    }
    staff.octave_lines.clear();
}

/// Choose again for a staff whose music has changed since its written pitches
/// were worked out (players sharing a staff, a divided section's staves).
pub(crate) fn choose_again(staff: &mut Staff, part: &Part, concert: bool, style: &Style) {
    if staff.percussion || staff.tab.is_some() {
        return;
    }
    without_lines(staff);
    choose(staff, part, concert, style, &|e, h| h.written.diatonic() + 7 * e.ottava as i32);
    let clefs = staff.clefs.clone();
    for e in staff.voices.iter_mut().flat_map(|v| &mut v.events) {
        let o = if added(e) { e.ottava as i32 } else { 0 };
        let middle = clefs.iter().rev().find(|c| c.0 <= e.time).map_or(clefs[0].1, |c| c.1).info().middle;
        for h in e.heads.iter_mut().chain(e.graces.iter_mut().flat_map(|g| g.heads.iter_mut())).chain(&mut e.sounding) {
            if o != 0 {
                h.written = h.written.transpose(Interval::new(-7 * o, -12 * o));
            }
            h.pos = h.written.diatonic() - middle;
        }
        e.heads.sort_by_key(|h| (h.pos, h.written.alter));
    }
}

#[cfg(test)]
mod tests {
    use crate::instruments::ClefKind::{self, *};
    use crate::pitch::Frac;
    use crate::Options;
    use serde_json::json;

    fn styled(src: &str, style: serde_json::Value) -> crate::model::Built {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let opts = Options { style, ..Default::default() };
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        crate::model::build(&sources, &doc, &opts, &style, &mut diags)
    }
    fn score(src: &str) -> crate::model::Built {
        styled(src, json!({}))
    }
    /// The clefs of the first staff: when each starts, in whole notes.
    fn clefs(src: &str) -> Vec<(f64, ClefKind)> {
        score(src).staves[0].clefs.iter().map(|c| (c.0.f64(), c.1)).collect()
    }
    fn lines(src: &str) -> Vec<(f64, f64, i8)> {
        score(src).staves[0].octave_lines.iter().map(|l| (l.0.f64(), l.1.f64(), l.2)).collect()
    }

    #[test]
    fn clefs_the_instrument_reads() {
        // Low, then two high bars, then low.
        let part = |i: &str, o: &str| clefs(&format!("#part({i})[ c4 d e f | g'{o}8 a b c b c b a | a4 b c b | c,,{}1 | c1 ]", o.replace('\'', ",")));
        assert_eq!(part("cello", "'"), [(0.0, Bass), (1.0, Treble), (3.0, Bass)]);
        assert_eq!(part("bassoon", ""), [(0.0, Bass), (1.0, Tenor), (3.0, Bass)]);
        // Never one the player does not read.
        assert_eq!(part("tuba", "'"), [(0.0, Bass)]);
        assert_eq!(part("trumpet", "'"), [(0.0, Treble)]);
        // A few ledger lines are no reason to change.
        assert_eq!(clefs("#part(cello)[ c4 e g b | c d c b | g1 ]"), [(0.0, Bass)]);
        // Nor is one high note.
        assert_eq!(clefs("#part(cello)[ c4 e g b | e' c,, g' e | c1 ]"), [(0.0, Bass)]);
        // The opening clef fits what is played first.
        assert_eq!(clefs("#part(viola)[ g''4 a b a | g a b c | b1 ]"), [(0.0, Treble)]);
        // The horn's bass clef is for its lowest notes.
        assert_eq!(clefs("#part(horn)[ c4 g e c | c,4 b a g | f1 ]"), [(0.0, Treble), (1.0, Bass)]);
    }

    #[test]
    fn concert_scores_may_use_the_bass_clef() {
        let part = "#part(bass-clarinet)[ c,,4 e g c | c,8 d e f g a b c | c,1 ]";
        assert_eq!(clefs(part), [(0.0, Treble)]);
        assert_eq!(clefs(&format!("#transpose(concert)\n{part}")), [(0.0, Bass)]);
    }

    #[test]
    fn changes_at_good_places() {
        // Before the barline of the entry, after rests.
        assert_eq!(clefs("#part(cello)[ c4 d e f | R | r2 e''4 g | a g f e | d1 ]"), [(0.0, Bass), (2.0, Treble)]);
        // Not inside a tie: before or after it.
        for (t, _) in &clefs("#part(cello)[ c4 d e a'~ | a a' g a | g a g a | g1 ]")[1..] {
            assert_ne!(*t, 1.0);
        }
        // Inside the bar where the music leaps there; or only at barlines.
        let leap = "#part(cello)[ c4 e g8 a b c | c,4 e g''8 a b g | c4 b a g | c,,,1 ]";
        assert_eq!(clefs(leap), [(0.0, Bass), (1.5, Treble), (3.0, Bass)]);
        let at_barlines = |src: &str| styled(src, json!({"clefs.changes": "barlines"})).staves[0].clefs.clone();
        assert_eq!(at_barlines(leap), [(Frac::ZERO, Bass), (Frac::int(1), Treble), (Frac::int(3), Bass)]);
        // An entry after rests changes at the barline either way.
        let entry = "#part(cello)[ c4 d e f | r2 g''4 a | b a g f | e1 ]";
        assert_eq!(clefs(entry), [(0.0, Bass), (1.0, Treble)]);
        assert_eq!(at_barlines(entry), [(Frac::ZERO, Bass), (Frac::int(1), Treble)]);
        // Never while a note is held over the barline, but `#clef(auto)` may.
        assert_eq!(at_barlines("#part(cello)[ c4 d e f | #clef(bass) g2 #clef(auto) g''4 a | b a g f | e1 ]").len(), 2);
        // A repeated section ends in the clef it starts in.
        let c = clefs("#part(cello)[ |: c4 d e f | g'8 a b c d c b a | g4 a b c | c a g e :| c,,1 ]");
        assert_eq!(c.iter().rev().find(|c| c.0 < 4.0).unwrap().1, c[0].1, "{c:?}");
    }

    #[test]
    fn written_clefs_hold() {
        assert_eq!(clefs("#part(cello)[ #clef(tenor) c4 d e f | c,1 | c,1 ]"), [(0.0, Tenor)]);
        assert_eq!(clefs("#part(cello)[ #clef(bass) e''4 f g a | #clef(auto) b a g f | e1 ]"), [(0.0, Bass), (1.0, Treble)]);
        let high = "#part(cello)[ e''4 f g a | b a g f | e1 ]";
        assert_eq!(clefs(high), [(0.0, Treble)]);
        assert_eq!(styled(high, json!({"clefs.auto": false})).staves[0].clefs, [(Frac::ZERO, Bass)]);
        // More ledger lines, fewer changes.
        let mid = "#part(viola)[ c4 d e f | g'8 a b a g a b a | g4 b a g | c,1 | c, ]";
        assert_eq!(clefs(mid).len(), 3);
        assert_eq!(styled(mid, json!({"clefs.ledger-lines": 5})).staves[0].clefs.len(), 1);
    }

    #[test]
    fn octave_lines() {
        let high = "g'''8 a b c d c b a | g4 a b g";
        assert_eq!(lines(&format!("#part(violin)[ g4 a b a | {high} | g,,1 ]")), [(1.0, 3.0, 1)]);
        assert_eq!(lines(&format!("#part(oboe)[ g4 a b a | {high} | g,,1 ]")), []);
        // Written pitches go down an octave under the line.
        let s = score(&format!("#part(violin)[ {high} ]"));
        let h = &s.staves[0].voices[0].events[0].heads[0];
        assert_eq!((h.pitch.octave - h.written.octave, h.pos), (1, h.written.diatonic() - 34));
        // A cello moves to the treble clef instead.
        assert_eq!(lines("#part(cello)[ e''4 f g a | b a g f | e1 ]"), []);
        // One high note keeps its ledger lines.
        assert_eq!(lines("#part(violin)[ g'4 a b c | g'4 c, b g | c,1 ]"), []);
        // Below the bass clef too, on a piano.
        assert_eq!(lines("#part(piano)[ #staff[ c1 | c ] #staff[ c,,4 b a b | c b a a ] ]"), []);
        assert!(score("#part(piano)[ #staff[ c1 | c ] #staff[ c,,4 b a b | c b a a ] ]").staves[1].octave_lines.iter().all(|l| l.2 == -1));
        assert_eq!(score("#part(piano)[ #staff[ c1 | c ] #staff[ c,,4 b a b | c b a a ] ]").staves[1].octave_lines.len(), 1);
    }

    #[test]
    fn written_octave_lines_hold() {
        let s = |cmd: &str| lines(&format!("#part(violin)[ {cmd} g'''8 a b c d c b a | #ottava(auto) g4 a b g ]"));
        assert_eq!(s(""), [(0.0, 2.0, 1)]);
        assert_eq!(s("#ottava(0)"), [(1.0, 2.0, 1)]);
        assert_eq!(s("#ottava(1)"), [(1.0, 2.0, 1)]);
        let off = styled("#part(violin)[ g'''8 a b c d c b a | g4 a b g ]", json!({"clefs.octave-lines": false}));
        assert!(off.staves[0].octave_lines.is_empty());
    }

    #[test]
    fn cues_condensing_and_divisi() {
        // A cue shows the cued part's chosen clef, then the part's own again.
        let src = "#part(clarinet)[ c4 d e f | #cue(@cello)[ R*2 ] | g a b c ]\n#part(cello)[ c4 d e f | c''8 d e f g f e d | c4 e g e | c,,1 ]";
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let opts = Options { part: Some("clarinet".into()), ..Default::default() };
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        let s = crate::model::build(&sources, &doc, &opts, &style, &mut diags);
        assert_eq!(s.staves[0].clefs, [(Frac::ZERO, Treble)]);
        // Two flutes on one staff share an octave line; each note is read under it.
        let s = styled("#part(flute1)[ g'''4 a b c | d c b a ]\n#part(flute2)[ e''4 f g a | b a g f ]", json!({"condense.enabled": true}));
        assert_eq!((s.staves.len(), s.staves[0].octave_lines.len()), (1, 1));
        for e in s.staves[0].voices.iter().flat_map(|v| &v.events) {
            for h in &e.heads {
                assert_eq!((h.pitch.diatonic() - h.written.diatonic(), h.pos), (7, h.written.diatonic() - 34));
            }
        }
        // Each divided staff has its own clef.
        let s = score("#part(cello)[ c4 d e f | #divisi(mode: staves)[ c''4 d e f | g f e d ][ c4 d e f | g f e d ] | c1 ]");
        let at = |i: usize| s.staves[i].clef_at(Frac::int(1));
        let n = s.staves.len();
        assert_eq!((at(n - 2), at(n - 1)), (Treble, Bass));
    }

    #[test]
    fn accidentals_are_repeated_in_a_new_clef() {
        let acc = |src: &str| score(src).staves[0].voices[0].events.iter().flat_map(|e| e.heads.iter().map(|h| h.accidental.is_some())).collect::<Vec<_>>();
        assert_eq!(acc("#part(cello)[ cs4 cs #clef(tenor) cs cs ]"), [true, false, true, false]);
        // The same place on the staff, an octave higher under the line.
        assert_eq!(acc("#part(violin)[ cs4 cs #ottava(1) cs' cs ]"), [true, false, true, false]);
    }
}
