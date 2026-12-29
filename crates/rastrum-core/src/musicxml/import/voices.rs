//! The music of a staff: its notes in voices, and a voice's notes in
//! tuplets.

use roxmltree::Node;

use super::read::{Element, Kind};
use crate::ast::Duration;
use crate::pitch::Frac;
use crate::write::{self, length, values, Event, Item, Tone, What};

/// A note, chord or rest of a voice. Times are from the start of the piece.
#[derive(Clone, Debug)]
pub(super) struct Ev<'a> {
    pub at: Frac,
    pub dur: Frac,
    pub bar: usize,
    pub voice: &'a str,
    pub kind: Kind,
    pub value: Option<Duration>,
    pub ratio: (u32, u32),
    pub tones: Vec<Tone>,
    /// A rhythm slash.
    pub slash: bool,
    pub marks: Vec<String>,
    /// Commands before it: clefs, octave lines.
    pub before: Vec<Item>,
    pub graces: Vec<(bool, Event)>,
    /// The `<note>` of each of its notes, and those of its grace notes.
    pub nodes: Vec<Node<'a, 'a>>,
    pub grace_nodes: Vec<Node<'a, 'a>>,
}

impl<'a> Ev<'a> {
    pub fn end(&self) -> Frac {
        self.at + self.dur
    }
    pub fn is_note(&self) -> bool {
        self.kind == Kind::Note
    }
    /// The elements in the `<notations>` of its notes.
    pub fn notations(&self) -> impl Iterator<Item = Node<'a, 'a>> + '_ {
        self.nodes.iter().flat_map(|n| notations(*n))
    }
}

pub(super) fn notations<'a>(n: Node<'a, 'a>) -> impl Iterator<Item = Node<'a, 'a>> {
    n.all("notations").flat_map(|x| x.children().filter(Node::is_element))
}

/// The notes of a staff by voice, each voice in a lane of its own. Lane 0 is
/// the first voice, which goes on through the whole piece; the others are
/// there where it is shared.
pub(super) fn lanes<'a>(mut evs: Vec<Ev<'a>>, bars: usize) -> Vec<Vec<Ev<'a>>> {
    evs.sort_by_key(|e| e.at);
    // Voices by name; notes that overlap others of their voice overflow into
    // one more.
    let mut voices: Vec<((&str, usize), Vec<Ev>)> = vec![];
    for e in evs {
        let mut over = 0;
        loop {
            let id = (e.voice, over);
            match voices.iter_mut().find(|v| v.0 == id) {
                Some(v) if v.1.last().is_some_and(|l| l.end() > e.at && l.dur > Frac::ZERO) => over += 1,
                Some(v) => break v.1.push(e),
                None => break voices.push((id, vec![e])),
            }
        }
    }
    let there: Vec<Vec<bool>> = voices.iter().map(|v| (0..bars).map(|b| v.1.iter().any(|e| e.bar == b && (e.is_note() || !e.marks.is_empty()))).collect()).collect();
    let count = |b: usize| there.iter().filter(|v| v[b]).count();
    // The voice whose stems go up where it shares the staff comes first; the
    // one with more music if they do not say.
    let up = |i: usize| -> i32 {
        let stems = voices[i].1.iter().filter(|e| count(e.bar) > 1).filter_map(|e| e.nodes.first()?.value("stem"));
        stems.map(|s| match s {
            "up" => 1,
            "down" => -1,
            _ => 0,
        }).sum::<i32>().signum()
    };
    let number = |v: &str| v.parse::<i64>().unwrap_or(i64::MAX);
    let mut order: Vec<usize> = (0..voices.len()).collect();
    order.sort_by_key(|&i| (-up(i), voices[i].0 .1, number(voices[i].0 .0), voices[i].0 .0));
    let mut lane: Vec<Vec<usize>> = vec![vec![0; bars]; voices.len()];
    for (l, &v) in order.iter().enumerate() {
        for b in 0..bars {
            // Alone in its bar, a voice is the music of the staff.
            lane[v][b] = if there[v][b] && count(b) == 1 { 0 } else { l };
        }
    }
    // Unless it is tied or slurred to a bar where it is not.
    for &v in &order[1.min(order.len())..] {
        let joined = joins(&voices[v].1, bars);
        let own = order.iter().position(|o| *o == v).unwrap_or(0);
        loop {
            let moved: Vec<usize> = (0..bars).filter(|&b| lane[v][b] == 0 && there[v][b]).filter(|&b| b > 0 && joined[b - 1] && lane[v][b - 1] != 0 || b + 1 < bars && joined[b] && lane[v][b + 1] != 0).collect();
            if moved.is_empty() {
                break;
            }
            moved.iter().for_each(|&b| lane[v][b] = own);
        }
    }
    let mut out: Vec<Vec<Ev>> = (0..voices.len().max(1)).map(|_| vec![]).collect();
    for (v, (_, evs)) in voices.into_iter().enumerate() {
        for e in evs {
            let l = lane[v][e.bar];
            // Rests of a voice that has nothing else in the bar are only
            // there to fill it.
            if there[v][e.bar] || l == 0 && count(e.bar) == 0 {
                out[l].push(e);
            }
        }
    }
    for l in &mut out {
        l.sort_by_key(|e| e.at);
    }
    // Where no voice plays, the rests of only one are needed.
    let mut resting: Vec<Option<&str>> = vec![None; bars];
    out[0].retain(|e| count(e.bar) > 0 || *resting[e.bar].get_or_insert(e.voice) == e.voice);
    out.retain({
        let mut first = true;
        move |l| std::mem::take(&mut first) || !l.is_empty()
    });
    out
}

/// Whether a tie or slur of the voice goes from each bar into the next.
fn joins(evs: &[Ev], bars: usize) -> Vec<bool> {
    let mut out = vec![false; bars];
    let mut open: Vec<&str> = vec![];
    for (i, e) in evs.iter().enumerate() {
        for s in e.notations().filter(|n| n.has_tag_name("slur")) {
            let number = s.attribute("number").unwrap_or("1");
            match s.attribute("type") {
                Some("start") => open.push(number),
                Some("stop") => open.retain(|n| *n != number),
                _ => {}
            }
        }
        let Some(next) = evs.get(i + 1).filter(|n| n.bar > e.bar) else { continue };
        if next.bar == e.bar + 1 && next.at == e.end() && e.tones.iter().any(|t| t.tie) || !open.is_empty() {
            (e.bar..next.bar).for_each(|b| out[b] = true);
        }
    }
    out
}

/// The music of a bar from `from` to `to`. `scale` is how much longer a note
/// value is than the time it takes, in the tuplets round it.
pub(super) fn items(evs: &[Ev], from: Frac, to: Frac, scale: Frac) -> Vec<Item> {
    nested(evs, from, to, scale, 0)
}

/// How many tuplets inside each other are read.
const DEEPEST: usize = 4;

fn nested(evs: &[Ev], from: Frac, to: Frac, scale: Frac, depth: usize) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    let mut at = from;
    let mut i = 0;
    while let Some(e) = evs.get(i) {
        if e.at > at {
            gap(&mut out, (e.at - at) * scale);
        }
        out.extend(e.before.iter().cloned());
        let rel = Frac::new(e.ratio.0 as i64, e.ratio.1 as i64) / scale;
        if rel != Frac::int(1) && e.value.is_some() && e.dur > Frac::ZERO && depth < DEEPEST {
            let g = group(evs, i, scale);
            // It ends where its last note does, or later if it is not full.
            let last = evs[g.end - 1].end();
            let whole = Frac::new(g.den as i64, 1) * g.unit / scale;
            let full = e.at + whole * Frac::int(((last - e.at) / whole).n.div_euclid(((last - e.at) / whole).d) + i64::from(((last - e.at) / whole).d != 1));
            let end = if full <= evs.get(g.end).map_or(to, |n| n.at) { full.max(last) } else { last };
            let ratio = Frac::new(g.num as i64, g.den as i64);
            let mut inner: Vec<Ev> = evs[i..g.end].to_vec();
            inner[0].before.clear();
            let inner = nested(&inner, e.at, end, scale * ratio, depth + 1);
            push_tuplet(&mut out, g, (end - e.at) * scale * ratio, inner);
            at = end;
            i = evs.iter().position(|n| n.at >= end).unwrap_or(evs.len()).max(i + 1);
            continue;
        }
        event(&mut out, e, scale);
        at = at.max(e.end());
        i += 1;
    }
    if to > at {
        gap(&mut out, (to - at) * scale);
    }
    out
}

/// The notes of a tuplet: up to `end`, `num` of `unit` in the time of `den`.
struct Group {
    end: usize,
    num: u32,
    den: u32,
    /// The value counted, as it is written.
    unit: Frac,
    options: Vec<String>,
}

fn group(evs: &[Ev], i: usize, scale: Frac) -> Group {
    let rel = |e: &Ev| Frac::new(e.ratio.0 as i64, e.ratio.1 as i64) / scale;
    let first = rel(&evs[i]);
    let inside = (i..evs.len()).take_while(|&k| rel(&evs[k]) != Frac::int(1)).last().unwrap_or(i) + 1;
    let marks = |e: &Ev<'_>, kind: &str| -> Vec<(String, (Option<u32>, Option<u32>), Option<String>)> {
        let number = |t: Node, side: &str| t.child(side).and_then(|s| s.number::<u32>("tuplet-number"));
        e.notations().filter(|n| n.has_tag_name("tuplet") && n.is("type", kind)).map(|t| (t.attribute("number").unwrap_or("1").to_string(), (number(t, "tuplet-actual"), number(t, "tuplet-normal")), t.attribute("show-number").map(str::to_string))).collect()
    };
    let written = |k: usize| evs[k].value.map_or(evs[k].dur, length);
    // The mark that goes the furthest is the outermost tuplet that is not
    // open yet.
    let marked = marks(&evs[i], "start").into_iter().filter_map(|(n, ratio, show)| Some(((i..inside).find(|&k| marks(&evs[k], "stop").iter().any(|s| s.0 == n))? + 1, ratio, show))).max_by_key(|m| m.0);
    let by_ratio = |r: Frac| if scale == Frac::int(1) && r == first { evs[i].ratio } else { (r.n as u32, r.d as u32) };
    let (end, (num, den), show) = match marked {
        Some((end, (Some(a), Some(n)), show)) if a > 0 && n > 0 => {
            // Files disagree on whether these are the tuplet's own numbers.
            let own = Frac::new(a as i64, n as i64);
            let fits = (i..end).all(|k| rel(&evs[k]) == own) || (i..end).any(|k| marks(&evs[k], "start").len() > usize::from(k == i));
            (end, if fits { (a, n) } else { by_ratio(first) }, show)
        }
        Some((end, _, show)) => {
            let outer = (i..end).map(|k| rel(&evs[k])).min().unwrap_or(first);
            (end, by_ratio(outer), show)
        }
        None => {
            // As many notes as make the tuplet full.
            let mut end = inside;
            let (mut sum, mut least) = (Frac::ZERO, Frac::int(4));
            for k in i..inside {
                if rel(&evs[k]) != first {
                    end = k.max(i + 1);
                    break;
                }
                sum = sum + evs[k].dur * scale * first;
                least = least.min(evs[k].value.map_or(evs[k].dur, |v| length(Duration { log: v.log, dots: 0 })));
                let counted = sum / (Frac::int(by_ratio(first).0 as i64) * least);
                if k > i && counted.d == 1 {
                    end = k + 1;
                    break;
                }
            }
            (end, by_ratio(first), None)
        }
    };
    // What is counted: the value that `num` of make up the whole, if there
    // is one, and else the shortest.
    let total = evs[end - 1].end() - evs[i].at;
    let unit = total * scale / Frac::int(den as i64);
    let plain = |f: Frac| (0..=8).any(|log| length(Duration { log, dots: 0 }) == f);
    let least = (i..end).map(written).map(|w| (0..=8).map(|log| length(Duration { log, dots: 0 })).find(|v| *v <= w).unwrap_or(w)).min().unwrap_or(unit);
    let unit = if plain(unit) { unit } else { least };
    let options = match show.as_deref() {
        Some("none") => vec!["number: none".to_string()],
        Some("both") => vec!["number: ratio".to_string()],
        _ => vec![],
    };
    Group { end, num, den, unit, options }
}

/// The values of the notes in items, inner tuplets as one.
fn atoms(items: &[Item]) -> Vec<Frac> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Event(e) => Some(length(e.dur)),
            Item::Tuplet { num, den, items, .. } => Some(atoms(items).into_iter().fold(Frac::ZERO, |a, b| a + b) * Frac::new(*den as i64, *num as i64)),
            _ => None,
        })
        .collect()
}

/// The value a tuplet counts if none is written: as `model::tuplet_unit`.
fn counted(items: &[Item], den: u32) -> Frac {
    let mut lengths = atoms(items);
    lengths.sort();
    lengths.dedup();
    let Some(&shortest) = lengths.first() else { return Frac::new(1, 8) };
    let mut unit = (0..=8).map(|log| length(Duration { log, dots: 0 })).find(|v| *v <= shortest).unwrap_or(shortest);
    if lengths.len() == 1 && unit == shortest {
        return unit;
    }
    while unit * Frac::int(den as i64) < Frac::new(1, 4) {
        unit = unit * Frac::int(2);
    }
    unit
}

fn push_tuplet(out: &mut Vec<Item>, g: Group, written: Frac, items: Vec<Item>) {
    let full = |unit: Frac| (written / (unit * Frac::int(g.num as i64))).d == 1;
    // Tuplets of the same kind that follow each other are written as one, if
    // they are read as several again.
    if let Some(Item::Tuplet { num, den, unit: None, options, items: before }) = out.last_mut() {
        let one = |v: &[Item]| v.iter().all(|i| matches!(i, Item::Event(_)));
        if (*num, *den) == (g.num, g.den) && *options == g.options && one(before) && one(&items) && full(g.unit) && counted(&items, g.den) == g.unit {
            let joined: Vec<Item> = before.iter().chain(&items).cloned().collect();
            let len = |v: &[Item]| atoms(v).into_iter().fold(Frac::ZERO, |a, b| a + b);
            let even = len(before) == g.unit * Frac::int(g.num as i64) * Frac::int((len(before) / (g.unit * Frac::int(g.num as i64))).n);
            if even && counted(before, g.den) == g.unit && counted(&joined, g.den) == g.unit {
                *before = joined;
                return;
            }
        }
    }
    let unit = (counted(&items, g.den) != g.unit).then(|| (0..=8).map(|log| Duration { log, dots: 0 }).find(|d| length(*d) == g.unit)).flatten();
    out.push(Item::Tuplet { num: g.num, den: g.den, unit, options: g.options, items });
}

/// Time in which nothing is printed.
fn gap(out: &mut Vec<Item>, len: Frac) {
    pieces(out, len, &mut |d| Event::spacer(d));
}

/// Note values that last `len`, in a tuplet of their own if they need one.
fn pieces(out: &mut Vec<Item>, len: Frac, make: &mut dyn FnMut(Duration) -> Event) {
    if let Some(v) = values(len) {
        out.extend(v.into_iter().map(|d| Item::Event(make(d))));
        return;
    }
    let num = len.d >> len.d.trailing_zeros();
    if num == 1 || num > 999 {
        return;
    }
    let den = 1i64 << (63 - num.leading_zeros() as i64);
    if let Some(v) = values(len * Frac::new(num, den)) {
        let items = v.into_iter().map(|d| Item::Event(make(d))).collect();
        out.push(Item::Tuplet { num: num as u32, den: den as u32, unit: None, options: vec!["number: none".into(), "bracket: never".into()], items });
    }
}

fn event(out: &mut Vec<Item>, e: &Ev, scale: Frac) {
    // Slashed and unslashed grace notes apart.
    for (slash, g) in &e.graces {
        match out.last_mut() {
            Some(Item::Grace { slash: s, notes }) if s == slash => notes.push(g.clone()),
            _ => out.push(Item::Grace { slash: *slash, notes: vec![g.clone()] }),
        }
    }
    let what = match e.kind {
        Kind::BarRest => What::BarRest,
        Kind::Rest => What::Rest,
        Kind::Note if e.slash => What::Slash,
        Kind::Note => What::Notes(e.tones.clone()),
    };
    let make = |what: What, dur: Duration, marks: Vec<String>| Event { what, dur, marks };
    if e.kind == Kind::BarRest {
        out.push(Item::Event(make(what, Duration { log: 1, dots: 0 }, e.marks.clone())));
        return;
    }
    let long = e.dur * scale;
    if let Some(v) = e.value.filter(|v| write::length(*v) == long) {
        out.push(Item::Event(make(what, v, e.marks.clone())));
        return;
    }
    // A length that no note value has: tied notes.
    let mut parts = vec![];
    let mut first = true;
    pieces(&mut parts, long, &mut |d| make(what.clone(), d, if std::mem::take(&mut first) { e.marks.clone() } else { vec![] }));
    tie(&mut parts, &e.tones);
    out.extend(parts);
}

/// Tie all notes but the last to the next.
fn tie(parts: &mut [Item], tones: &[Tone]) {
    fn notes(items: &mut [Item]) -> Vec<&mut Event> {
        items
            .iter_mut()
            .flat_map(|i| match i {
                Item::Event(e) => vec![e],
                Item::Tuplet { items, .. } => notes(items),
                _ => vec![],
            })
            .collect()
    }
    let mut all = notes(parts);
    let Some(last) = all.len().checked_sub(1) else { return };
    for (i, e) in all.iter_mut().enumerate() {
        if let What::Notes(t) = &mut e.what {
            for (k, t) in t.iter_mut().enumerate() {
                t.tie = i < last || tones[k].tie;
                if i > 0 {
                    t.fingering.clear();
                    t.string = None;
                }
            }
        }
    }
}
