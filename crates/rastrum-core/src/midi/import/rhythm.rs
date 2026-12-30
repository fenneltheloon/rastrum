//! Rhythm: the times of notes rounded to note values, and written as notes,
//! ties, rests and tuplets.

use super::voices::Chord;
use super::{quarters, Bar, Struck, Timed};
use crate::ast::Duration;
use crate::model::{beat_rests, TimeSig};
use crate::pitch::Frac;
use crate::write::{self, Event, Item, Tone};

/// Whether notes were played by hand rather than written by a program: they
/// start between the places where notes are written.
pub(super) fn is_played(notes: &[Struck]) -> bool {
    // Fifths and sevenths of a beat have to be all but exact.
    let off = |n: &&Struck| [(8.0, 0.012), (6.0, 0.012), (5.0, 0.004), (7.0, 0.004)].iter().all(|(d, by)| ((n.start * d).round() / d - n.start).abs() > *by);
    notes.len() >= 8 && notes.iter().filter(off).count() * 100 > notes.len() * 35
}

/// How the times of notes are to be taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Timing {
    /// Starts and ends are where they are written.
    Exact,
    /// They start where they are written, but sound for a part of their
    /// length only, as sequencers phrase them.
    Phrased,
    Played,
}

/// How a track was made.
pub(super) fn timing(notes: &[Struck]) -> Timing {
    if is_played(notes) {
        return Timing::Played;
    }
    let mut starts: Vec<f64> = notes.iter().map(|n| n.start).collect();
    starts.sort_by(f64::total_cmp);
    let odd = |n: &&Struck| {
        let next = starts.get(starts.partition_point(|s| *s < n.end - 0.04));
        let goes_on = next.is_some_and(|s| s - n.end <= 0.12 * (s - n.start));
        !goes_on && [8.0, 6.0].iter().all(|d| ((n.end * d).round() / d - n.end).abs() > 0.012)
    };
    let n = notes.iter().filter(odd).count();
    if n >= 4 && n * 100 > notes.len() * 25 { Timing::Phrased } else { Timing::Exact }
}

/// A beat, or an eighth in meters of eighths, and how many equal parts it is
/// rounded to.
#[derive(Clone, Copy, Debug)]
struct Cell {
    start: Frac,
    /// How long it would be if the bar did not end in it.
    len: Frac,
    parts: i64,
}

/// Where the notes of a player may start and end.
pub(super) struct Grid {
    cells: Vec<Cell>,
    end: Frac,
    timing: Timing,
}

/// How notes are divided, and how much worse than whole beats that is: a
/// finer division has to fit better by as much, in quarters.
const WRITTEN: [(i64, f64); 10] = [(1, 0.0), (2, 0.002), (4, 0.004), (3, 0.005), (8, 0.008), (6, 0.008), (5, 0.012), (16, 0.014), (7, 0.016), (12, 0.016)];
const PLAYED: [(i64, f64); 6] = [(1, 0.0), (2, 0.015), (4, 0.03), (3, 0.04), (6, 0.07), (8, 0.09)];

/// Where notes end, in quarters, without the gap that is left before the
/// next note, or the bit by which they run into it.
fn ends(notes: &[Struck], timing: Timing) -> Vec<f64> {
    let mut starts: Vec<f64> = notes.iter().map(|n| n.start).collect();
    starts.sort_by(f64::total_cmp);
    let (gap, over, part) = match timing {
        Timing::Exact => (0.2, 0.04, 0.55),
        Timing::Phrased => (1.0, 0.04, 0.45),
        Timing::Played => (0.3, 0.25, 0.55),
    };
    notes
        .iter()
        .map(|n| {
            let len = n.end - n.start;
            let from = starts.partition_point(|s| *s < n.end - over);
            // The onsets near its end, the closest first.
            let near = starts[from..].iter().take_while(|s| **s <= n.end + gap).filter(|s| **s > n.start + 0.05);
            let fits = near.filter(|s| if **s < n.end { n.end - **s <= 0.3 * len } else { **s - n.end <= part * (**s - n.start) });
            if let Some(s) = fits.min_by(|a, b| (*a - n.end).abs().total_cmp(&(*b - n.end).abs())) {
                return *s;
            }
            let beat = (n.end * 2.0).ceil() / 2.0;
            let short = if timing == Timing::Phrased { part * (beat - n.start) } else { 0.12 };
            if beat - n.end < short { beat } else { n.end }
        })
        .collect()
}

impl Grid {
    pub fn new(notes: &[Struck], bars: &[Bar], timing: Timing) -> Grid {
        let ends = ends(notes, timing);
        let mut starts: Vec<f64> = notes.iter().map(|n| n.start).collect();
        starts.sort_by(f64::total_cmp);
        let mut stops = if timing == Timing::Exact { ends } else { vec![] };
        stops.sort_by(f64::total_cmp);
        let mut cells = vec![];
        for b in bars {
            let len = Frac::new(1, b.time.den.max(4) as i64);
            let mut at = b.start;
            while at < b.start + b.len {
                let whole = at + len <= b.start + b.len;
                let (from, size) = (quarters(at), quarters(len));
                // Those just before belong to it as well: they are late or
                // early by chance.
                let inside = |v: &[f64]| -> Vec<f64> {
                    let i = v.partition_point(|t| *t < from - 1e-6);
                    v[i..].iter().take_while(|t| **t < from + size - 1e-6).map(|t| t - from).collect()
                };
                let (on, off) = (inside(&starts), inside(&stops));
                let kinds = if timing == Timing::Played { &PLAYED[..] } else { &WRITTEN[..] };
                let cost = |&(parts, worse): &(i64, f64)| {
                    let step = size / parts as f64;
                    let miss = |t: &f64| ((t / step).round() * step - t).abs();
                    let mean = |v: &[f64]| v.iter().map(miss).sum::<f64>() / v.len().max(1) as f64;
                    let merged = on.windows(2).filter(|w| w[1] - w[0] > 0.08 && (w[0] / step).round() == (w[1] / step).round()).count();
                    mean(&on) + 0.3 * mean(&off) + 0.05 * merged as f64 + worse
                };
                let usable = kinds.iter().filter(|(n, _)| {
                    let dyadic = n.count_ones() == 1;
                    // Nothing shorter than a 128th, and one kind of tuplet in
                    // an eighth.
                    (dyadic || whole && size > 0.3) && (size > 0.9 || matches!(n, 1..=4 | 8))
                });
                let parts = usable.min_by(|a, b| cost(a).total_cmp(&cost(b))).map_or(1, |k| k.0);
                cells.push(Cell { start: at, len, parts });
                at = at + len;
            }
        }
        let end = bars.last().map_or(Frac::ZERO, |b| b.start + b.len);
        Grid { cells, end, timing }
    }

    fn cell(&self, t: f64) -> &Cell {
        &self.cells[self.cells.partition_point(|c| quarters(c.start) <= t + 1e-6).saturating_sub(1)]
    }

    fn nearest(&self, t: f64) -> Frac {
        let c = self.cell(t);
        let step = c.len / Frac::int(c.parts);
        let k = ((t - quarters(c.start)) / quarters(step)).round() as i64;
        // Into the next cell at the most, which may start sooner.
        let next = self.cells.iter().skip(self.cells.partition_point(|x| x.start <= c.start)).map(|x| x.start).next().unwrap_or(self.end);
        (c.start + step * Frac::int(k.max(0))).min(next)
    }

    /// The notes at the nearest places on the grid.
    pub fn round(&self, notes: &[Struck]) -> Vec<Timed> {
        let mut out: Vec<Timed> = vec![];
        for (n, end) in notes.iter().zip(ends(notes, self.timing)) {
            let start = self.nearest(n.start);
            let mut end = self.nearest(end);
            if end <= start {
                let c = self.cell(quarters(start));
                end = (start + c.len / Frac::int(c.parts)).min(self.end);
            }
            if start < end {
                out.push(Timed { start, end, key: n.key, velocity: n.velocity });
            }
        }
        out.sort_by(|a, b| a.start.cmp(&b.start).then(a.key.cmp(&b.key)).then(b.end.cmp(&a.end)));
        out.dedup_by(|b, a| a.start == b.start && a.key == b.key);
        // A key struck again has been let go.
        let mut last: [Option<usize>; 128] = [None; 128];
        for i in 0..out.len() {
            if let Some(l) = last[out[i].key as usize & 127].replace(i) {
                out[l].end = out[l].end.min(out[i].start);
            }
        }
        out
    }
}

/// Let the notes of a hand that were played go when they would be written to
/// end: with their chord, and without a short rest before what comes next.
pub(super) fn release(notes: &mut [Timed], bars: &[Bar]) {
    let mut i = 0;
    while i < notes.len() {
        let start = notes[i].start;
        let n = notes[i..].iter().take_while(|x| x.start == start).count();
        let ends: Vec<Frac> = notes[i..i + n].iter().map(|x| x.end).collect();
        let bar = &bars[bars.partition_point(|b| b.start <= start).saturating_sub(1)];
        for k in i..i + n {
            let len = notes[k].end - start;
            let mut end = ends.iter().copied().filter(|e| (*e - start).f64() * 0.6 <= len.f64()).max().unwrap_or(notes[k].end);
            let next = notes[i + n..].iter().map(|x| x.start).find(|s| *s >= end).into_iter().chain((bar.start + bar.len >= end).then_some(bar.start + bar.len)).min();
            if let Some(t) = next.filter(|t| (*t - end).f64() <= 0.3 * (*t - start).f64()) {
                end = t;
            }
            let again = notes[i + n..].iter().find(|x| x.key == notes[k].key).map(|x| x.start);
            notes[k].end = again.map_or(end, |a| a.min(end));
        }
        i += n;
    }
}

/// A chord or a rest in a bar, from and to offsets in it.
#[derive(Clone, Copy, Debug)]
struct Span {
    from: Frac,
    to: Frac,
    /// The chord, by its place in the voice.
    chord: Option<usize>,
}

/// The music of a voice, bar by bar. A bar without any is left empty.
pub(super) fn notate(lane: &[Chord], tones: &[Vec<Tone>], bars: &[Bar]) -> Vec<Vec<Item>> {
    let mut first = 0;
    bars.iter()
        .map(|b| {
            let end = b.start + b.len;
            while lane.get(first).is_some_and(|c| c.end <= b.start) {
                first += 1;
            }
            let mut spans: Vec<Span> = vec![];
            let mut at = Frac::ZERO;
            for (i, c) in lane.iter().enumerate().skip(first).take_while(|(_, c)| c.start < end) {
                let (from, to) = (c.start.max(b.start) - b.start, c.end.min(end) - b.start);
                if from >= to {
                    continue;
                }
                if from > at {
                    spans.push(Span { from: at, to: from, chord: None });
                }
                spans.push(Span { from, to, chord: Some(i) });
                at = to;
            }
            if spans.is_empty() {
                return vec![];
            }
            if at < b.len {
                spans.push(Span { from: at, to: b.len, chord: None });
            }
            Music { lane, tones, bar: b, spans }.items()
        })
        .collect()
}

struct Music<'a> {
    lane: &'a [Chord],
    tones: &'a [Vec<Tone>],
    bar: &'a Bar,
    spans: Vec<Span>,
}

fn dyadic(f: Frac) -> bool {
    f.d.count_ones() == 1
}

/// A window of the bar that is a tuplet: `num` notes in the time of `den`.
struct Tuplet {
    from: Frac,
    to: Frac,
    num: u32,
    den: u32,
}

impl Music<'_> {
    fn items(&self) -> Vec<Item> {
        // Where a note starts or ends.
        let points: Vec<Frac> = self.spans.iter().map(|s| s.to).filter(|t| *t < self.bar.len).collect();
        let mut out = vec![];
        let mut at = Frac::ZERO;
        while let Some(&odd) = points.iter().find(|p| **p > at && !dyadic(**p)) {
            let Some(t) = self.tuplet(at, odd, &points) else { break };
            self.plain(at, t.from, &mut out);
            out.push(self.tuplet_item(&t));
            at = t.to;
        }
        self.plain(at, self.bar.len, &mut out);
        out
    }

    /// The tuplet that `odd` is in: the longest whose notes are all of one
    /// value, else the shortest that holds it.
    fn tuplet(&self, after: Frac, odd: Frac, points: &[Frac]) -> Option<Tuplet> {
        let window = |len: Frac| {
            let from = len * Frac::int(odd.floor_div(len));
            (from >= after && from + len <= self.bar.len).then_some((from, from + len))
        };
        let inside = |(a, b): (Frac, Frac)| points.iter().copied().filter(move |p| a < *p && *p < b).map(move |p| (p - a) / (b - a));
        let unit = self.bar.time.den.max(4) as i64;
        for len in [Frac::int(1), Frac::new(1, 2)].into_iter().filter(|_| unit == 4) {
            if let Some((from, to)) = window(len).filter(|w| inside(*w).all(|p| (p * Frac::int(3)).d == 1)) {
                return Some(Tuplet { from, to, num: 3, den: 2 });
            }
        }
        let fits = |w: (Frac, Frac), num: i64| inside(w).all(|p| dyadic(p * Frac::int(num)));
        for len in [Frac::new(1, 4), Frac::new(1, 8)].into_iter().filter(|l| l.d >= unit) {
            let Some(w) = window(len) else { continue };
            // Sixteenth triplets are three to an eighth, where the eighths
            // are there to be seen.
            let half = (w.0 + w.1) / Frac::int(2);
            if len.d == 4 && points.contains(&half) && inside(w).any(|p| (p * Frac::int(3)).d > 1 && !dyadic(p)) && [(w.0, half), (half, w.1)].iter().all(|h| fits(*h, 1) || fits(*h, 3)) {
                continue;
            }
            for (num, den) in [(3, 2), (5, 4), (7, 4)] {
                if fits(w, num) {
                    return Some(Tuplet { from: w.0, to: w.1, num: num as u32, den });
                }
            }
        }
        None
    }

    /// The parts of the spans from `from` to `to`.
    fn cut(&self, from: Frac, to: Frac) -> impl Iterator<Item = Span> + '_ {
        self.spans.iter().filter(move |s| s.from < to && s.to > from).map(move |s| Span { from: s.from.max(from), to: s.to.min(to), chord: s.chord })
    }

    fn plain(&self, from: Frac, to: Frac, out: &mut Vec<Item>) {
        for s in self.cut(from, to) {
            let values = match s.chord {
                Some(_) => note_values(s.from, s.to, &self.bar.time),
                None => beat_rests(s.from, s.to, &self.bar.time).into_iter().map(|(log, dots, len)| (Duration { log, dots }, len)).collect(),
            };
            self.events(s, values, out);
        }
    }

    fn tuplet_item(&self, t: &Tuplet) -> Item {
        let ratio = Frac::new(t.num as i64, t.den as i64);
        let mut items = vec![];
        for s in self.cut(t.from, t.to) {
            let values = write::values((s.to - s.from) * ratio).unwrap_or_default();
            self.events(s, values.into_iter().map(|v| (v, write::length(v) / ratio)).collect(), &mut items);
        }
        // Said where the notes do not show it: they count in the shortest
        // value of a beat.
        let unit = (t.to - t.from) / Frac::int(t.den as i64);
        let usual = t.to - t.from == Frac::new(1, 4);
        let all = |i: &Item| matches!(i, Item::Event(e) if write::length(e.dur) == unit);
        let unit = write::values(unit).filter(|v| v.len() == 1 && !(items.iter().all(all) || usual && t.num == 3)).map(|v| v[0]);
        Item::Tuplet { num: t.num, den: t.den, unit, options: vec![], items }
    }

    /// The notes or rests of these values, tied.
    fn events(&self, s: Span, values: Vec<(Duration, Frac)>, out: &mut Vec<Item>) {
        let mut at = s.from;
        for (dur, len) in values {
            let starts = self.bar.start + at;
            at = at + len;
            let Some(i) = s.chord else {
                out.push(Item::Event(Event::rest(dur)));
                continue;
            };
            let c = &self.lane[i];
            let goes_on = self.bar.start + at < c.end;
            let tones = self.tones[i].iter().map(|t| Tone { tie: goes_on, ..t.clone() }).collect();
            let mut e = Event::note(tones, dur);
            if starts == c.start {
                e.marks = c.marks.clone();
            }
            out.push(Item::Event(e));
        }
    }
}

/// The values of a note from `at` to `to` in a bar, tied where one would
/// hide the beats.
fn note_values(at: Frac, to: Frac, time: &TimeSig) -> Vec<(Duration, Frac)> {
    let mut out = vec![];
    divide(at, to, time, &mut out);
    out
}

fn single(len: Frac) -> Option<Duration> {
    write::values(len).filter(|v| v.len() == 1).map(|v| v[0])
}

fn divide(at: Frac, to: Frac, time: &TimeSig, out: &mut Vec<(Duration, Frac)>) {
    if at >= to {
        return;
    }
    let beats = time.beats();
    let middle = time.len() / Frac::int(2);
    let halves = time.even_beats() == Some(4) && at < middle && middle < to;
    if let Some(d) = single(to - at).filter(|_| shows_beats(at, to, time, &beats, middle, halves)) {
        out.push((d, to - at));
        return;
    }
    let inside: Vec<Frac> = beats.iter().copied().filter(|b| at < *b && *b < to).collect();
    let on_beat = at.is_zero() || beats.contains(&at);
    let cut = if halves {
        middle
    } else if let (Some(first), Some(last)) = (inside.first(), inside.last()) {
        if on_beat { *last } else { *first }
    } else {
        // Within a beat: at the place that divides it most plainly.
        let mut grids = std::iter::successors(Some(1i64), |n| Some(n * 2)).take_while(|n| *n <= at.d.max(to.d)).map(|n| Frac::new(1, n));
        let cut = grids.find_map(|g| Some(g * Frac::int(at.floor_div(g) + 1)).filter(|c| *c < to));
        match cut {
            Some(c) => c,
            None => {
                out.extend(write::values(to - at).unwrap_or_default().into_iter().map(|v| (v, write::length(v))));
                return;
            }
        }
    };
    divide(at, cut, time, out);
    divide(cut, to, time, out);
}

/// Whether one note from `at` to `to` leaves the beats clear.
fn shows_beats(at: Frac, to: Frac, time: &TimeSig, beats: &[Frac], middle: Frac, halves: bool) -> bool {
    if at.is_zero() && to == time.len() {
        return true;
    }
    let next = beats.iter().copied().find(|b| *b > at).unwrap_or(to);
    if to <= next {
        return true;
    }
    let beat = next - beats.iter().copied().rev().find(|b| *b <= at).unwrap_or(Frac::ZERO);
    let on_beat = at.is_zero() || beats.contains(&at);
    let even = beats.first().is_some_and(|b| single(*b).is_some_and(|d| d.dots == 0)) && time.even_beats().is_some();
    if on_beat {
        let ends_on_beat = beats.contains(&to);
        // A half or dotted half on the second of four beats is plain enough.
        let clear = !halves || at.is_zero() || ends_on_beat && even && at < middle;
        return clear && (even || ends_on_beat);
    }
    // Eighth, quarter, eighth.
    even && !halves && to - at == beat && next - at == beat / Frac::int(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(at: (i64, i64), to: (i64, i64), time: (u32, u32)) -> String {
        note_values(Frac::new(at.0, at.1), Frac::new(to.0, to.1), &TimeSig::new(time.0, time.1)).iter().map(|v| write::value(v.0)).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn notes_show_the_beats() {
        assert_eq!(values((0, 1), (1, 1), (4, 4)), "1");
        assert_eq!(values((1, 4), (3, 4), (4, 4)), "2");
        assert_eq!(values((1, 4), (1, 1), (4, 4)), "2.");
        assert_eq!(values((1, 8), (3, 8), (4, 4)), "4");
        assert_eq!(values((3, 8), (5, 8), (4, 4)), "8 8");
        assert_eq!(values((3, 8), (1, 1), (4, 4)), "8 2");
        assert_eq!(values((0, 1), (5, 8), (4, 4)), "2 8");
        assert_eq!(values((1, 4), (5, 8), (4, 4)), "4 8");
        assert_eq!(values((0, 1), (3, 8), (3, 4)), "4.");
        assert_eq!(values((1, 16), (1, 4), (2, 4)), "8.");
        assert_eq!(values((0, 1), (5, 16), (3, 4)), "4 16");
        assert_eq!(values((0, 1), (3, 4), (6, 8)), "2.");
        assert_eq!(values((1, 8), (1, 2), (6, 8)), "4 8");
        assert_eq!(values((0, 1), (1, 2), (6, 8)), "4. 8");
    }

    #[test]
    fn playing_is_told_from_writing() {
        let at = |starts: &[f64]| starts.iter().map(|s| Struck { start: *s, end: s + 0.2, key: 60, velocity: 64 }).collect::<Vec<_>>();
        assert!(!is_played(&at(&[0.0, 0.5, 1.0, 1.333, 1.667, 2.0, 2.25, 3.0])));
        assert!(is_played(&at(&[0.03, 0.46, 1.05, 1.3, 1.62, 2.02, 2.21, 3.04])));
    }
}
