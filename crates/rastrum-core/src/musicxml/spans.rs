//! Numbers for slurs, hairpins and lines. MusicXML tells spans of one kind
//! that overlap apart by a number from 1 to 16, which is free again once a
//! span has ended.

use std::collections::HashMap;

use super::part::PartWriter;
use crate::model::Event;

/// A kind of span; each has numbers of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Slur,
    Hairpin,
    Line,
    TextLine,
    Ottava,
}

#[derive(Debug, Default)]
pub(super) struct Spans(HashMap<(Kind, usize, usize, usize), String>);

/// The written octave signs of a voice: octaves, first and last event.
pub(super) fn ottavas(events: &[Event]) -> Vec<(i8, usize, usize)> {
    let mut out: Vec<(i8, usize, usize)> = vec![];
    for (i, e) in events.iter().enumerate().filter(|(_, e)| e.ottava != 0 && e.ottava_by_hand == Some(true)) {
        match out.last_mut() {
            Some(o) if o.0 == e.ottava && o.2 + 1 == i => o.2 = i,
            _ => out.push((e.ottava, i, i)),
        }
    }
    out
}

impl Spans {
    /// Number the spans of a part. Those with an end on a staff that is not
    /// shown there get no number and are left out.
    pub fn of(w: &PartWriter) -> Spans {
        // Kind and place of each span, and where it starts and ends: the
        // voices of a measure are written one after another, so spans of
        // different voices overlap if their measures do.
        struct Span {
            key: (Kind, usize, usize, usize),
            events: (usize, usize),
            measures: (usize, usize),
        }
        let mut all: Vec<Span> = vec![];
        for (sp, st) in w.staves().enumerate() {
            for (vi, v) in st.voices.iter().enumerate() {
                let mut add = |kind, n, a: usize, b: usize| {
                    let measures = (v.events[a].measure, v.events[b].measure);
                    if w.shown(sp, measures.0) && w.shown(sp, measures.1) {
                        all.push(Span { key: (kind, sp, vi, n), events: (a, b), measures });
                    }
                };
                v.slurs.iter().enumerate().for_each(|(n, s)| add(Kind::Slur, n, s.0, s.1));
                v.hairpins.iter().enumerate().for_each(|(n, h)| add(Kind::Hairpin, n, h.start, h.end));
                v.lines.iter().enumerate().for_each(|(n, l)| add(Kind::Line, n, l.start, l.end));
                v.text_lines.iter().enumerate().for_each(|(n, l)| add(Kind::TextLine, n, l.start, l.end));
                ottavas(&v.events).iter().enumerate().for_each(|(n, o)| add(Kind::Ottava, n, o.1, o.2));
            }
        }
        // Crescendos written out, lines and text lines are dashes and
        // brackets, whose numbers some programs do not keep apart.
        let pool = |k: Kind| match k {
            Kind::Slur => 0,
            Kind::Ottava => 1,
            _ => 2,
        };
        all.sort_by_key(|s| (s.measures.0, s.events.0));
        let mut out: Vec<(usize, &Span)> = vec![];
        for s in &all {
            let overlaps = |o: &Span| {
                if (o.key.1, o.key.2) == (s.key.1, s.key.2) {
                    o.events.0 <= s.events.1 && s.events.0 <= o.events.1
                } else {
                    o.measures.0 <= s.measures.1 && s.measures.0 <= o.measures.1
                }
            };
            let taken = |n: usize| out.iter().any(|(k, o)| *k == n && pool(o.key.0) == pool(s.key.0) && overlaps(o));
            let n = (1..=16).find(|n| !taken(*n)).unwrap_or(16);
            out.push((n, s));
        }
        Spans(out.into_iter().map(|(n, s)| (s.key, n.to_string())).collect())
    }

    /// The number of span `n` of a voice, if it is written.
    pub fn number(&self, kind: Kind, sp: usize, vi: usize, n: usize) -> Option<&str> {
        self.0.get(&(kind, sp, vi, n)).map(String::as_str)
    }
}
