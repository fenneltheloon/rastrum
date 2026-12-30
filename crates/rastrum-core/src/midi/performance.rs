//! The performance: the score as it sounds. Notes with their lengths and
//! loudness, tempos, pedals and swells, in the order they are played.

use std::collections::{BTreeMap, HashMap};

use super::order::Stretch;
use crate::ast::{Articulation, DynPlace, Technique, TempoSpec};
use crate::instruments::{Family, Notehead};
use crate::model::{dur_value, EvKind, Event, Head, Mark, Part, Score, Staff, TimeSig, Voice};
use crate::musicxml::sounds;
use crate::musicxml::text::plain;
use crate::pitch::{Frac, Key, Mode, Pitch};
use crate::style::Style;
use crate::tweak::{Obj, Tweak};

/// The music as it is played. Times and lengths are in whole notes from the
/// start, with every repeat written out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Performance {
    pub title: Option<String>,
    pub composer: Option<String>,
    pub copyright: Option<String>,
    /// When the last bar ends.
    pub end: Frac,
    /// Quarter notes a minute, from each time on.
    pub tempos: Vec<(Frac, f64)>,
    /// Meters, from each time on.
    pub meters: Vec<(Frac, u32, u32)>,
    /// Sharps (or, below 0, flats) and whether the key is minor.
    pub keys: Vec<(Frac, i8, bool)>,
    /// Rehearsal marks.
    pub markers: Vec<(Frac, String)>,
    pub tracks: Vec<Track>,
}

/// What one player plays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub name: String,
    pub notes: Vec<Note>,
    /// General MIDI programs from 0, from each time on. None for a player of
    /// unpitched percussion only.
    pub programs: Vec<(Frac, u8)>,
    /// How far the loudness has swelled or died away since the notes that
    /// sound were struck, 0 to 127 ([`UNSWELLED`] where it has not).
    pub swells: Vec<(Frac, u8)>,
    /// The damper pedal, down or up.
    pub pedals: Vec<(Frac, bool)>,
    /// Syllables as they are sung, with a `-` where the word goes on.
    pub lyrics: Vec<(Frac, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub start: Frac,
    pub end: Frac,
    /// MIDI key: middle C is 60. For percussion, its General MIDI key.
    pub key: u8,
    /// 1 to 127.
    pub velocity: u8,
    pub percussion: bool,
}

/// The level of [`Track::swells`] that leaves notes as loud as they were
/// struck. A swell goes above it, so it is not the most there is.
pub const UNSWELLED: u8 = 90;

/// How loud notes are where no dynamic says it: *mf*.
const NO_DYNAMIC: f64 = 80.0;
/// From one dynamic to the next.
const STEP: f64 = 16.0;

/// What a dynamic does: how loud its own note is, if that differs from what
/// follows, and how loud the music goes on.
fn dynamic(name: &str, now: f64) -> Option<(Option<f64>, f64)> {
    let level = |n: &str| {
        Some(match n {
            "pppppp" | "ppppp" => 4.0,
            "pppp" => 8.0,
            "ppp" => 16.0,
            "pp" => 33.0,
            "p" => 49.0,
            "mp" => 64.0,
            "mf" => 80.0,
            "pf" => 88.0,
            "f" => 96.0,
            "ff" => 112.0,
            "fff" => 120.0,
            "ffff" => 124.0,
            "fffff" | "ffffff" => 127.0,
            "n" => 0.0,
            _ => return None,
        })
    };
    if let Some(l) = level(name) {
        return Some((None, l));
    }
    let forced = |by: f64, least: f64| (now + by).max(least).min(127.0);
    Some(match name {
        "fp" => (Some(96.0), 49.0),
        "sfp" | "sfzp" => (Some(112.0), 49.0),
        "sfpp" => (Some(112.0), 33.0),
        "sf" | "sfz" | "fz" | "rf" | "rfz" => (Some(forced(24.0, 96.0)), now),
        "sffz" => (Some(forced(36.0, 116.0)), now),
        _ => return None,
    })
}

/// How loud a staff is over (score) time.
#[derive(Default)]
struct Levels {
    /// From each time on, unless a hairpin is there.
    steps: Vec<(Frac, f64)>,
    /// From, to, and the levels it goes between.
    hairpins: Vec<(Frac, Frac, f64, f64)>,
    /// Notes louder than what follows them.
    struck: Vec<(Frac, f64)>,
}

/// What is written about loudness: dynamics by time, and hairpins.
#[derive(Clone, Default)]
struct Written {
    dynamics: Vec<(Frac, String)>,
    hairpins: Vec<(Frac, Frac, bool)>,
}

impl Written {
    fn add(&mut self, v: &Voice) {
        for e in &v.events {
            self.dynamics.extend(e.dynamics.iter().map(|d| (e.time, d.clone())));
        }
        for h in &v.hairpins {
            let (a, b) = (&v.events[h.start], &v.events[h.end]);
            self.hairpins.push((a.time, if h.start == h.end { b.end() } else { b.time }, h.cresc));
        }
    }
    fn join(&mut self, other: &Written) {
        self.dynamics.extend(other.dynamics.iter().cloned());
        self.hairpins.extend(&other.hairpins);
    }
    fn is_empty(&self) -> bool {
        self.dynamics.is_empty() && self.hairpins.is_empty()
    }
}

impl Levels {
    fn of(mut w: Written) -> Levels {
        w.dynamics.sort_by_key(|d| d.0);
        w.hairpins.sort_by_key(|h| h.0);
        let mut out = Levels::default();
        let mut dynamics = w.dynamics.iter().peekable();
        let mut hairpins = w.hairpins.iter().peekable();
        loop {
            // A dynamic is there before the hairpin that starts on it.
            let next = match (dynamics.peek(), hairpins.peek()) {
                (Some(d), Some(h)) => d.0 <= h.0,
                (d, None) if d.is_none() => break,
                (d, _) => d.is_some(),
            };
            if next {
                let (t, name) = dynamics.next().expect("peeked");
                let now = out.at(*t);
                if let Some((struck, then)) = dynamic(name, now) {
                    out.struck.extend(struck.map(|s| (*t, s)));
                    out.steps.push((*t, then));
                }
            } else {
                let &(a, b, cresc) = hairpins.next().expect("peeked");
                let from = out.at(a);
                let goal = w.dynamics.iter().filter(|d| d.0 == b).find_map(|d| dynamic(&d.1, from)).map(|d| d.0.unwrap_or(d.1));
                let to = goal.unwrap_or(from + if cresc { STEP } else { -STEP }).clamp(0.0, 127.0);
                if a < b {
                    out.hairpins.push((a, b, from, to));
                }
                if goal.is_none() {
                    let i = out.steps.partition_point(|s| s.0 <= b);
                    out.steps.insert(i, (b, to));
                }
            }
        }
        out.steps.sort_by_key(|s| s.0);
        out
    }

    fn at(&self, t: Frac) -> f64 {
        if let Some(&(a, b, from, to)) = self.hairpins.iter().rev().find(|h| h.0 <= t && t < h.1) {
            return from + (to - from) * ((t - a) / (b - a)).f64();
        }
        self.steps.iter().rev().find(|s| s.0 <= t).map_or(NO_DYNAMIC, |s| s.1)
    }

    /// How loud a note that starts at `t` is struck.
    fn struck_at(&self, t: Frac) -> f64 {
        self.struck.iter().rev().find(|s| s.0 == t).map_or_else(|| self.at(t), |s| s.1)
    }

    fn swells_in(&self, from: Frac, to: Frac) -> bool {
        self.hairpins.iter().any(|h| h.0 < to && h.1 > from)
    }
}

/// An ornament, by the distances of its upper and lower notes in semitones.
#[derive(Clone, Copy, PartialEq)]
struct Ornament {
    kind: Articulation,
    up: i32,
    down: i32,
}

/// A note on its way into the performance.
struct Sounding {
    start: Frac,
    /// Where it stops sounding, and where its written length ends.
    end: Frac,
    until: Frac,
    key: i32,
    percussion: bool,
    /// The staff, and the time in the score, that its loudness is read at.
    staff: usize,
    score_time: Frac,
    accent: f64,
    ornament: Option<Ornament>,
}

fn number(s: &str) -> Option<f64> {
    let n: String = s.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    n.parse().ok().filter(|n| *n > 0.0)
}

/// Beats a minute that tempo words stand for, where no number is given.
const TEMPO_WORDS: &[(&str, f64)] = &[
    ("larghetto", 63.0), ("largo", 50.0), ("lento", 54.0), ("grave", 42.0), ("adagietto", 74.0), ("adagio", 68.0),
    ("andantino", 88.0), ("andante", 80.0), ("moderato", 104.0), ("allegretto", 112.0), ("allegro", 132.0),
    ("vivace", 156.0), ("prestissimo", 200.0), ("presto", 176.0),
];

/// Quarter notes a minute of a tempo mark in `meter`. `first`: of the first
/// one in the score.
fn tempo(t: &TempoSpec, meter: &TimeSig, first: Option<f64>) -> Option<f64> {
    if let (Some(beat), Some(n)) = (&t.beat, t.bpm.as_deref().and_then(number)) {
        return Some(n * dur_value(beat.log, beat.dots).f64() * 4.0);
    }
    let text = plain(t.text.as_deref()?, true).to_lowercase();
    if ["tempo i", "tempo 1", "tempo primo"].iter().any(|s| text.starts_with(s)) {
        return first;
    }
    // The word that comes first counts: `Andante con moto`.
    let word = TEMPO_WORDS.iter().filter_map(|w| Some((text.find(w.0)?, w.1))).min_by_key(|w| w.0)?;
    let beat = meter.even_beats().map_or(1.0, |b| meter.len().f64() * 4.0 / b as f64);
    Some(word.1 * beat)
}

/// Tempos, and where fermatas hold the music, by score time.
struct Tempos {
    marks: Vec<(Frac, f64)>,
    /// From, to, and how many times as long it lasts.
    holds: Vec<(Frac, Frac, f64)>,
}

impl Tempos {
    fn of(score: &Score) -> Tempos {
        let mut marks: Vec<(Frac, f64)> = vec![];
        let mut written: Vec<(Frac, &TempoSpec)> = score.marks.iter().filter_map(|(t, m)| if let Mark::Tempo(s) = m { Some((*t, s)) } else { None }).collect();
        written.sort_by_key(|w| w.0);
        for (t, spec) in written {
            let first = marks.first().map(|m| m.1);
            if let Some(q) = tempo(spec, &score.measures[score.measure_at(t)].time, first) {
                marks.push((t, q));
            }
        }
        // Everyone holds the fermata's note, so the shortest one written.
        let mut held: BTreeMap<(i64, i64), (Frac, Frac, f64)> = BTreeMap::new();
        for e in score.staves.iter().filter(|s| s.ossia.is_none()).flat_map(|s| &s.voices).filter(|v| !v.cue).flat_map(|v| &v.events) {
            if !e.arts.contains(&Articulation::Fermata) || e.dur <= Frac::ZERO {
                continue;
            }
            let by = match e.tweak(Obj::Art(Articulation::Fermata)).and_then(|t| t.opt("shape")).unwrap_or("") {
                "very-short" => 1.25,
                "short" | "short-henze" => 1.5,
                "long" | "long-henze" => 3.0,
                "very-long" => 4.0,
                _ => 2.0,
            };
            let hold = held.entry((e.end().n, e.end().d)).or_insert((e.time, e.end(), by));
            hold.0 = hold.0.max(e.time);
            hold.2 = hold.2.max(by);
        }
        Tempos { marks, holds: held.into_values().collect() }
    }

    fn at(&self, t: Frac) -> f64 {
        let q = self.marks.iter().rev().find(|m| m.0 <= t).map_or(120.0, |m| m.1);
        let held = self.holds.iter().filter(|h| h.0 <= t && t < h.1).map(|h| h.2).fold(1.0, f64::max);
        q / held
    }

    fn times(&self) -> Vec<Frac> {
        self.marks.iter().map(|m| m.0).chain(self.holds.iter().flat_map(|h| [h.0, h.1])).collect()
    }
}

/// Values that hold from their times on, read at `times` of the score while
/// each stretch is played, and at its start.
fn along<T: PartialEq>(order: &[Stretch], mut times: Vec<Frac>, value: impl Fn(Frac) -> T) -> Vec<(Frac, T)> {
    times.sort();
    times.dedup();
    let mut out: Vec<(Frac, T)> = vec![];
    for s in order {
        for t in std::iter::once(s.from).chain(times.iter().copied().filter(|t| s.from < *t && *t < s.to)) {
            let v = value(t);
            if out.last().is_none_or(|l| l.1 != v) {
                out.push((s.played(t), v));
            }
        }
    }
    out
}

/// The meters as played. A bar that is not as long as its meter (a pickup, a
/// cadenza, a bar without one) has the meter of its length, so that barlines
/// are where they are in the score. The two parts of a bar that a repeat
/// divides are one.
fn meters(score: &Score, order: &[Stretch]) -> Vec<(Frac, u32, u32)> {
    let mut bars: Vec<(Frac, Frac, &TimeSig, bool)> = vec![];
    for s in order {
        for m in score.measures.iter().filter(|m| s.from <= m.start && m.start < s.to) {
            let full = m.time.len();
            let short = !m.time.is_free() && m.len < full;
            match bars.last_mut() {
                Some(b) if short && b.3 && b.2 == &m.time && b.1 + m.len <= full => {
                    b.1 = b.1 + m.len;
                    b.3 = b.1 < full;
                }
                _ => bars.push((s.played(m.start), m.len, &m.time, short)),
            }
        }
    }
    let mut out: Vec<(Frac, u32, u32)> = vec![];
    for (at, len, time, _) in bars {
        let whole = !time.is_free() && { let n = len / time.len(); n.d == 1 && n.n > 0 };
        let (n, d) = if whole { (time.num, time.den) } else {
            // In the meter's own beats if they fit, else in shorter ones.
            let d = if time.is_free() { 4 } else { time.den as i64 };
            let beats = len * Frac::int(d);
            let d = d * beats.d;
            let n = (len * Frac::int(d)).n;
            if n < 1 || n > 255 || d.count_ones() != 1 || d > 128 {
                continue;
            }
            (n as u32, d as u32)
        };
        if d.count_ones() == 1 && n < 256 && out.last().is_none_or(|l| (l.1, l.2) != (n, d)) {
            out.push((at, n, d));
        }
    }
    out
}

/// The concert key of a staff at `t`.
fn key_at(st: &Staff, t: Frac) -> Key {
    let Some(b) = st.bars.get(st.bar_at(t)) else { return Key::default() };
    b.inner_keys.iter().rev().find(|k| k.0 <= t).map_or(b.key, |k| k.1)
}

fn keys(score: &Score, order: &[Stretch]) -> Vec<(Frac, i8, bool)> {
    let Some(st) = score.staves.iter().find(|s| !s.percussion && s.ossia.is_none()) else { return vec![] };
    let times = st.bars.iter().flat_map(|b| std::iter::once(b.start).chain(b.inner_keys.iter().map(|k| k.0))).collect();
    let read = |t| {
        let k = key_at(st, t);
        (k.fifths().clamp(-7, 7) as i8, k.mode == Mode::Minor)
    };
    along(order, times, read).into_iter().map(|(t, (f, m))| (t, f, m)).collect()
}

/// Whether a General MIDI program (from 0) is of an instrument that can
/// swell while a note sounds.
fn sustains(program: u8) -> bool {
    matches!(program, 21..=23 | 40..=43 | 48..=79 | 109..=111)
}

/// Play the score, in which bar repeats are written out.
pub(super) fn perform(score: &Score, style: &Style, order: &[Stretch]) -> Performance {
    let header = |k: &str| score.header(k).map(|t| plain(t, true)).filter(|v| !v.is_empty());
    let tempos = Tempos::of(score);
    let mut markers = vec![];
    for s in order {
        for (t, m) in score.marks.iter().filter(|(t, _)| s.from <= *t && *t < s.to) {
            if let Mark::Rehearsal(label, ..) = m {
                markers.push((s.played(*t), plain(label, true)));
            }
        }
    }
    markers.sort_by_key(|m| m.0);
    Performance {
        title: header("title"),
        composer: header("composer"),
        copyright: header("copyright"),
        end: order.last().map_or(Frac::ZERO, |s| s.played(s.to)),
        tempos: along(order, tempos.times(), |t| tempos.at(t)),
        meters: meters(score, order),
        keys: keys(score, order),
        markers,
        tracks: score.parts.iter().filter(|p| !p.tacet).map(|p| Player::new(score, style, p, order).track()).collect(),
    }
}

/// Plays one part.
struct Player<'a> {
    score: &'a Score,
    style: &'a Style,
    part: &'a Part,
    order: &'a [Stretch],
    /// The staves that sound: not ossias, nor tablature under the same notes.
    staves: Vec<&'a Staff>,
    levels: Vec<Levels>,
}

/// The accents and the length of a note by its articulations: what is added
/// to its velocity, and the part of its length that sounds.
fn touch(arts: &[Articulation], dead: bool) -> (f64, Frac) {
    use Articulation::*;
    let has = |a: Articulation| arts.contains(&a);
    let accent = if has(Marcato) { 24.0 } else if has(Accent) { 16.0 } else { 0.0 };
    let sounds = match () {
        _ if dead || has(Staccatissimo) => Frac::new(1, 4),
        _ if has(Staccato) && has(Tenuto) => Frac::new(3, 4),
        _ if has(Staccato) || has(Snap) => Frac::new(1, 2),
        _ if has(Marcato) && !has(Tenuto) => Frac::new(3, 4),
        _ => Frac::int(1),
    };
    (accent, sounds)
}

impl<'a> Player<'a> {
    fn new(score: &'a Score, style: &'a Style, part: &'a Part, order: &'a [Stretch]) -> Player<'a> {
        let all = score.staves[part.staves.clone()].iter().map(|s| &**s);
        let staves: Vec<&Staff> = all.filter(|s| s.ossia.is_none() && s.tab.as_ref().is_none_or(|t| t.alone)).collect();
        let written = |st: &Staff, between: bool| {
            let mut w = Written::default();
            st.voices.iter().filter(|v| !v.cue && (v.dyn_line == Some(DynPlace::Between)) == between).for_each(|v| w.add(v));
            w
        };
        // Dynamics between staves are for all of them. A staff with none of
        // its own goes by those of the others.
        let mut shared = Written::default();
        let mut whole = Written::default();
        for st in &staves {
            let (between, own) = (written(st, true), written(st, false));
            shared.join(&between);
            whole.join(&between);
            whole.join(&own);
        }
        let levels = staves.iter().map(|st| {
            let mut own = written(st, false);
            if own.is_empty() {
                return Levels::of(whole.clone());
            }
            own.join(&shared);
            Levels::of(own)
        }).collect();
        Player { score, style, part, order, staves, levels }
    }

    fn track(&self) -> Track {
        let mut sounding: Vec<Sounding> = vec![];
        let mut lyrics = vec![];
        for (si, st) in self.staves.iter().enumerate() {
            for v in st.voices.iter().filter(|v| !v.cue && v.dyn_line.is_none() && v.chords.is_none()) {
                self.voice(si, st, v, &mut sounding, &mut lyrics);
            }
        }
        lyrics.sort_by_key(|l| l.0);
        let mut sounding: Vec<Sounding> = sounding.into_iter().flat_map(ornamented).collect();
        sounding.retain(|n| n.end > n.start && (0..128).contains(&n.key));
        sounding.sort_by_key(|n| (n.start, n.key));
        let programs = self.programs(sounding.iter().any(|n| !n.percussion));
        let (notes, swells) = self.loudness(&sounding, &programs);
        Track { name: self.part.name.clone(), notes, programs, swells, pedals: self.pedals(), lyrics }
    }

    fn voice(&self, si: usize, st: &Staff, v: &Voice, out: &mut Vec<Sounding>, lyrics: &mut Vec<(Frac, String)>) {
        // The notes that are tied on, by key.
        let mut tied: HashMap<i32, usize> = HashMap::new();
        for s in self.order {
            let from = v.events.partition_point(|e| e.time < s.from);
            for (ei, e) in v.events.iter().enumerate().skip(from).take_while(|(_, e)| e.time < s.to) {
                if !self.score.shown(self.part, st, e.measure) || e.kind != EvKind::Note && e.graces.is_empty() {
                    tied.clear();
                    continue;
                }
                let start = s.played(e.time);
                let end = s.played(e.end().min(s.to));
                let on = self.graces(si, st, e, start, end, out);
                if e.kind != EvKind::Note {
                    tied.clear();
                    continue;
                }
                let verses = e.lyrics.len();
                if let Some(l) = e.lyrics.get((s.pass as usize).min(verses.max(1)) - 1).and_then(|l| l.as_ref()) {
                    lyrics.push((start, format!("{}{}", l.text.replace('~', " "), if l.hyphen { "-" } else { "" })));
                }
                let spread = self.spread(v, ei, end - on);
                let before = std::mem::take(&mut tied);
                for (hi, h) in e.heads.iter().enumerate() {
                    let Some((key, percussion)) = self.key(st, e, h) else { continue };
                    let (accent, part) = touch(&e.arts, h.dead);
                    let mut stop = on + (end - on) * part;
                    if e.arts.iter().any(|a| matches!(a, Articulation::Breath | Articulation::Retake | Articulation::Caesura)) {
                        let gap = ((end - on) / Frac::int(4)).min(Frac::new(1, 16));
                        stop = stop.min(end - gap);
                    }
                    let i = match before.get(&key).filter(|&&i| out[i].until == start) {
                        Some(&i) => {
                            (out[i].end, out[i].until) = (stop, end);
                            i
                        }
                        None => {
                            let start = on + spread.get(hi).copied().unwrap_or(Frac::ZERO);
                            out.push(Sounding { start, end: stop, until: end, key, percussion, staff: si, score_time: e.time, accent, ornament: ornament(st, e, h) });
                            out.len() - 1
                        }
                    };
                    if h.tie {
                        tied.insert(key, i);
                    }
                }
            }
        }
    }

    /// The grace notes of an event. Returns when its own notes start: grace
    /// notes are on the beat, slashed ones as short as can be, others as long
    /// as they are written but no more than half of the note.
    fn graces(&self, si: usize, st: &Staff, e: &Event, start: Frac, end: Frac, out: &mut Vec<Sounding>) -> Frac {
        let graces: Vec<_> = e.graces.iter().filter(|g| !g.prebend).collect();
        let lengths: Vec<Frac> = graces.iter().map(|g| if g.slash { Frac::new(1, 32) } else { dur_value(g.log, 0) }).collect();
        let total = lengths.iter().fold(Frac::ZERO, |a, l| a + *l);
        if total.is_zero() {
            return start;
        }
        let most = (end - start) / Frac::int(if graces.iter().all(|g| g.slash) { 4 } else { 2 });
        let by = if total > most { most / total } else { Frac::int(1) };
        let mut at = start;
        for (g, len) in graces.iter().zip(lengths) {
            let next = at + len * by;
            for h in &g.heads {
                if let Some((key, percussion)) = self.key(st, e, h) {
                    out.push(Sounding { start: at, end: next, until: next, key, percussion, staff: si, score_time: e.time, accent: 0.0, ornament: None });
                }
            }
            at = next;
        }
        at
    }

    /// How much later each note of a spread chord starts.
    fn spread(&self, v: &Voice, ei: usize, len: Frac) -> Vec<Frac> {
        let wavy = |s: Option<&str>| matches!(s.unwrap_or(&self.style.lines.style), "wavy" | "zigzag");
        let Some(l) = v.vlines.iter().find(|l| l.at == ei && wavy(l.spec.style.as_deref())) else { return vec![] };
        let heads = &v.events[ei].heads;
        let down = l.spec.end_cap.as_deref().is_some_and(|c| c.contains("arrow"));
        let each = Frac::new(1, 32).min(len / Frac::int(2 * heads.len().max(1) as i64));
        let rank = |h: &Head| heads.iter().filter(|o| if down { o.pitch.semitones() > h.pitch.semitones() } else { o.pitch.semitones() < h.pitch.semitones() }).count();
        heads.iter().map(|h| each * Frac::int(rank(h) as i64)).collect()
    }

    /// The key a notehead sounds at, and whether it is percussion. `None` for
    /// one that only shows where a string is touched.
    fn key(&self, st: &Staff, e: &Event, h: &Head) -> Option<(i32, bool)> {
        let inst = self.part.instrument_on(st.place.as_ref(), e.time);
        if inst.percussion {
            let own = h.drum.and_then(|d| sounds::drum(inst, d)).map(|d| d.1);
            return Some((own.or_else(|| sounds::of(inst))?.key? as i32, true));
        }
        let touch = e.techniques.iter().find_map(|t| if let Technique::ArtificialHarmonic { touch } = t.0 { Some(touch) } else { None });
        let harmonic = match touch {
            Some(_) if h.head == Notehead::DiamondOpen => return None,
            // The partial that sounds where the string is touched.
            Some(3) => 31,
            Some(4 | 9 | 16) => 28,
            Some(5) => 24,
            Some(7 | 19) => 19,
            Some(12) => 12,
            _ => 0,
        };
        Some((h.pitch.semitones() + harmonic, false))
    }

    /// The programs of the instruments the player takes up. String players
    /// have another for *pizz.*
    fn programs(&self, pitched: bool) -> Vec<(Frac, u8)> {
        if !pitched {
            return vec![];
        }
        let mut plucked: Vec<(Frac, bool)> = vec![];
        for e in self.staves.iter().flat_map(|s| &s.voices).filter(|v| !v.cue).flat_map(|v| &v.events) {
            for m in &e.texts {
                let text = plain(&m.text, m.markup).to_lowercase();
                if text.starts_with("pizz") || text.starts_with("arco") {
                    plucked.push((e.time, text.starts_with("pizz")));
                }
            }
        }
        plucked.sort_by_key(|p| p.0);
        let of = |t: Frac| {
            let inst = self.part.instrument_at(t);
            let pizz = inst.family == Family::Strings && plucked.iter().rev().find(|p| p.0 <= t).is_some_and(|p| p.1);
            sounds::of(inst).filter(|s| s.key.is_none()).map(|s| if pizz { 45 } else { s.program - 1 })
        };
        let times = self.part.changes.iter().map(|c| c.time).chain(plucked.iter().map(|p| p.0)).collect();
        let mut out: Vec<(Frac, u8)> = vec![];
        // Drums in between do not change what the others sound like.
        for (t, p) in along(self.order, times, of).into_iter().filter_map(|(t, p)| Some((t, p?))) {
            if out.last().is_none_or(|l| l.1 != p) {
                out.push((t, p));
            }
        }
        if out.is_empty() {
            out.push((Frac::ZERO, 0));
        }
        out
    }

    fn pedals(&self) -> Vec<(Frac, bool)> {
        let mut written: Vec<(Frac, bool)> = self.staves.iter().flat_map(|s| &s.voices).filter(|v| !v.cue).flat_map(|v| &v.events).filter_map(|e| Some((e.time, e.pedal?))).collect();
        if written.is_empty() {
            return vec![];
        }
        written.sort_by_key(|p| p.0);
        let mut out: Vec<(Frac, bool)> = vec![];
        let mut down = false;
        for s in self.order {
            let there = written.iter().rev().find(|p| p.0 < s.from).is_some_and(|p| p.1);
            for (t, press) in std::iter::once((s.from, there)).chain(written.iter().copied().filter(|p| s.from <= p.0 && p.0 < s.to)) {
                let at = s.played(t);
                if press && down && t != s.from {
                    // Pedalled again: up, and down once the strings are damped.
                    out.push((at, false));
                    out.push((at + Frac::new(1, 32), true));
                } else if press != down {
                    out.push((at, press));
                }
                down = press;
            }
        }
        if let (true, Some(s)) = (down, self.order.last()) {
            out.push((s.played(s.to), false));
        }
        out
    }

    /// The notes with their velocities, and the swells of held notes. An
    /// instrument that can swell strikes a note that will get louder harder,
    /// and starts it further from its full loudness.
    fn loudness(&self, sounding: &[Sounding], programs: &[(Frac, u8)]) -> (Vec<Note>, Vec<(Frac, u8)>) {
        let program = |t: Frac| programs.iter().rev().find(|p| p.0 <= t).map(|p| p.1);
        let mut notes = vec![];
        let mut swells: Vec<(Frac, u8)> = vec![];
        let mut i = 0;
        while i < sounding.len() {
            let start = sounding[i].start;
            let n = sounding[i..].iter().take_while(|s| s.start == start).count();
            let group = &sounding[i..i + n];
            i += n;
            let until = group.iter().map(|s| s.end).max().unwrap_or(start).min(sounding.get(i).map_or(self.end(), |s| s.start));
            let first = &group[0];
            let levels = &self.levels[first.staff];
            // Score time while these notes sound; not past a jump.
            let to = first.score_time + (until - start);
            let swelling = !first.percussion && program(start).is_some_and(sustains) && levels.swells_in(first.score_time, to);
            let mut struck = 0.0;
            if swelling {
                let mut times = vec![first.score_time];
                let step = Frac::new(1, 32);
                while let Some(t) = times.last().map(|t| *t + step).filter(|t| *t < to) {
                    times.push(t);
                }
                times.push(to);
                let loud: Vec<f64> = times.iter().map(|t| levels.at(*t)).collect();
                let most = loud.iter().copied().fold(0.0, f64::max);
                struck = loud[0].max(most * UNSWELLED as f64 / 127.0).max(1.0);
                for (t, l) in times.iter().zip(&loud) {
                    push(&mut swells, start + (*t - first.score_time), (l / struck * UNSWELLED as f64).round().clamp(0.0, 127.0) as u8);
                }
            } else if !swells.is_empty() {
                push(&mut swells, start, UNSWELLED);
            }
            for s in group {
                let level = if swelling && s.staff == first.staff { struck } else { self.levels[s.staff].struck_at(s.score_time) };
                notes.push(Note { start: s.start, end: s.end, key: s.key as u8, velocity: (level + s.accent).round().clamp(1.0, 127.0) as u8, percussion: s.percussion });
            }
        }
        if swells.first().is_some_and(|s| s.0 > Frac::ZERO) {
            swells.insert(0, (Frac::ZERO, UNSWELLED));
        }
        (notes, swells)
    }

    fn end(&self) -> Frac {
        self.order.last().map_or(Frac::ZERO, |s| s.played(s.to))
    }
}

/// Add a level from `t` on, in place of one at the same time.
fn push(swells: &mut Vec<(Frac, u8)>, t: Frac, level: u8) {
    if swells.last().is_some_and(|l| l.0 == t) {
        swells.pop();
    }
    if swells.last().is_none_or(|l| l.1 != level) {
        swells.push((t, level));
    }
}

/// The ornament on a note, if it has one that is played.
fn ornament(st: &Staff, e: &Event, h: &Head) -> Option<Ornament> {
    use Articulation::*;
    let kind = *e.arts.iter().find(|a| matches!(a, Trill | Turn | Mordent | Prall))?;
    let t = e.tweak(Obj::Art(kind));
    // Of a chord, the top note is ornamented.
    if h.drum.is_some() || e.heads.iter().any(|o| o.pitch.semitones() > h.pitch.semitones()) {
        return None;
    }
    let (lower, upper) = crate::layout::ornament_accidentals(kind, e, t);
    let key = key_at(st, e.time);
    let to = |steps: i32, acc: Option<i8>| {
        // Accidentals are of the written note, the key's of the sounding one.
        let from = if acc.is_some() { h.written } else { h.pitch };
        let step = Pitch::from_diatonic(from.diatonic() + steps, 0);
        Pitch { alter: acc.unwrap_or_else(|| key.alter_for(step.step)), ..step }.semitones() - from.semitones()
    };
    let up = match (kind, e.trill_upper) {
        (Trill, Some(u)) => u.semitones() - h.written.semitones(),
        _ => to(1, upper),
    };
    let inverted = t.and_then(|t: &Tweak| t.opt("style")) == Some("inverted");
    let (up, down) = if kind == Turn && inverted { (to(-1, lower), up) } else { (up, to(-1, lower)) };
    Some(Ornament { kind, up, down })
}

/// The notes an ornament is played as.
fn ornamented(n: Sounding) -> Vec<Sounding> {
    let Some(o) = n.ornament else { return vec![n] };
    let len = n.end - n.start;
    let short = Frac::new(1, 32).min(len / Frac::int(4));
    // Its notes, by how far from the main note they are and how long.
    let notes: Vec<(i32, Frac)> = match o.kind {
        Articulation::Trill => {
            // An even number, and the main note to end on.
            let pairs = ((len / Frac::int(2)).floor_div(short) - 1).clamp(1, 2000);
            let mut v: Vec<(i32, Frac)> = (0..pairs).flat_map(|_| [(0, short), (o.up, short)]).collect();
            v.push((0, len - short * Frac::int(2 * pairs)));
            v
        }
        Articulation::Mordent => vec![(0, short), (o.down, short), (0, len - short * Frac::int(2))],
        Articulation::Prall => vec![(0, short), (o.up, short), (0, len - short * Frac::int(2))],
        _ => vec![(o.up, short), (0, short), (o.down, short), (0, len - short * Frac::int(3))],
    };
    let mut at = n.start;
    notes
        .into_iter()
        .map(|(by, len)| {
            let start = at;
            at = at + len;
            Sounding { start, end: at, until: at, key: n.key + by, percussion: n.percussion, staff: n.staff, score_time: n.score_time, accent: n.accent, ornament: None }
        })
        .collect()
}
