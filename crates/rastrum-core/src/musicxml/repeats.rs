//! Bar repeat signs written out: MusicXML marks the bars that a sign stands
//! for (`<measure-repeat>`) and holds their music, so that it plays.

use std::sync::Arc;

use crate::model::{measure_index, EvKind, Event, Score, Staff, Tuplet, Voice};
use crate::pitch::Frac;

/// Bars that bar repeat signs stand for on a staff.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Repeated {
    pub staff: usize,
    pub start: Frac,
    pub end: Frac,
    /// How many bars each sign repeats.
    pub bars: u32,
}

/// The score with the music its bar repeats stand for, and where they are.
pub(crate) fn write_out(score: &Score) -> (Score, Vec<Repeated>) {
    let mut score = score.clone();
    let mut found: Vec<Repeated> = vec![];
    for si in 0..score.staves.len() {
        let st = score.staves[si].clone();
        if !st.voices.iter().flat_map(|v| &v.events).any(|e| e.kind.is_bar_repeat()) {
            continue;
        }
        let mut here: Vec<Repeated> = vec![];
        for e in st.voices.iter().flat_map(|v| &v.events) {
            let EvKind::BarRepeat { bars, .. } = e.kind else { continue };
            // Voices may repeat the same bars.
            if here.iter().any(|r| r.start <= e.time && e.time < r.end) {
                continue;
            }
            match here.last_mut() {
                Some(r) if r.end == e.time && r.bars == bars => r.end = e.end(),
                _ => here.push(Repeated { staff: si, start: e.time, end: e.end(), bars }),
            }
        }
        found.extend(here);
        let voices = st.voices.iter().map(|v| voice(&score, &st, v)).collect();
        score.staves[si] = Arc::new(Staff { voices, ..(*st).clone() });
    }
    (score, found)
}

fn voice(score: &Score, st: &Staff, v: &Voice) -> Voice {
    if !v.events.iter().any(|e| e.kind.is_bar_repeat()) {
        return v.clone();
    }
    let mut events: Vec<Event> = vec![];
    let mut tuplets: Vec<Tuplet> = vec![];
    let mut slurs: Vec<(usize, usize)> = vec![];
    // The first and last of the new events that stand for each old one.
    let mut now: Vec<(usize, usize)> = vec![];
    for e in &v.events {
        let first = events.len();
        let EvKind::BarRepeat { bars, run, .. } = e.kind else {
            events.push(e.clone());
            now.push((first, first));
            continue;
        };
        let source = e.bar.checked_sub((bars * run) as usize).map(|b| &st.bars[b]).filter(|b| b.len == e.dur && b.scale == st.bars[e.bar].scale);
        let from = source.map_or(first, |b| events.partition_point(|x| x.time < b.start));
        let to = source.map_or(first, |b| events.partition_point(|x| x.time < b.end()));
        if from == to {
            events.push(Event { kind: EvKind::MeasureRest, ..e.clone() });
            now.push((first, first));
            continue;
        }
        let shift = e.time - events[from].time;
        let offset = first - from;
        let within = |a: usize, b: usize| a >= from && b < to;
        let copied: Vec<Tuplet> = tuplets.iter().chain(&v.tuplets_in(&now)).filter(|t| within(t.first, t.last)).map(|t| Tuplet { first: t.first + offset, last: t.last + offset, ..t.clone() }).collect();
        tuplets.extend(copied);
        let copied: Vec<(usize, usize)> = slurs.iter().copied().chain(v.slurs_in(&now)).filter(|s| within(s.0, s.1)).map(|s| (s.0 + offset, s.1 + offset)).collect();
        slurs.extend(copied);
        for i in from..to {
            let mut c = events[i].clone();
            c.time = c.time + shift;
            c.measure = measure_index(&score.measures, c.time);
            c.bar = e.bar;
            // The marks are not written again under the sign.
            c.dynamics.clear();
            c.texts.clear();
            c.labels.clear();
            c.lyrics.clear();
            c.drawbars.clear();
            c.stop_jambs.clear();
            (c.chord_symbol, c.pedal, c.harp_pedals, c.levers, c.cue_label) = (None, None, None, None, None);
            if i + 1 == to {
                c.heads.iter_mut().for_each(|h| h.tie = false);
                c.techniques.retain(|t| !t.0.to_next());
            }
            events.push(c);
        }
        now.push((first, events.len() - 1));
    }
    let mut out = Voice { events, ..v.clone() };
    tuplets.extend(v.tuplets_in(&now));
    slurs.extend(v.slurs_in(&now));
    (out.tuplets, out.slurs) = (tuplets, slurs);
    let start = |i: &mut usize| *i = now[*i].0;
    let end = |i: &mut usize| *i = now[*i].1;
    out.hairpins.iter_mut().for_each(|h| {
        start(&mut h.start);
        start(&mut h.end);
    });
    out.lines.iter_mut().for_each(|l| {
        start(&mut l.start);
        end(&mut l.end);
    });
    out.text_lines.iter_mut().for_each(|l| {
        start(&mut l.start);
        end(&mut l.end);
    });
    out.vlines.iter_mut().for_each(|l| start(&mut l.at));
    for l in out.events.iter_mut().flat_map(|e| &mut e.lyrics).flatten() {
        l.extend_until = l.extend_until.map(|i| now[i].1);
    }
    out
}

impl Voice {
    /// The tuplets and slurs whose events are all among the first ones, by
    /// the places those have `now`.
    fn tuplets_in(&self, now: &[(usize, usize)]) -> Vec<Tuplet> {
        self.tuplets.iter().filter(|t| t.last < now.len()).map(|t| Tuplet { first: now[t.first].0, last: now[t.last].1, ..t.clone() }).collect()
    }
    fn slurs_in(&self, now: &[(usize, usize)]) -> Vec<(usize, usize)> {
        self.slurs.iter().filter(|s| s.1 < now.len()).map(|s| (now[s.0].0, now[s.1].1)).collect()
    }
}
