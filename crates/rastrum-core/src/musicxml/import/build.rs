//! A file's parts as a [`Piece`].

use std::collections::{HashMap, HashSet};

use roxmltree::Node;

use super::directions::{self, names, Say, Span};
use super::players::{self, Clues};
use super::read::{Element, Kind, Line, Player, RawBar, RawPart};
use super::voices::{self, Ev};
use super::{marks, symbols, Lost};
use crate::ast::{Duration, TimeSpec};
use crate::fretted;
use crate::instruments::{lookup, ClefKind, Instrument};
use crate::model::TimeSig;
use crate::pitch::{Frac, Interval, Key, Mode, Pitch, STEP_NAMES};
use crate::write::{self, Bar, Barline, Event, Item, Part, Piece, Sign, Staff, Tone, Verse};

/// A note by its part, staff, time and sounding pitch, and whether it is a
/// grace note.
pub(super) type NoteKey = (usize, usize, Frac, i32, bool);

/// What the engraving would show otherwise than the file, and so has to be
/// written.
#[derive(Debug, Default)]
pub(super) struct Looks {
    /// Accidentals that are printed only if asked for.
    pub forced: HashSet<NoteKey>,
    /// Beams on notes, by the first note of the chord.
    pub beams: HashMap<NoteKey, Vec<&'static str>>,
    /// The staves whose clefs are written.
    pub clefs: HashSet<(usize, usize)>,
    /// The staves whose octave lines are written.
    pub ottavas: HashSet<(usize, usize)>,
}

/// What a part looks like in its file, to compare.
#[derive(Debug, Default)]
pub(super) struct Shown {
    /// Notes with whether they have an accidental and how their beams go.
    pub notes: HashMap<NoteKey, Note>,
    pub clefs: Vec<Vec<(Frac, ClefKind)>>,
    pub ottavas: Vec<Vec<(Frac, Frac, i32)>>,
    /// A drum staff has no pitches to compare.
    pub percussion: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Note {
    pub accidental: bool,
    /// The state of its first beam: `begin`, `continue`, `end`.
    pub beam: Option<String>,
    /// The first note of its chord.
    pub first: bool,
    /// Shorter than a quarter.
    pub flagged: bool,
    /// The lane and place in it, for the order of the notes of a voice.
    pub place: (usize, usize),
}

pub(super) struct Built {
    pub piece: Piece,
    pub shown: Vec<Shown>,
}

/// The bars of the piece: a bar split in two by a repeat is made whole.
fn join_split(parts: &mut [RawPart]) {
    let count = parts.iter().map(|p| p.bars.len()).max().unwrap_or(0);
    for p in parts.iter_mut() {
        p.bars.resize_with(count, RawBar::default);
    }
    let used = |parts: &[RawPart], b: usize| parts.iter().map(|p| p.bars[b].used.max(p.bars[b].resting.unwrap_or(Frac::ZERO))).max().unwrap_or(Frac::ZERO);
    let mut full = Frac::int(1);
    let mut b = 0;
    while b < parts.first().map_or(0, |p| p.bars.len()) {
        if let Some(t) = parts.iter().find_map(|p| p.bars[b].time.clone()) {
            full = TimeSig::from_spec(&t).len();
        }
        let long = used(parts, b);
        let next = b + 1 < parts[0].bars.len();
        let joins = next && long > Frac::ZERO && long < full && parts[0].bars[b + 1].implicit && parts.iter().all(|p| p.bars[b + 1].time.is_none()) && long + used(parts, b + 1) == full;
        if joins {
            for p in parts.iter_mut() {
                let half = p.bars.remove(b + 1);
                append(&mut p.bars[b], half, long);
            }
        }
        b += 1;
    }
}

fn append<'a>(bar: &mut RawBar<'a>, half: RawBar<'a>, at: Frac) {
    let line = bar.end.with(half.start);
    bar.middle.push((at, line));
    bar.middle.extend(half.middle.iter().map(|m| (m.0 + at, m.1)));
    bar.end = half.end;
    // Rests for a part of the bar are no longer rests for the whole of it.
    let rest = |n: &mut super::read::RawNote| {
        if n.kind == Kind::BarRest {
            n.kind = Kind::Rest;
            n.value = None;
        }
    };
    if bar.resting.is_some() && half.resting.is_some() && bar.used.is_zero() && half.used.is_zero() {
        bar.resting = bar.resting.zip(half.resting).map(|r| r.0 + r.1);
        return;
    }
    bar.notes.iter_mut().for_each(rest);
    let mut half = half;
    half.notes.iter_mut().for_each(rest);
    bar.used = bar.used.max(half.used.max(half.resting.unwrap_or(Frac::ZERO)) + at);
    bar.notes.extend(half.notes.into_iter().map(|mut n| {
        n.at = n.at + at;
        n
    }));
    bar.keys.extend(half.keys.into_iter().map(|k| (k.0 + at, k.1, k.2)));
    bar.clefs.extend(half.clefs.into_iter().map(|k| (k.0 + at, k.1, k.2)));
    bar.transposes.extend(half.transposes.into_iter().map(|k| (k.0 + at, k.1, k.2)));
    bar.details.extend(half.details.into_iter().map(|k| (k.0 + at, k.1, k.2)));
    bar.directions.extend(half.directions.into_iter().map(|k| (k.0 + at, k.1, k.2, k.3)));
    bar.harmonies.extend(half.harmonies.into_iter().map(|k| (k.0 + at, k.1, k.2)));
    bar.figures.extend(half.figures.into_iter().map(|k| (k.0 + at, k.1, k.2)));
    bar.endings.extend(half.endings.into_iter().map(|k| (k.0 + at, k.1)));
}

fn bars(parts: &[RawPart], lost: &mut Lost) -> Vec<Bar> {
    let count = parts.first().map_or(0, |p| p.bars.len());
    let mut sig = TimeSig::new(4, 4);
    let mut out: Vec<Bar> = vec![];
    let mut last: Option<TimeSpec> = None;
    for b in 0..count {
        let mut bar = Bar::default();
        let times: Vec<&TimeSpec> = parts.iter().filter_map(|p| p.bars[b].time.as_ref()).collect();
        if let Some(t) = times.first() {
            if times.iter().any(|o| write::time(o) != write::time(t)) {
                lost.add("bar in which parts have time signatures of their own", "bars in which parts have time signatures of their own");
            }
            sig = TimeSig::from_spec(t);
            // Files may repeat a signature in every bar.
            if last.as_ref().is_none_or(|l| write::time(l) != write::time(t)) {
                bar.time = Some((*t).clone());
            }
            last = Some((*t).clone());
        }
        let full = sig.len();
        let used = parts.iter().map(|p| p.bars[b].used).max().unwrap_or(Frac::ZERO);
        let resting = parts.iter().filter_map(|p| p.bars[b].resting).max();
        let implicit = parts.iter().any(|p| p.bars[b].implicit);
        let len = match resting {
            // Some files have the rest of a bar last a whole note always.
            Some(r) if used < full && r == Frac::int(1) && !full.is_zero() => full,
            Some(r) => used.max(r),
            _ if used.is_zero() => full,
            _ => used,
        };
        let near = (len.f64() - full.f64()).abs() < 1.0 / 32.0 && !sig.is_free();
        if !near || sig.is_free() {
            if len.d <= 128 && len.d.count_ones() == 1 {
                bar.len = Some(len);
                bar.pickup = len < full && (b == 0 || implicit);
            } else {
                lost.add("bar of a length that no note values make up", "bars of lengths that no note values make up");
            }
        }
        let line = parts.iter().map(|p| end_line(p, b)).fold(Line::default(), Line::with);
        bar.barline = Barline(line.text());
        out.push(bar);
    }
    out
}

/// The barline between a bar and the next.
fn end_line(p: &RawPart, b: usize) -> Line {
    p.bars[b].end.with(p.bars.get(b + 1).map_or(Line::default(), |n| n.start))
}

/// The number of fifths an interval moves a key by.
fn fifths(iv: Interval) -> i32 {
    Pitch::new(0, 0, 4).transpose(iv).fifths()
}

/// What a part plays and how its pitches sound.
struct Voicing {
    /// The instrument from each time on.
    instruments: Vec<(Frac, &'static Instrument)>,
    /// From written to sounding pitch, by time and staff.
    sounding: Vec<(Frac, Option<usize>, Interval)>,
    /// Its keys at concert pitch.
    keys: Vec<(Frac, Key)>,
    /// From the spelling of its own keys to that of the piece's.
    respell: Vec<(Frac, Interval)>,
    percussion: bool,
    /// The staves it has in Rastrum, as numbers of those in the file, and
    /// the one that is only tablature of another.
    staves: Vec<usize>,
    tab: Option<usize>,
}

impl Voicing {
    fn interval(&self, t: Frac, staff: usize) -> Interval {
        let own = self.sounding.iter().rev().find(|s| s.0 <= t && s.1.is_none_or(|n| n == staff)).map_or(Interval::UNISON, |s| s.2);
        let respell = self.respell.iter().rev().find(|r| r.0 <= t).map_or(Interval::UNISON, |r| r.1);
        own.add(respell)
    }
    fn instrument(&self, t: Frac) -> &'static Instrument {
        self.instruments.iter().rev().find(|i| i.0 <= t).unwrap_or(&self.instruments[0]).1
    }
}

/// Whether a `<note>` of a part names one of its instruments.
fn played_by<'p>(n: Node, players: &'p [Player]) -> Option<&'p Player> {
    let id = n.child("instrument")?.attribute("id")?;
    players.iter().find(|p| p.id == id)
}

fn voicing(p: &RawPart, starts: &[Frac], concert: bool, lost: &mut Lost) -> Voicing {
    let at = |b: usize, t: Frac| starts[b] + t;
    let each = || p.bars.iter().enumerate();
    let mut sounding: Vec<(Frac, Option<usize>, Interval)> = each().flat_map(|(b, bar)| bar.transposes.iter().map(move |t| (at(b, t.0), t.1, t.2))).collect();
    let clefs = |s: usize| each().flat_map(|(_, b)| &b.clefs).filter(move |c| c.1 == s).filter_map(|c| c.2);
    let tabs: Vec<usize> = (0..p.staves).filter(|&s| clefs(s).next().is_some() && clefs(s).all(|c| c == ClefKind::Tab)).collect();
    let played = |s: usize| each().any(|(_, b)| b.notes.iter().any(|n| n.staff == s && n.kind == Kind::Note && !n.hidden));
    // A tab staff beside a staff in notes shows the same music.
    let linked = tabs.first().copied().filter(|_| p.staves == 2 && tabs.len() == 1);
    let staves: Vec<usize> = (0..p.staves).filter(|s| Some(*s) != linked).collect();
    let notes = || each().flat_map(|(_, b)| &b.notes).filter(|n| n.kind == Kind::Note);
    let unpitched = notes().filter(|n| n.nodes[0].child("unpitched").is_some()).count();
    let percussion = clefs(0).next() == Some(ClefKind::Percussion) || unpitched > 0 && unpitched * 2 > notes().count();
    let lines = each().flat_map(|(_, b)| &b.details).find_map(|d| d.2.number::<u8>("staff-lines")).unwrap_or(5);
    let clues = |t: Frac| Clues {
        percussion,
        lines,
        staves: staves.iter().filter(|s| played(**s)).count(),
        sung: notes().any(|n| n.nodes[0].child("lyric").is_some()),
        fretted: !tabs.is_empty(),
        transposition: (!concert).then(|| sounding.iter().rev().find(|s| s.0 <= t).map(|s| s.2)).flatten().or(p.own_transposition),
        part: p,
    };
    // Who plays, from when: a player's instrument is named on their notes.
    let mut changes: Vec<(Frac, Option<&Player>)> = vec![];
    if p.players.len() > 1 && !percussion {
        for (b, bar) in each() {
            for n in bar.notes.iter().filter(|n| n.kind == Kind::Note) {
                let who = played_by(n.nodes[0], &p.players);
                if who.is_some() && changes.last().is_none_or(|c| c.1.map(|x| &x.id) != who.map(|x| &x.id)) {
                    changes.push((at(b, n.at), who));
                }
            }
        }
    }
    if changes.is_empty() {
        changes.push((Frac::ZERO, p.players.first()));
    }
    changes[0].0 = Frac::ZERO;
    // An instrument in another key is another instrument.
    let who = |t: Frac| changes.iter().rev().find(|c| c.0 <= t).and_then(|c| c.1);
    let mut times: Vec<Frac> = changes.iter().map(|c| c.0).chain(sounding.iter().map(|s| s.0)).collect();
    times.sort();
    times.dedup();
    let sketch = || {
        let clef = clefs(0).next();
        lookup(match clef {
            _ if staves.len() > 1 => "piano",
            Some(ClefKind::Bass) => "sketch-bass",
            Some(ClefKind::Alto) => "sketch-alto",
            Some(ClefKind::Tenor) => "sketch-tenor",
            _ => "sketch-treble",
        })
    };
    let mut instruments: Vec<(Frac, &'static Instrument)> = vec![];
    for t in times {
        let Some(i) = players::choose(who(t), &clues(t)).or_else(sketch) else { continue };
        if instruments.last().is_none_or(|l| l.1.id != i.id) {
            instruments.push((t, i));
        }
    }
    let first = instruments[0].1;
    // Octave transpositions are often left out: a double bass that says
    // nothing is written as ever, if its clef has no octave sign.
    let octaves = first.transposition.steps % 7 == 0 && !first.transposition.is_unison();
    if sounding.is_empty() && octaves && !concert && !percussion {
        let plain = clefs(0).all(|c| matches!(c, ClefKind::Treble | ClefKind::Bass | ClefKind::Alto | ClefKind::Tenor));
        if plain && !p.bars.iter().any(|b| b.resting.is_none() && b.notes.is_empty() && b.used > Frac::ZERO) {
            sounding.push((Frac::ZERO, None, first.transposition));
        }
    }
    for s in &sounding {
        let i = instruments.iter().rev().find(|i| i.0 <= s.0).map_or(first, |i| i.1);
        if !concert && !percussion && i.transposition != s.2 && fifths(i.transposition) != fifths(s.2) {
            lost.note(format!("{} is written for an instrument in another key than Rastrum's {}: it sounds the same, and its part is written for the {}.", if p.name.is_empty() { "A part" } else { &p.name }, i.name, i.name));
        }
    }
    let keys = each()
        .flat_map(|(b, bar)| bar.keys.iter().filter(|k| k.1.is_none_or(|s| s == 0)).filter_map(move |k| Some((at(b, k.0), k.2?))))
        .map(|(t, k)| {
            let iv = sounding.iter().rev().find(|s| s.0 <= t).map_or(Interval::UNISON, |s| s.2);
            (t, if k.mode == Mode::None { k } else { Key { tonic: k.tonic.transpose(iv), mode: k.mode } })
        })
        .collect();
    Voicing { instruments, sounding, keys, respell: vec![], percussion, staves, tab: linked }
}

/// Settle the keys of the piece, and which parts have keys of their own.
fn settle_keys(all: &mut [Voicing]) -> (Vec<(Frac, Key)>, Vec<bool>) {
    let class = |k: Key| (k.fifths().rem_euclid(12), k.mode == Mode::None);
    // A key that is written again is no change.
    for v in all.iter_mut() {
        let mut kept: Vec<(Frac, Key)> = vec![];
        for k in v.keys.drain(..) {
            if kept.last().is_none_or(|l| l.1 != k.1) {
                kept.push(k);
            }
        }
        v.keys = kept;
    }
    let sequence = |v: &Voicing| v.keys.iter().map(|k| (k.0, class(k.1))).collect::<Vec<_>>();
    let counts = |v: &Voicing| !v.percussion && v.instruments[0].1.key_signature;
    let keyed: Vec<usize> = (0..all.len()).filter(|&i| counts(&all[i])).collect();
    let share = |i: usize| keyed.iter().filter(|&&k| sequence(&all[k]) == sequence(&all[i])).count();
    let concert = |i: usize| all[i].sounding.iter().all(|s| fifths(s.2) == 0);
    let Some(&lead) = keyed.iter().max_by_key(|&&i| (share(i), concert(i), std::cmp::Reverse(i))) else { return (vec![], vec![false; all.len()]) };
    let keys: Vec<(Frac, Key)> = all[lead].keys.clone();
    // Keys of more than seven sharps or flats have a simpler spelling.
    let keys: Vec<(Frac, Key)> = keys
        .into_iter()
        .map(|(t, k)| {
            let by = match k.fifths() {
                8.. => 1,
                ..=-8 => -1,
                _ => 0,
            };
            (t, if by == 0 { k } else { Key { tonic: k.tonic.transpose(Interval::new(by, 0)), mode: k.mode } })
        })
        .collect();
    let mut own = vec![false; all.len()];
    let whole = sequence(&all[lead]);
    for (i, v) in all.iter_mut().enumerate() {
        let same = v.keys.iter().map(|k| (k.0, class(k.1))).eq(whole.iter().copied());
        if !same {
            own[i] = !v.percussion && v.instruments[0].1.key_signature;
            continue;
        }
        v.respell = v
            .keys
            .iter()
            .zip(&keys)
            .map(|(a, b)| {
                let up = (b.1.fifths() - a.1.fifths()) / 12;
                (a.0, Interval::new(-up, 0))
            })
            .collect();
    }
    (keys, own)
}

pub(super) fn build(mut parts: Vec<RawPart>, concert: bool, looks: &Looks, lost: &mut Lost) -> Built {
    join_split(&mut parts);
    let bars = bars(&parts, lost);
    let starts = write::starts(&bars);
    let mut voicings: Vec<Voicing> = parts.iter().map(|p| voicing(p, &starts, concert, lost)).collect();
    // Without a word on transposition, players of transposing instruments
    // read a score at concert pitch.
    let silent = parts.iter().all(|p| p.bars.iter().all(|b| b.transposes.iter().all(|t| fifths(t.2) == 0)));
    let concert = concert || silent && voicings.iter().any(|v| !v.percussion && fifths(v.instruments[0].1.transposition) != 0);
    let (keys, own_keys) = settle_keys(&mut voicings);
    let mut piece = Piece { bars, keys, ..Piece::default() };
    if concert {
        piece.setup.push("#transpose(concert)".into());
    }
    let mut all = Marks::default();
    let mut shown = vec![];
    let labels = labels(&voicings);
    for (pi, (p, v)) in parts.iter().zip(&voicings).enumerate() {
        let name = if p.name.is_empty() { "a part" } else { &p.name };
        lost.part(name);
        let mut b = PartBuilder { pi, p, v, starts: &starts, looks, lost, all: &mut all, shown: Shown { percussion: v.percussion, ..Shown::default() } };
        let mut part = b.part(&labels[pi]);
        shown.push(b.shown);
        if own_keys[pi] {
            // A part that never has a signature is one without keys.
            let bare = parts[pi].bars.iter().flat_map(|b| &b.keys).all(|k| k.2.is_none_or(|k| k.fifths() == 0)) && !v.sounding.is_empty();
            part.keys = Some(if bare { vec![(Frac::ZERO, Key::open())] } else { v.keys.clone() });
        }
        piece.parts.push(part);
    }
    all.0.sort_by_key(|m| m.0);
    piece.marks = all.0;
    for (b, line) in parts.first().into_iter().flat_map(|p| p.bars.iter().enumerate()) {
        for (t, label) in &line.endings {
            piece.marks.push((starts[b] + *t, volta(label)));
        }
    }
    piece.marks.sort_by_key(|m| m.0);
    Built { piece, shown }
}

fn volta(label: &str) -> String {
    let number = label.trim_end_matches('.');
    if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) {
        return format!("#volta({number})");
    }
    let list: Vec<&str> = label.split([',', ' ']).filter(|s| !s.is_empty()).collect();
    if !list.is_empty() && list.iter().all(|s| s.chars().all(|c| c.is_ascii_digit())) {
        return format!("#volta[{}.]", list.join(", "));
    }
    format!("#volta[{}]", write::markup(label))
}

/// A label for each part: its instrument, numbered where several play it.
fn labels(all: &[Voicing]) -> Vec<String> {
    let id = |v: &Voicing| v.instruments[0].1.id;
    (0..all.len())
        .map(|i| {
            let of = id(&all[i]);
            let several = all.iter().filter(|v| id(v) == of).count() > 1;
            let n = all[..=i].iter().filter(|v| id(v) == of).count();
            if several { format!("{of}{n}") } else { of.into() }
        })
        .collect()
}

/// Take away the beams that brackets cannot write, which go in or out of a
/// tuplet, or over a barline where there are `several` voices.
fn nest_beams(bars: &mut [Vec<Item>], several: bool) {
    /// Call `f` for each `[` and `]`, numbered, with the block it is in.
    fn each(items: &mut [Item], block: usize, blocks: &mut usize, f: &mut impl FnMut(usize, bool) -> bool) {
        for i in items {
            match i {
                Item::Event(e) => e.marks.retain(|m| !matches!(m.as_str(), "[" | "]") || f(block, m == "[")),
                Item::Tuplet { items, .. } => {
                    *blocks += 1;
                    each(items, *blocks, blocks, f);
                }
                _ => {}
            }
        }
    }
    let mut walk = |f: &mut dyn FnMut(usize, bool) -> bool| {
        let mut blocks = 0;
        for bar in bars.iter_mut() {
            let block = blocks;
            each(bar, if several { block } else { 0 }, &mut blocks, &mut |b, open| f(b, open));
            blocks += usize::from(several);
        }
    };
    let (mut open, mut crossing, mut n) = (None, HashSet::new(), 0);
    walk(&mut |block, start| {
        if start {
            // The one before it never ended.
            crossing.extend(open.replace((block, n)).map(|o: (usize, usize)| o.1));
        } else {
            match open.take() {
                Some((b, _)) if b == block => {}
                o => crossing.extend(o.map(|o| o.1).into_iter().chain([n])),
            }
        }
        n += 1;
        true
    });
    crossing.extend(open.map(|o| o.1));
    n = 0;
    walk(&mut |_, _| {
        n += 1;
        !crossing.contains(&(n - 1))
    });
}

/// Marks for every part, each once.
#[derive(Default)]
struct Marks(Vec<(Frac, String)>);

impl Marks {
    /// Whether a text of a part only repeats the tempo mark over the score,
    /// which every part has.
    fn tempo(&self, t: Frac, text: &str) -> bool {
        let words = text.trim_start_matches(['^', '_']).trim_start_matches("#markup").trim_matches(['[', ']', '"', '*', '_']);
        self.0.iter().any(|m| m.1.starts_with("#tempo") && m.1.ends_with(&format!("[{words}]")) && (m.0.f64() - t.f64()).abs() <= 1.0)
    }
    fn put(&mut self, t: Frac, m: String) {
        // Two parts may write the same tempo with and without its number.
        let kind = |m: &str| m.split(['(', '[']).next().unwrap_or("").to_string();
        let single = m.starts_with("#tempo") || m.starts_with("#mark") || m.starts_with("#segno") || m.starts_with("#coda");
        match self.0.iter_mut().find(|o| o.0 == t && (o.1 == m || single && kind(&o.1) == kind(&m))) {
            Some(o) if o.1.starts_with("#tempo(") && m.starts_with("#tempo[") => o.1.push_str(m.trim_start_matches("#tempo")),
            Some(o) if o.1.starts_with("#tempo[") && m.starts_with("#tempo(") && !m.contains('[') => {
                let words = o.1.trim_start_matches("#tempo").to_string();
                o.1 = format!("{m}{words}");
            }
            Some(_) => {}
            None => self.0.push((t, m)),
        }
    }
}

struct PartBuilder<'a, 'b> {
    pi: usize,
    p: &'b RawPart<'a>,
    v: &'b Voicing,
    starts: &'b [Frac],
    looks: &'b Looks,
    lost: &'b mut Lost,
    all: &'b mut Marks,
    shown: Shown,
}

/// Where a mark can go: an event of a lane.
type Spot = (usize, usize);

impl<'a> PartBuilder<'a, '_> {
    fn end(&self) -> Frac {
        self.starts.last().copied().unwrap_or(Frac::ZERO)
    }

    fn part(&mut self, label: &str) -> Part {
        let first = self.v.instruments[0].1;
        let mut part = Part { label: label.into(), instrument: first.id.into(), ..Part::default() };
        // Names that programs give to parts without one.
        let generic = |n: &str| matches!(n, "MusicXML Part" | "Untitled" | "Part") || n.strip_prefix(['P', 'p']).is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()));
        if !generic(&self.p.name) {
            // A part without a name prints none.
            part.name = Some(self.p.name.clone()).filter(|n| n != first.name && !(n.is_empty() && first.is_sketch()));
            part.short = self.p.short.clone().filter(|n| n != first.short && (part.name.is_some() || !n.is_empty()));
            if self.p.name.is_empty() && self.p.short.as_ref().is_none_or(String::is_empty) {
                part.short = None;
            }
        }
        for (k, &staff) in self.v.staves.iter().enumerate() {
            let st = self.staff(&mut part, k, staff);
            part.staves.push(st);
        }
        part
    }

    // ── notes ────────────────────────────────────────────────────────────

    fn tone(&mut self, n: Node<'a, 'a>, t: Frac, k: usize, staff: usize, grace: bool) -> Option<Tone> {
        let inst = self.v.instrument(t);
        let place = |n: Node, step: &str, octave: &str| -> Option<(u8, i8)> {
            let s = STEP_NAMES.iter().position(|c| n.value(step).is_some_and(|v| v.starts_with(*c)))? as u8;
            Some((s, n.number::<i8>(octave)?.clamp(-2, 11)))
        };
        let own = n.child("pitch").map(|p| (p, place(p, "step", "octave")));
        if self.v.percussion {
            let at = own.and_then(|o| o.1).or_else(|| n.child("unpitched").and_then(|u| place(u, "display-step", "display-octave")));
            // Places are named as in the treble clef, whose middle line is B4.
            let pos = at.map_or(0, |(s, o)| Pitch::new(s, 0, o).diatonic() - 34);
            let head = n.value("notehead");
            let pos = match inst.staff_lines {
                // Some programs name the one line E4, as the lowest of five,
                // some B4, as the middle one.
                1 => match pos {
                    0 | -4 => 0,
                    1.. | -3 | -2 => 1,
                    _ => -1,
                },
                // The lowest line is E4.
                n @ 2..=4 => pos + 5 - n as i32,
                _ => pos,
            };
            let mut tone = Tone::drum(&players::drum(inst, played_by(n, &self.p.players), pos, head));
            tone.tie = tied(n);
            return Some(tone);
        }
        let Some((p, Some((step, octave)))) = own else {
            if n.child("unpitched").is_some() {
                self.lost.add("note without a pitch in a part with pitches", "notes without a pitch in parts with pitches");
            }
            return None;
        };
        let alter = p.number::<f64>("alter").unwrap_or(0.0);
        if alter.fract() != 0.0 {
            self.lost.add("microtone, imported without its quarter tone", "microtones, imported without their quarter tones");
        }
        let written = Pitch::new(step, alter.trunc().clamp(-3.0, 3.0) as i8, octave);
        let pitch = written.transpose(self.v.interval(t, staff));
        let pitch = if pitch.alter.abs() > crate::pitch::MAX_ALTER { pitch.simplified() } else { pitch };
        let mut tone = Tone::new(pitch);
        tone.tie = tied(n);
        tone.sign = marks::sign(n);
        tone.head = marks::head(n, self.lost);
        let key = (self.pi, k, t, pitch.semitones(), grace);
        if tone.sign == Sign::Auto && self.looks.forced.contains(&key) {
            tone.sign = Sign::Forced;
        }
        marks::fingers(n, fretted::is_fretted(inst.id), &mut tone);
        Some(tone)
    }

    /// The notes of a staff of the file.
    fn events(&mut self, k: usize, staff: usize) -> Vec<Ev<'a>> {
        let mut out: Vec<Ev<'a>> = vec![];
        // Grace notes wait for the note they lead to.
        let mut graces: HashMap<&str, Vec<(bool, Event, Node<'a, 'a>)>> = HashMap::new();
        for (b, bar) in self.p.bars.iter().enumerate() {
            self.lost.bar(&bar.number);
            let end = self.starts[b + 1];
            for n in bar.notes.iter().filter(|n| n.staff == staff) {
                let at = self.starts[b] + n.at;
                if n.cue {
                    self.lost.add("cue-sized note", "cue-sized notes");
                    continue;
                }
                if n.hidden {
                    if n.kind == Kind::Note {
                        self.lost.add("hidden note", "hidden notes");
                    }
                    continue;
                }
                let slash = n.kind == Kind::Note && n.nodes[0].value("notehead") == Some("slash") && n.nodes[0].value("stem") == Some("none") && n.nodes[0].child("unpitched").is_some();
                let mut tones: Vec<Tone> = vec![];
                if n.kind == Kind::Note && !slash {
                    for (i, node) in n.nodes.iter().enumerate() {
                        let Some(t) = self.tone(*node, at, k, staff, n.grace.is_some()) else { continue };
                        if tones.iter().any(|o| (o.pitch, &o.drum) == (t.pitch, &t.drum)) {
                            continue;
                        }
                        let key = (self.pi, k, at, t.pitch.semitones(), n.grace.is_some());
                        let beam = node.all("beam").find(|b| b.attribute("number").is_none_or(|n| n == "1")).filter(|_| i == 0);
                        let flagged = n.value.is_some_and(|v| v.log > 3);
                        self.shown.notes.insert(key, Note { accidental: node.child("accidental").is_some(), beam: beam.and_then(|b| b.text()).map(|t| t.trim().to_string()), flagged, first: i == 0, place: (usize::MAX, 0) });
                        tones.push(t);
                    }
                    if tones.is_empty() {
                        continue;
                    }
                }
                if let Some(slash) = n.grace {
                    if tones.is_empty() {
                        continue;
                    }
                    // Grace notes are an eighth or shorter, or a quarter.
                    let value = n.value.filter(|v| v.log >= 3).unwrap_or(Duration { log: 4, dots: 0 });
                    tones.iter_mut().for_each(|t| t.tie = false);
                    let mut e = Event::note(tones, Duration { log: value.log, dots: 0 });
                    let nodes: Vec<Node> = n.nodes.clone();
                    marks::on(&nodes, &mut e.marks, self.lost);
                    graces.entry(n.voice).or_default().push((slash, e, n.nodes[0]));
                    continue;
                }
                let mut e = Ev {
                    at,
                    dur: n.dur,
                    bar: b,
                    voice: n.voice,
                    kind: n.kind,
                    value: n.value,
                    ratio: n.ratio,
                    tones,
                    slash,
                    marks: vec![],
                    before: vec![],
                    graces: vec![],
                    nodes: n.nodes.clone(),
                    grace_nodes: vec![],
                };
                let whole = end - self.starts[b];
                if n.kind == Kind::BarRest || n.kind == Kind::Rest && n.at.is_zero() && (n.dur == whole || n.value.is_none() && n.dur > whole) {
                    e.kind = Kind::BarRest;
                    e.ratio = (1, 1);
                    e.dur = whole;
                } else if e.end() > end {
                    e.dur = end - e.at;
                    e.value = None;
                }
                if e.dur <= Frac::ZERO {
                    continue;
                }
                if n.kind == Kind::Note {
                    for (slash, g, node) in graces.remove(n.voice).unwrap_or_default() {
                        e.graces.push((slash, g));
                        e.grace_nodes.push(node);
                    }
                }
                let nodes = e.nodes.clone();
                marks::on(&nodes, &mut e.marks, self.lost);
                out.push(e);
            }
        }
        if graces.values().any(|g| !g.is_empty()) {
            self.lost.add("grace note at the end of a voice", "grace notes at the end of a voice");
        }
        out
    }

    fn staff(&mut self, part: &mut Part, k: usize, staff: usize) -> Staff {
        let evs = self.events(k, staff);
        let mut lanes = voices::lanes(evs, self.p.bars.len());
        // A whole rest in a bar with other notes of its voice was no rest for
        // the bar.
        for l in &mut lanes {
            let mut count: HashMap<usize, usize> = HashMap::new();
            l.iter().for_each(|e| *count.entry(e.bar).or_default() += 1);
            l.retain(|e| e.kind != Kind::BarRest || count[&e.bar] == 1);
        }
        for (l, lane) in lanes.iter().enumerate() {
            for (i, e) in lane.iter().enumerate() {
                for t in &e.tones {
                    if let Some(n) = self.shown.notes.get_mut(&(self.pi, k, e.at, t.pitch.semitones(), false)) {
                        n.place = (l, i);
                    }
                }
            }
        }
        self.strings(&mut lanes);
        self.ties(&mut lanes);
        self.slurs(&mut lanes);
        let mut lines: Vec<write::Line> = self.fretting(part, k, &mut lanes);
        self.directions(part, k, staff, &mut lanes, &mut lines);
        self.symbols(k, staff, &mut lines);
        self.clefs(k, staff, &mut lanes);
        self.changes(k, &mut lanes);
        self.beams(k, &mut lanes);
        let lyrics = self.lyrics(&lanes);
        let mut voices: Vec<Vec<Vec<Item>>> = lanes.iter().enumerate().map(|(l, lane)| self.bars_of(l, lane)).collect();
        let several = voices.len() > 1;
        voices.iter_mut().for_each(|v| nest_beams(v, several));
        Staff { voices, lyrics, lines }
    }

    /// The music of a lane, bar by bar, with the barlines inside bars.
    fn bars_of(&self, l: usize, lane: &[Ev]) -> Vec<Vec<Item>> {
        (0..self.p.bars.len())
            .map(|b| {
                let (from, to) = (self.starts[b], self.starts[b + 1]);
                let evs: Vec<Ev> = lane.iter().filter(|e| e.bar == b).cloned().collect();
                let lines: Vec<(Frac, &'static str)> = self.p.bars[b].middle.iter().map(|m| (from + m.0, m.1.text())).filter(|m| m.1 != "|" && m.0 > from && m.0 < to).collect();
                let open = (b == 0 && l == 0 && self.p.bars[0].start.forward).then(|| Item::Command("|:".into()));
                if evs.is_empty() && lines.is_empty() && open.is_none() {
                    return vec![];
                }
                if let [e] = &evs[..] {
                    if e.kind == Kind::BarRest && e.marks.is_empty() && e.before.is_empty() && lines.is_empty() && open.is_none() {
                        return vec![];
                    }
                }
                if lines.is_empty() || l > 0 {
                    let mut out: Vec<Item> = open.into_iter().collect();
                    out.extend(if evs.is_empty() { vec![Item::Event(Event::bar_rest())] } else { voices::items(&evs, from, to, Frac::int(1)) });
                    return out;
                }
                // Each stretch between barlines on its own; a bar's rest is
                // divided.
                let mut out: Vec<Item> = open.into_iter().collect();
                let mut at = from;
                let resting = evs.iter().all(|e| e.kind == Kind::BarRest);
                for (t, line) in lines.iter().copied().chain([(to, "")]) {
                    let part: Vec<Ev> = evs.iter().filter(|e| e.at >= at && e.at < t).cloned().collect();
                    if resting {
                        let marks = part.first().map(|e| e.marks.clone()).unwrap_or_default();
                        out.extend(part.iter().flat_map(|e| e.before.clone()));
                        for (i, d) in write::values(t - at).unwrap_or_default().into_iter().enumerate() {
                            out.push(Item::Event(Event { marks: if i == 0 { marks.clone() } else { vec![] }, ..Event::rest(d) }));
                        }
                    } else {
                        out.extend(voices::items(&part, at, t.max(part.last().map_or(t, |e| e.end())), Frac::int(1)));
                    }
                    if !line.is_empty() {
                        out.push(Item::Command(line.into()));
                    }
                    at = t;
                }
                out
            })
            .collect()
    }

    // ── ties and slurs ───────────────────────────────────────────────────

    fn ties(&mut self, lanes: &mut [Vec<Ev<'a>>]) {
        for lane in lanes.iter_mut() {
            for i in 0..lane.len() {
                let end = lane[i].end();
                let next: Vec<(i32, Option<String>)> = lane.get(i + 1).filter(|n| n.at == end).map(|n| n.tones.iter().map(|t| (t.pitch.semitones(), t.drum.clone())).collect()).unwrap_or_default();
                let bar = self.p.bars[lane[i].bar].number.clone();
                for t in lane[i].tones.iter_mut().filter(|t| t.tie) {
                    if !next.contains(&(t.pitch.semitones(), t.drum.clone())) {
                        t.tie = false;
                        self.lost.bar(&bar);
                        self.lost.add("tie that leads to no such note in its voice", "ties that lead to no such note in their voice");
                    }
                }
            }
        }
    }

    /// Whether a lane has music in every bar from one to another, so that
    /// something can go on through them.
    fn goes_on(lanes: &[Vec<Ev>], l: usize, from: usize, to: usize) -> bool {
        l == 0 || (from..=to).all(|b| lanes[l].iter().any(|e| e.bar == b))
    }

    fn slurs(&mut self, lanes: &mut [Vec<Ev<'a>>]) {
        // Starts and ends in the order of time, with their numbers.
        let mut open: Vec<(&str, Spot, bool)> = vec![];
        let mut found: Vec<Span<(Spot, Spot, bool)>> = vec![];
        let mut order: Vec<Spot> = lanes.iter().enumerate().flat_map(|(l, v)| (0..v.len()).map(move |i| (l, i))).collect();
        order.sort_by_key(|s| (lanes[s.0][s.1].at, s.0));
        for &(l, i) in &order {
            let e = &lanes[l][i];
            let ends = |of: &[Node<'a, 'a>], kind: &str| -> Vec<(&'a str, bool)> {
                of.iter().flat_map(|n| voices::notations(*n)).filter(|n| n.has_tag_name("slur") && n.is("type", kind)).map(|n| (n.attribute("number").unwrap_or("1"), n.is("line-type", "dashed"))).collect()
            };
            let graces: Vec<(&str, bool)> = ends(&e.grace_nodes, "start");
            for (n, _) in ends(&e.nodes, "stop").into_iter().chain(ends(&e.grace_nodes, "stop")) {
                // A slur from its own grace notes is theirs.
                if graces.iter().any(|g| g.0 == n) {
                    continue;
                }
                let from = open.iter().rposition(|o| o.0 == n && o.1 .0 == l).or_else(|| open.iter().rposition(|o| o.0 == n));
                if let Some((_, from, dashed)) = from.map(|k| open.remove(k)) {
                    found.push(Span { from: lanes[from.0][from.1].at, to: e.at, what: (from, (l, i), dashed) });
                }
            }
            let own = ends(&e.nodes, "start").into_iter().chain(graces.iter().copied().filter(|g| !ends(&e.nodes, "stop").iter().any(|s| s.0 == g.0)));
            open.extend(own.map(|(n, dashed)| (n, (l, i), dashed)));
        }
        let mut kept: Vec<Vec<(usize, usize, bool)>> = vec![vec![]; lanes.len()];
        for s in found {
            let ((la, a), (lb, b), dashed) = s.what;
            self.lost.bar(&self.p.bars[lanes[la][a].bar].number.clone());
            if la != lb || !Self::goes_on(lanes, la, lanes[la][a].bar, lanes[la][b].bar) {
                self.lost.add("slur between voices", "slurs between voices");
            } else if !lanes[la][a].is_note() || !lanes[la][b].is_note() || a >= b {
                self.lost.add("slur that does not go from a note to a later one", "slurs that do not go from a note to a later one");
            } else if la == 0 && (a + 1..=b).any(|i| words(&lanes[0][i]).next().is_some()) {
                self.lost.add("slur over notes with syllables of their own", "slurs over notes with syllables of their own");
            } else if !kept[la].iter().any(|k| (k.0, k.1) == (a, b)) {
                kept[la].push((a, b, dashed));
            }
        }
        for (l, mut v) in kept.into_iter().enumerate() {
            v.sort_by_key(|s| (s.0, std::cmp::Reverse(s.1)));
            let named = names(&v, |a, b| a.0 < b.0 && b.0 < a.1 && a.1 < b.1);
            for (&(a, b, dashed), name) in v.iter().zip(named) {
                let at = name.map(|n| format!("@{n}")).unwrap_or_default();
                lanes[l][a].marks.push(if dashed { format!("#slur(dashed){at}") } else { format!("({at}") });
                lanes[l][b].marks.push(format!("){at}"));
            }
        }
    }

    fn lyrics(&mut self, lanes: &[Vec<Ev<'a>>]) -> Vec<Verse> {
        // Verses by their numbers, in the order of these.
        let mut verses: Vec<&str> = lanes[0].iter().flat_map(words).map(|w| w.0).collect();
        verses.sort_by_key(|v| (v.parse::<i64>().unwrap_or(i64::MAX), *v));
        verses.dedup();
        for lane in &lanes[1..] {
            for e in lane.iter().filter(|e| words(e).next().is_some()) {
                self.lost.bar(&self.p.bars[e.bar].number.clone());
                self.lost.add("syllable under a second voice", "syllables under second voices");
            }
        }
        let mut out: Vec<Verse> = verses.iter().map(|_| Verse { label: None, bars: vec![vec![]; self.p.bars.len()] }).collect();
        // Where each verse ends: with its last word, or the last note
        // that word is held over.
        let mut over = vec![(0, 0); out.len()];
        let mut held = vec![false; out.len()];
        let mut slurred = 0;
        let mut tied = false;
        for e in &lanes[0] {
            if !e.is_note() {
                held.fill(false);
                tied = false;
                continue;
            }
            let ends = e.marks.iter().filter(|m| m.starts_with(')')).count();
            let starts = e.marks.iter().filter(|m| m.starts_with('(') || m.starts_with("#slur")).count();
            let takes = !e.slash && slurred == 0 && !tied;
            slurred = slurred + starts - ends.min(slurred + starts);
            tied = e.tones.iter().all(|t| t.tie) && !e.tones.is_empty();
            if !takes {
                if words(e).next().is_some() {
                    self.lost.bar(&self.p.bars[e.bar].number.clone());
                    self.lost.add("syllable on a tied or slurred note", "syllables on tied or slurred notes");
                }
                continue;
            }
            for ((v, number), (end, held)) in out.iter_mut().zip(&verses).zip(over.iter_mut().zip(&mut held)) {
                let Some((_, n)) = words(e).find(|w| w.0 == *number) else {
                    v.bars[e.bar].push("_".into());
                    if *held {
                        *end = (e.bar, v.bars[e.bar].len());
                    }
                    continue;
                };
                let mut text = String::new();
                for c in n.children() {
                    match c.tag_name().name() {
                        "text" => text.push_str(c.text().unwrap_or("").trim_matches([' ', '\n', '\t', '\r'])),
                        "elision" => text.push('~'),
                        _ => {}
                    }
                }
                // `1. Glo-`: the number is the verse's.
                if v.label.is_none() && v.bars.iter().flatten().all(|w| w == "_") {
                    let digits = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
                    if let Some(rest) = text[digits..].strip_prefix('.').filter(|r| digits > 0 && !r.trim().is_empty()) {
                        v.label = Some(text[..=digits].to_string());
                        text = rest.trim_matches(['\u{a0}', ' ']).to_string();
                    }
                }
                let hyphen = matches!(n.value("syllabic"), Some("begin" | "middle"));
                v.bars[e.bar].push(write::syllable(&text, hyphen));
                *end = (e.bar, v.bars[e.bar].len());
                *held = n.child("extend").is_some();
            }
        }
        for (v, (bar, words)) in out.iter_mut().zip(over) {
            v.bars[bar].truncate(words);
            v.bars[bar + 1..].iter_mut().for_each(Vec::clear);
        }
        out
    }

    // ── instruments ──────────────────────────────────────────────────────

    /// Strings from the tab staff, for the notes of the staff it goes with.
    fn strings(&mut self, lanes: &mut [Vec<Ev<'a>>]) {
        let Some(tab) = self.v.tab else { return };
        let mut on: HashMap<(Frac, i32), u8> = HashMap::new();
        for (b, bar) in self.p.bars.iter().enumerate() {
            for n in bar.notes.iter().filter(|n| n.staff == tab && n.kind == Kind::Note && n.grace.is_none()) {
                let at = self.starts[b] + n.at;
                for node in &n.nodes {
                    let mut lost = Lost::default();
                    std::mem::swap(self.lost, &mut lost);
                    let tone = self.tone(*node, at, 0, tab, false);
                    std::mem::swap(self.lost, &mut lost);
                    if let Some(Tone { string: Some(s), pitch, .. }) = tone {
                        on.insert((at, pitch.semitones()), s);
                    }
                }
            }
        }
        for e in lanes.iter_mut().flatten() {
            let at = e.at;
            for t in &mut e.tones {
                t.string = t.string.or(on.get(&(at, t.pitch.semitones())).copied());
            }
        }
    }

    /// The tuning, the capo and the staves of a fretted part.
    fn fretting(&mut self, part: &mut Part, k: usize, lanes: &mut [Vec<Ev<'a>>]) -> Vec<write::Line> {
        let inst = self.v.instruments[0].1;
        if k > 0 || !fretted::is_fretted(inst.id) {
            return vec![];
        }
        let mut commands = vec![];
        let only_tab = self.v.tab.is_none() && self.p.bars.iter().flat_map(|b| &b.clefs).any(|c| c.2 == Some(ClefKind::Tab));
        match (self.v.tab, only_tab) {
            (Some(_), _) => {}
            (None, true) => commands.push("#tab(show: tab)".to_string()),
            (None, false) => commands.push("#tab(show: notation)".into()),
        }
        for (_, _, d) in self.p.bars.iter().flat_map(|b| &b.details) {
            let mut open: Vec<(i32, String, i32)> = d
                .all("staff-tuning")
                .filter_map(|t| {
                    let step = t.value("tuning-step")?;
                    let alter = t.number::<f64>("tuning-alter").unwrap_or(0.0) as i8;
                    let octave: i8 = t.number("tuning-octave")?;
                    let s = STEP_NAMES.iter().position(|c| step.starts_with(*c))?;
                    let acc = if alter == 0 { String::new() } else { crate::pitch::spell_alter(alter) };
                    Some((t.attribute("line")?.parse().ok()?, format!("{step}{acc}{octave}"), Pitch::new(s as u8, alter, octave).semitones()))
                })
                .collect();
            // Lines are counted from the lowest.
            open.sort_by_key(|o| o.0);
            let usual = fretted::standard_tuning(inst.id).map(|t| t.strings.iter().rev().map(|s| s.open.semitones()).collect::<Vec<_>>());
            if !open.is_empty() && usual.is_some_and(|u| u != open.iter().map(|o| o.2).collect::<Vec<_>>()) {
                let text = open.iter().map(|o| o.1.clone()).collect::<Vec<_>>().join(" ");
                let c = format!("#tuning(strings: \"{text}\")");
                if fretted::Tuning::parse(&text, 24).is_ok() && !commands.contains(&c) {
                    commands.push(c);
                }
            }
            if let Some(c) = d.number::<u8>("capo").filter(|c| *c > 0) {
                let c = format!("#capo(fret: {c})");
                if !commands.contains(&c) {
                    commands.push(c);
                }
            }
        }
        let _ = part;
        if let Some(e) = lanes[0].first_mut() {
            e.before.splice(0..0, commands.into_iter().map(Item::Command));
        }
        vec![]
    }

    /// Where the player takes up another instrument.
    fn changes(&mut self, k: usize, lanes: &mut [Vec<Ev<'a>>]) {
        if k > 0 {
            return;
        }
        for (t, i) in &self.v.instruments[1..] {
            if let Some(e) = lanes[0].iter_mut().find(|e| e.at >= *t) {
                e.before.insert(0, Item::Change { instrument: i.id.into(), options: String::new() });
            }
        }
    }

    fn clefs(&mut self, k: usize, staff: usize, lanes: &mut [Vec<Ev<'a>>]) {
        let mut all: Vec<(Frac, ClefKind)> = vec![];
        for (b, bar) in self.p.bars.iter().enumerate() {
            for (t, _, c) in bar.clefs.iter().filter(|c| c.1 == staff) {
                let Some(c) = *c else { continue };
                let at = self.starts[b] + *t;
                // The last of several at one time is the one that shows.
                if all.last().is_some_and(|l| l.0 == at) {
                    all.pop();
                }
                if all.last().is_none_or(|l| l.1 != c) {
                    all.push((at, c));
                }
            }
        }
        if self.looks.clefs.contains(&(self.pi, k)) && !self.v.percussion {
            for (t, c) in all.iter().filter(|c| c.1 != ClefKind::Tab) {
                if let Some(e) = lanes[0].iter_mut().find(|e| e.at >= *t) {
                    e.before.push(Item::Command(format!("#clef({})", c.name())));
                }
            }
        }
        self.shown.clefs.push(all);
    }

    fn beams(&mut self, k: usize, lanes: &mut [Vec<Ev<'a>>]) {
        for e in lanes.iter_mut().flatten() {
            let Some(first) = e.tones.first() else { continue };
            for m in self.looks.beams.get(&(self.pi, k, e.at, first.pitch.semitones(), false)).into_iter().flatten() {
                e.marks.push(m.to_string());
            }
        }
    }

    // ── beside the notes ─────────────────────────────────────────────────

    fn symbols(&mut self, k: usize, staff: usize, lines: &mut Vec<write::Line>) {
        let mut chords = write::Line { command: "#chords".into(), ..write::Line::default() };
        let mut numerals = write::Line { command: "#numerals".into(), ..write::Line::default() };
        let mut figures = write::Line { command: "#figured-bass".into(), ..write::Line::default() };
        for (b, bar) in self.p.bars.iter().enumerate() {
            self.lost.bar(&bar.number);
            for (t, _, n) in bar.harmonies.iter().filter(|h| h.1 == staff) {
                let at = self.starts[b] + *t;
                if at >= self.starts[b + 1] {
                    continue;
                }
                if n.child("root").is_none() && (n.child("numeral").is_some() || n.child("function").is_some()) {
                    match symbols::numeral(*n) {
                        Some(s) => numerals.marks.push((at, s)),
                        None => self.lost.add("Roman numeral that Rastrum cannot write", "Roman numerals that Rastrum cannot write"),
                    }
                    continue;
                }
                match symbols::chord(*n, self.v.interval(at, staff)) {
                    // A symbol with spaces or signs of its own is quoted.
                    Some(s) => chords.marks.push((at, if s.chars().all(|c| c.is_ascii_alphanumeric() || c == '#' || c == '/') { s } else { write::string(&s) })),
                    None => self.lost.add("chord symbol that Rastrum cannot write", "chord symbols that Rastrum cannot write"),
                }
            }
            for (t, _, n) in bar.figures.iter().filter(|h| h.1 == staff) {
                if let Some(s) = symbols::figures(*n).filter(|_| self.starts[b] + *t < self.starts[b + 1]) {
                    figures.marks.push((self.starts[b] + *t, s));
                }
            }
        }
        let _ = k;
        for mut l in [chords, numerals, figures] {
            l.marks.dedup_by_key(|m| m.0);
            if !l.marks.is_empty() {
                lines.push(l);
            }
        }
    }

    /// The event that starts at a time, in the voice named if it can be.
    fn spot(lanes: &[Vec<Ev>], voice: Option<&str>, t: Frac) -> Option<Spot> {
        let found = |l: usize| lanes[l].binary_search_by_key(&t, |e| e.at).ok().map(|i| (l, i));
        let named = voice.and_then(|v| (0..lanes.len()).filter_map(found).find(|s| lanes[s.0][s.1].voice == v));
        named.or_else(|| (0..lanes.len()).find_map(found))
    }

    fn directions(&mut self, part: &mut Part, k: usize, staff: usize, lanes: &mut [Vec<Ev<'a>>], lines: &mut Vec<write::Line>) {
        let several = self.v.staves.len() > 1;
        let first = self.pi == 0 && k == 0;
        let end = self.end();
        let mut dynamics: Vec<(Frac, Option<&str>, String)> = vec![];
        let mut swells: Vec<Span<(&'static str, Option<&str>, String, bool, Vec<String>)>> = vec![];
        let mut strokes: Vec<Span<(Vec<String>, String, bool)>> = vec![];
        let mut octaves: Vec<Span<(i32, String, bool)>> = vec![];
        let mut marks: Vec<(Frac, Option<&str>, String)> = vec![];
        let mut here: Vec<(Frac, String)> = vec![];
        for (b, bar) in self.p.bars.iter().enumerate() {
            self.lost.bar(&bar.number);
            for (t, _, voice, n) in bar.directions.iter().filter(|d| d.1 == staff) {
                let at = (self.starts[b] + *t).min(end);
                for say in directions::read(*n, first, self.lost) {
                    match say {
                        Say::All(m) => self.all.put(at.min(self.starts[b + 1]), m),
                        Say::Dynamic(d) => dynamics.push((at, *voice, d)),
                        Say::Mark(m) => marks.push((at, *voice, m)),
                        Say::Here(m) => here.push((at, m)),
                        Say::Swell(kind, text, id) => swells.push(Span { from: at, to: end, what: (kind, *voice, id, true, text.into_iter().collect()) }),
                        Say::Line(args, id) => strokes.push(Span { from: at, to: end, what: (args, id, true) }),
                        Say::SwellEnd(text, id) => {
                            if let Some(s) = swells.iter_mut().rev().find(|s| s.what.3 && s.what.2 == id) {
                                (s.to, s.what.3) = (at, false);
                                s.what.4.extend(text);
                            } else if let Some(t) = text.as_deref().and_then(|t| t.strip_prefix("after: ")) {
                                marks.push((at, *voice, format!("_{}{t}", if t.starts_with('[') { "#markup" } else { "" })));
                            }
                        }
                        Say::LineEnd(cap, id) => {
                            if let Some(s) = swells.iter_mut().rev().find(|s| s.what.3 && s.what.2 == id) {
                                (s.to, s.what.3) = (at, false);
                            } else if let Some(s) = strokes.iter_mut().rev().find(|s| s.what.2 && s.what.1 == id) {
                                (s.to, s.what.2) = (at, false);
                                s.what.0.extend(cap);
                            }
                        }
                        Say::Octave(0, id) => {
                            if let Some(s) = octaves.iter_mut().rev().find(|s| s.what.2 && s.what.1 == id) {
                                (s.to, s.what.2) = (at, false);
                            }
                        }
                        Say::Octave(n, id) => octaves.push(Span { from: at, to: end, what: (n, id, true) }),
                    }
                }
            }
        }
        dynamics.sort_by_key(|d| d.0);
        dynamics.dedup_by(|a, b| a.0 == b.0 && a.2 == b.2);
        swells.retain(|s| s.to > s.from);
        swells.sort_by_key(|s| (s.from, s.to));
        swells.dedup_by(|a, b| (a.from, a.what.0) == (b.from, b.what.0));

        // Between the staves of a part that has several, or beside its one.
        let mut beside: Vec<(Frac, String)> = vec![];
        // Hairpins on notes where they start and end on notes of one voice.
        let mut on: Vec<Vec<Span<(usize, usize, String)>>> = vec![vec![]; lanes.len()];
        let mut off: Vec<Span<String>> = vec![];
        for s in &swells {
            let (kind, voice, _, _, texts) = &s.what;
            // `-<`, `#cresc`; with options a hairpin is a `#dynamic(…)[<]`.
            let kind = match (kind.len() == 1, texts.is_empty()) {
                (true, true) => format!("-{kind}"),
                (false, true) => kind.to_string(),
                (true, false) => format!("#dynamic({})[{kind}", texts.join(", ")),
                (false, false) => format!("{kind}({})", texts.join(", ")),
            };
            let from = Self::spot(lanes, *voice, s.from);
            let to = from.and_then(|(l, a)| {
                let lane = &lanes[l];
                let b = match lane.binary_search_by_key(&s.to, |e| e.at) {
                    Ok(b) => b,
                    // At the end of the music it ends on the last note.
                    Err(b) if s.to == end && b == lane.len() => b - 1,
                    Err(_) => return None,
                };
                (b > a && Self::goes_on(lanes, l, lane[a].bar, lane[b].bar)).then_some((l, a, b))
            });
            match to {
                Some((l, a, b)) => on[l].push(Span { from: s.from, to: s.to, what: (a, b, kind) }),
                None => off.push(Span { from: s.from, to: s.to, what: kind }),
            }
        }
        // Dynamics on notes, and those between them.
        let mut placed: Vec<HashSet<usize>> = vec![HashSet::new(); lanes.len()];
        for (t, voice, d) in &dynamics {
            // With the hairpin that ends or starts there.
            let swell = (0..lanes.len()).find_map(|l| on[l].iter().find_map(|s| [s.what.0, s.what.1].into_iter().find(|&i| lanes[l][i].at == *t)).map(|i| (l, i)));
            match swell.or_else(|| Self::spot(lanes, *voice, *t)) {
                Some((l, i)) => {
                    lanes[l][i].marks.push(format!("-{d}"));
                    placed[l].insert(i);
                }
                None if *t < end => beside.push((*t, format!("-{d}"))),
                None => self.lost.add("dynamic after the last note", "dynamics after the last note"),
            }
        }
        let start = |kind: &str, name: &Option<String>| {
            let name = name.as_ref().map(|n| format!("@{n}")).unwrap_or_default();
            format!("{kind}{name}{}", if kind.starts_with("#dynamic(") { "]" } else { "" })
        };
        for (l, spans) in on.iter().enumerate() {
            let named: Vec<Option<String>> = names(spans, |a, b| b.what.0 < a.what.1)
                .into_iter()
                .zip(spans)
                .map(|(n, s)| n.or_else(|| (s.what.0 + 1..s.what.1).any(|i| placed[l].contains(&i)).then(|| "x".to_string())))
                .collect();
            for (s, name) in spans.iter().zip(&named) {
                let (a, b, kind) = (s.what.0, s.what.1, &s.what.2);
                lanes[l][a].marks.push(start(kind, name));
                let ends_itself = placed[l].contains(&b) || spans.iter().zip(&named).any(|(o, n)| o.what.0 == b && n.is_none());
                if name.is_some() || !ends_itself {
                    lanes[l][b].marks.push(format!("-!{}", name.as_ref().map(|n| format!("@{n}")).unwrap_or_default()));
                }
            }
        }
        let loose: Vec<Frac> = beside.iter().map(|b| b.0).collect();
        let named: Vec<Option<String>> = names(&off, |a, b| b.from < a.to).into_iter().zip(&off).map(|(n, s)| n.or_else(|| loose.iter().any(|t| *t > s.from && *t < s.to).then(|| "x".to_string()))).collect();
        for (s, name) in off.iter().zip(&named) {
            beside.push((s.from, start(&s.what, name)));
            let ends_itself = loose.contains(&s.to) || off.iter().zip(&named).any(|(o, n)| o.from == s.to && n.is_none());
            if name.is_some() || !ends_itself {
                beside.push((s.to, format!("-!{}", name.as_ref().map(|n| format!("@{n}")).unwrap_or_default())));
            }
        }
        for (t, voice, m) in marks {
            if !first && self.all.tempo(t, &m) {
                continue;
            }
            match Self::spot(lanes, voice, t) {
                Some((l, i)) if !lanes[l][i].marks.contains(&m) => lanes[l][i].marks.push(m),
                Some(_) => {}
                None if t < end => beside.push((t, m)),
                // The pedal goes up with the last note.
                None if m.starts_with("#pedup") => {}
                None => self.lost.add("text after the last note", "texts after the last note"),
            }
        }
        for (t, m) in here {
            if let Some(e) = lanes[0].iter_mut().find(|e| e.at >= t) {
                e.before.push(Item::Command(m));
            }
        }
        // Lines run from note to note of the first voice.
        strokes.retain(|s| s.to > s.from);
        let ends: Vec<(usize, usize)> = strokes
            .iter()
            .filter_map(|s| {
                let a = lanes[0].iter().rposition(|e| e.at <= s.from)?;
                let b = lanes[0].iter().rposition(|e| e.at < s.to)?;
                Some((a, b.max(a)))
            })
            .collect();
        if ends.len() == strokes.len() {
            for (((a, b), name), s) in ends.iter().zip(names(&ends, |a, b| b.0 <= a.1)).zip(&strokes) {
                let at = name.map(|n| format!("@{n}")).unwrap_or_default();
                let args = if s.what.0.is_empty() { String::new() } else { format!("({})", s.what.0.join(", ")) };
                lanes[0][*a].marks.push(format!("#line{args}{at}"));
                lanes[0][*b].marks.push(format!("#endline{at}"));
            }
        }
        // Octave lines, in every voice that has notes under them.
        octaves.retain(|o| o.to > o.from);
        if self.looks.ottavas.contains(&(self.pi, k)) {
            for lane in lanes.iter_mut() {
                let mut now = 0;
                let mut bar = 0;
                for i in 0..lane.len() {
                    let at = lane[i].at;
                    // A second voice is written anew where it comes in.
                    let new = i == 0 || lane[i].bar > bar + 1;
                    let n = octaves.iter().find(|o| o.from <= at && at < o.to).map_or(0, |o| o.what.0);
                    if n != now || new && (i == 0 || n != 0) {
                        lane[i].before.push(Item::Command(format!("#ottava({n})")));
                    }
                    (now, bar) = (n, lane[i].bar);
                }
            }
        }
        self.shown.ottavas.push(octaves.iter().map(|o| (o.from, o.to, o.what.0)).collect());
        if !beside.is_empty() {
            beside.sort_by_key(|b| b.0);
            let line = write::Line { command: "#dynamics".into(), marks: beside, attached: true };
            if several && k == 0 {
                part.lines.push((1, line));
            } else {
                lines.push(line);
            }
        }
    }
}

/// Whether a note is tied to the next.
fn tied(n: Node) -> bool {
    n.all("tie").any(|t| t.is("type", "start")) || voices::notations(n).any(|t| t.has_tag_name("tied") && t.is("type", "start"))
}

/// The syllables of a note with the numbers of their verses.
fn words<'e, 'a>(e: &'e Ev<'a>) -> impl Iterator<Item = (&'a str, Node<'a, 'a>)> + 'e {
    e.nodes.iter().flat_map(|n| n.all("lyric")).filter(|l| l.all("text").any(|t| t.text().is_some_and(|t| !t.trim().is_empty()))).map(|l| (l.attribute("number").or(l.attribute("name")).unwrap_or("1"), l))
}
