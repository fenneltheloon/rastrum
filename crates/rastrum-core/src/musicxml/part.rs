//! One part: its measures, with everything in them.
//!
//! What a measure holds comes from two places. The notes and rests come from
//! the voices, one after another. Everything else (clefs, dynamics, texts,
//! the ends of lines) is an [`Item`] with a time, collected for the whole
//! part first and written between the notes of a voice.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use super::analysis::Column;
use super::directions::text_of;
use super::note::Follow;
use super::sounds::{self, Sound};
use super::spans::Spans;
use super::xml::Xml;
use super::{Exported, STAFF_TENTHS};
use crate::ast::{BarType, Markup, Placement, SymbolKind};
use crate::instruments::{ClefKind, Family, Instrument, StaffGrouping};
use crate::layout::Notated;
use crate::model::{capo_interval, Bar, Event, EvKind, Mark, Measure, Part, Score, Staff, TimeSig, TimeSymbol, Voice};
use crate::pitch::{Frac, Interval, Key, Mode, STEP_NAMES};
use crate::style::{ChordStaves, Style};
use crate::tweak::{self, Obj, Tweak};

/// Where an item goes among those at the same time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rank {
    /// The end of a line or octave sign, after the note it ends on.
    End,
    Barline,
    Attributes,
    System,
    Harmony,
    Direction,
    /// Right before the note they are under.
    Figures,
}

/// Something written between the notes, at a time.
#[derive(Clone, Debug)]
pub(super) struct Item {
    pub at: Frac,
    pub rank: Rank,
    pub what: What,
}

#[derive(Clone, Debug)]
pub(super) enum What {
    /// Written as it is.
    Xml(String),
    /// Merged with the other attributes at its time.
    Attributes(Attributes),
    /// Written before the note that sounds at its time.
    Figures(Column),
}

/// The children of an `<attributes>`, each kind in its place.
#[derive(Clone, Debug, Default)]
pub(super) struct Attributes {
    pub divisions: String,
    pub keys: String,
    pub times: String,
    pub staves: String,
    pub symbol: String,
    pub clefs: String,
    pub details: String,
    pub transposes: String,
    pub for_parts: String,
    pub styles: String,
}

impl Attributes {
    fn add(&mut self, o: &Attributes) {
        let mine = [&mut self.divisions, &mut self.keys, &mut self.times, &mut self.staves, &mut self.symbol, &mut self.clefs, &mut self.details, &mut self.transposes, &mut self.for_parts, &mut self.styles];
        let theirs = [&o.divisions, &o.keys, &o.times, &o.staves, &o.symbol, &o.clefs, &o.details, &o.transposes, &o.for_parts, &o.styles];
        for (a, b) in mine.into_iter().zip(theirs) {
            a.push_str(b);
        }
    }

    fn write(&self, x: &mut Xml) {
        // An element holds either transpositions or those of the parts.
        let both = !self.transposes.is_empty() && !self.for_parts.is_empty();
        x.open("attributes", &[]);
        for s in [&self.divisions, &self.keys, &self.times, &self.staves, &self.symbol, &self.clefs, &self.details, &self.transposes] {
            x.raw(s);
        }
        if both {
            x.close();
            x.open("attributes", &[]);
        }
        x.raw(&self.for_parts);
        x.raw(&self.styles);
        x.close();
    }
}

/// The written time of a part from its score time: the two differ where
/// polymeter stretches the part's bars to fit the top part's.
struct Warp(Vec<(Frac, Frac, Frac)>);

impl Warp {
    fn new(bars: &[Bar]) -> Warp {
        let mut out: Vec<(Frac, Frac, Frac)> = vec![];
        let mut written = Frac::ZERO;
        let mut stretch = |from: Frac, to: Frac, scale: Frac| {
            if to > from {
                out.push((from, written, scale));
                written = written + (to - from) / scale;
            }
        };
        for b in bars {
            let mut t = b.start;
            for &(at, len) in &b.stops {
                stretch(t, at, b.scale);
                stretch(at, at + len, Frac::int(1));
                t = at + len;
            }
            stretch(t, b.end(), b.scale);
        }
        Warp(out)
    }

    fn at(&self, t: Frac) -> Frac {
        let i = self.0.partition_point(|s| s.0 <= t).saturating_sub(1);
        self.0.get(i).map_or(t, |&(from, written, scale)| written + (t - from) / scale)
    }
}

/// An instrument a player has: a MusicXML `<score-instrument>`.
#[derive(Clone, Debug)]
pub(super) struct Played {
    pub id: String,
    pub name: String,
    pub short: String,
    pub sound: Option<Sound>,
    /// MIDI channel, from 1.
    pub channel: u8,
    instrument: &'static str,
    drum: Option<&'static str>,
}

/// Everything needed to write one part.
pub(super) struct PartWriter<'a> {
    pub score: &'a Score,
    pub style: &'a Style,
    pub nt: &'a Notated,
    pub ex: &'a Exported<'a>,
    pub pi: usize,
    pub part: &'a Part,
    /// The number of voices a staff may have before voice numbers run on.
    per_staff: usize,
    /// Per staff, the number of its first voice, if they run on.
    first_voice: Vec<usize>,
    warp: Warp,
    /// Divisions of a quarter note.
    div: i64,
    pub played: Vec<Played>,
    pub(super) items: HashMap<(usize, usize, usize), Vec<Item>>,
    pub(super) spans: Spans,
    pub(super) follow: Vec<Vec<Follow>>,
}

fn lcm(a: i64, b: i64) -> i64 {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    (a / x.max(1)).saturating_mul(b)
}

/// `above` or `below`.
pub(super) fn side(above: bool) -> &'static str {
    if above { "above" } else { "below" }
}

/// The text of a mark in music.
pub(super) fn plain(m: &Markup) -> String {
    super::text::plain(&m.text, m.markup)
}

impl<'a> PartWriter<'a> {
    pub fn new(ex: &'a Exported<'a>, pi: usize, next_channel: &mut u8) -> PartWriter<'a> {
        let (score, style, nt) = (ex.score, ex.style, &ex.notated);
        let part = &score.parts[pi];
        let staves = &score.staves[part.staves.clone()];
        let most = staves.iter().map(|s| s.voices.len()).max().unwrap_or(1).max(1);
        let first_voice = staves.iter().scan(1, |n, s| {
            let first = *n;
            *n += s.voices.len().max(1);
            Some(first)
        });
        let warp = Warp::new(staves.first().map_or(&[], |s| &s.bars));
        let mut w = PartWriter {
            score,
            style,
            nt,
            ex,
            pi,
            part,
            per_staff: if most <= 4 { 4 } else { 0 },
            first_voice: first_voice.collect(),
            warp,
            div: 1,
            played: vec![],
            items: HashMap::new(),
            spans: Spans::default(),
            follow: vec![],
        };
        w.div = w.divisions();
        w.played = w.instruments(next_channel);
        w.spans = Spans::of(&w);
        w.follow = staves.iter().map(|s| s.voices.iter().map(Follow::of).collect()).collect();
        w.collect_attributes();
        w.collect_marks();
        w.collect_directions();
        w
    }

    // ── time ─────────────────────────────────────────────────────────────

    /// Divisions of a quarter note that make every time and duration in the
    /// part a whole number.
    fn divisions(&self) -> i64 {
        let mut div = 1;
        let mut add = |t: Frac| div = lcm(div, (self.warp.at(t) * Frac::int(4)).d);
        for st in self.staves() {
            for e in st.voices.iter().flat_map(|v| &v.events) {
                add(e.time);
                add(e.end());
            }
            for b in &st.bars {
                add(b.start);
                add(b.end());
                b.stops.iter().for_each(|s| add(s.0));
            }
            st.inner_keys.iter().for_each(|k| add(k.0));
            st.inner_bars.iter().for_each(|b| add(b.0));
            st.clefs.iter().for_each(|c| add(c.0));
            st.octave_lines.iter().for_each(|o| {
                add(o.0);
                add(o.1);
            });
            if let Some(f) = self.part.frets_on(st.place.as_ref()) {
                f.tunings.iter().for_each(|t| add(t.0));
                f.capos.iter().for_each(|t| add(t.0));
            }
            self.part.bowed_tunings().for_each(|t| add(t.0));
        }
        self.part.changes.iter().for_each(|c| add(c.time));
        self.score.measures.iter().for_each(|m| add(m.start));
        self.score.marks.iter().for_each(|m| add(m.0));
        self.score.chords.iter().for_each(|c| add(c.0));
        div
    }

    /// The written time at score time `t`.
    pub(super) fn warp_at(&self, t: Frac) -> Frac {
        self.warp.at(t)
    }

    /// A written length in divisions.
    pub(super) fn ticks(&self, written: Frac) -> i64 {
        let n = written * Frac::int(4 * self.div);
        n.n / n.d
    }

    /// The written length of `e`.
    pub(super) fn length(&self, e: &Event) -> Frac {
        self.warp.at(e.end()) - self.warp.at(e.time)
    }

    pub(super) fn staves(&self) -> impl Iterator<Item = &'a Staff> + 'a {
        self.score.staves[self.part.staves.clone()].iter().map(|s| &**s)
    }

    pub(super) fn staff(&self, sp: usize) -> &'a Staff {
        &self.score.staves[self.part.staves.start + sp]
    }

    /// The staff's number for `<staff>`, if the part has several.
    pub(super) fn staff_no(&self, sp: usize) -> Option<String> {
        (self.part.staves.len() > 1).then(|| (sp + 1).to_string())
    }

    pub(super) fn voice_no(&self, sp: usize, vi: usize) -> usize {
        if self.per_staff > 0 { sp * self.per_staff + vi + 1 } else { self.first_voice[sp] + vi }
    }

    /// Whether the staff is shown in a measure.
    pub(super) fn shown(&self, sp: usize, mi: usize) -> bool {
        self.score.shown(self.part, self.staff(sp), mi)
    }

    /// The staff is a tab staff under a notation staff with the same music,
    /// which has the marks.
    pub(super) fn linked_tab(&self, st: &Staff) -> bool {
        st.tab.as_ref().is_some_and(|t| !t.alone)
    }

    /// The interval that takes sounding pitch to written pitch at `t`, by the
    /// instrument, the capo and the spelling of the key.
    pub(super) fn to_written(&self, st: &Staff, t: Frac) -> Interval {
        let place = st.place.as_ref();
        let capo = match self.part.frets_on(place) {
            Some(f) if self.style.capo.notation == "transposed" => capo_interval(f.capo_at(t)),
            _ => Interval::UNISON,
        };
        let inst = self.part.instrument_on(place, t);
        let bar = st.bars.get(st.bar_at(t)).map_or(Frac::ZERO, |b| b.start);
        if std::ptr::eq(inst, self.part.instrument_on(place, bar)) {
            st.chord_transposition_at(t).add(capo.neg())
        } else {
            self.part.transposition(inst, t, self.score.concert).add(capo).neg()
        }
    }

    // ── instruments ──────────────────────────────────────────────────────

    fn instruments(&self, next_channel: &mut u8) -> Vec<Played> {
        let mut out: Vec<Played> = vec![];
        let mut add = |inst: &'static Instrument, drum: Option<&'static str>, name: Option<(&str, &str)>| {
            if out.iter().any(|p| p.instrument == inst.id && p.drum == drum) {
                return;
            }
            let own = drum.and_then(|d| sounds::drum(inst, d));
            let sound = own.as_ref().map(|o| o.1).or_else(|| sounds::of(inst));
            let (name, short) = match own {
                Some((n, _)) => (n, String::new()),
                None => name.filter(|n| !n.0.is_empty()).map_or((inst.name.into(), inst.short.into()), |n| (n.0.into(), n.1.into())),
            };
            let channel = if sound.is_some_and(|s| s.key.is_some()) {
                10
            } else {
                let c = *next_channel;
                *next_channel = match c {
                    9 => 11,
                    16 => 1,
                    c => c + 1,
                };
                c
            };
            out.push(Played { id: format!("P{}-I{}", self.pi + 1, out.len() + 1), name, short, sound, channel, instrument: inst.id, drum });
        };
        let mut used: Vec<(&'static str, Option<&'static str>)> = vec![];
        for st in self.staves() {
            for e in st.voices.iter().filter(|v| !v.cue).flat_map(|v| &v.events) {
                let inst = self.part.instrument_on(st.place.as_ref(), e.time);
                for h in e.heads.iter().chain(e.graces.iter().flat_map(|g| &g.heads)).filter(|_| inst.percussion) {
                    if !used.contains(&(inst.id, h.drum)) {
                        used.push((inst.id, h.drum));
                    }
                }
            }
        }
        let first = std::iter::once((self.part.instrument, self.part.name.as_str(), self.part.short.as_str()));
        for (inst, name, short) in first.chain(self.part.changes.iter().map(|c| (c.instrument, c.label.as_str(), c.label_short.as_str()))) {
            let mut drums: Vec<_> = used.iter().filter(|u| u.0 == inst.id).map(|u| u.1).collect();
            drums.sort_by_key(|d| crate::instruments::DRUMS.iter().chain(crate::instruments::HAND_DRUMS).position(|x| Some(x.names[0]) == *d));
            if drums.is_empty() {
                drums.push(None);
            }
            drums.into_iter().for_each(|d| add(inst, d, Some((name, short))));
        }
        out
    }

    /// The `<score-instrument>` that plays a note, if the part has several.
    pub(super) fn played_by(&self, st: &Staff, t: Frac, drum: Option<&str>) -> Option<&str> {
        if self.played.len() < 2 {
            return None;
        }
        let inst = self.part.instrument_on(st.place.as_ref(), t);
        let of = |d: Option<&str>| self.played.iter().find(|p| p.instrument == inst.id && p.drum == d);
        of(drum).or_else(|| of(None)).or_else(|| self.played.iter().find(|p| p.instrument == inst.id)).map(|p| p.id.as_str())
    }

    // ── items ────────────────────────────────────────────────────────────

    /// Add an item to voice `vi` of staff `sp`, in the measure at score time
    /// `t` (for ends, the measure that ends there).
    pub(super) fn item(&mut self, sp: usize, vi: usize, t: Frac, rank: Rank, what: What) {
        let mut mi = self.score.measure_at(t);
        if rank == Rank::End && mi > 0 && self.score.measures[mi].start == t {
            mi -= 1;
        }
        let at = self.warp.at(t);
        self.items.entry((mi, sp, vi)).or_default().push(Item { at, rank, what });
    }

    fn attributes(&mut self, sp: usize, t: Frac, a: Attributes) {
        // At the start of a measure, all staves' attributes go together.
        let sp = if self.score.measures[self.score.measure_at(t)].start == t { 0 } else { sp };
        self.item(sp, 0, t, Rank::Attributes, What::Attributes(a));
    }

    fn collect_attributes(&mut self) {
        let n = self.part.staves.len();
        let first = self.staff(0);
        let mut start = Attributes::default();
        let mut x = Xml::at(4);
        x.number("divisions", self.div);
        start.divisions = x.text;
        if n > 1 {
            let mut x = Xml::at(4);
            x.number("staves", n as i64);
            start.staves = x.text;
            let mut x = Xml::at(4);
            // A symbol that leaves staves out, as an organ's leaves its pedal
            // staff, also parts their barlines.
            let organ = &self.nt.organ_braces[self.pi];
            let whole = [(0, n - 1)];
            for (a, b) in if organ.is_empty() { &whole[..] } else { organ } {
                x.leaf("part-symbol", &[("top-staff", &(a + 1).to_string()), ("bottom-staff", &(b + 1).to_string())], if self.part.grouping == StaffGrouping::Brace { "brace" } else { "bracket" });
            }
            start.symbol = x.text;
        }
        self.attributes(0, Frac::ZERO, start);

        // Meters.
        let mut prev: Option<&TimeSig> = None;
        for b in &first.bars {
            if b.show_time || prev != Some(&b.time) {
                self.attributes(0, b.start, Attributes { times: time(&b.time, b.show_time), ..Default::default() });
            }
            prev = Some(&b.time);
        }

        // Keys: one for the part, or one for each staff where they differ.
        let mut times: Vec<Frac> = first.bars.iter().map(|b| b.start).collect();
        times.extend(self.staves().flat_map(|s| s.inner_keys.iter().map(|k| k.0)));
        times.sort();
        times.dedup();
        let mut prev: Vec<Key> = vec![];
        for t in times {
            let mut keys: Vec<Key> = self.staves().map(|s| s.key_at(t)).collect();
            // A tab staff shows no key: its notes are in the one above.
            for k in 1..n {
                if self.staff(k).tab.is_some() {
                    keys[k] = keys[k - 1];
                }
            }
            let sign = |k: &Key| (k.fifths(), k.mode);
            if keys.iter().map(sign).eq(prev.iter().map(sign)) {
                continue;
            }
            let mut x = Xml::at(4);
            let same = keys.iter().all(|k| sign(k) == sign(&keys[0]));
            for (i, k) in keys.iter().enumerate().take(if same { 1 } else { n }) {
                key(&mut x, k, prev.get(i), (!same).then_some(i + 1));
            }
            self.attributes(0, t, Attributes { keys: x.text, ..Default::default() });
            prev = keys;
        }

        for sp in 0..n {
            self.collect_staff(sp);
        }

        // Barlines inside bars, and changes of instrument.
        for &(t, kind) in &first.inner_bars {
            if self.score.measures[self.score.measure_at(t)].start != t {
                let mut x = Xml::at(3);
                barline(&mut x, "middle", bar_style(kind), None, None);
                self.item(0, 0, t, Rank::Barline, What::Xml(x.text));
            }
        }
        // Where parts have meters of their own, a measure lasts until all of
        // their barlines meet; the bars of this part inside it.
        for b in first.bars.windows(2) {
            let t = b[1].start;
            if self.score.measures[self.score.measure_at(t)].start < t && !first.inner_bars.iter().any(|i| i.0 == t) {
                let mut x = Xml::at(3);
                barline(&mut x, "middle", Some(bar_style(b[0].bar_end).unwrap_or("regular")), None, None);
                self.item(0, 0, t, Rank::Barline, What::Xml(x.text));
            }
        }
        if self.style.barlines.double_before_mid_bar_key_change {
            for &(t, ..) in &first.inner_keys {
                if !first.inner_bars.iter().any(|b| b.0 == t) {
                    let mut x = Xml::at(3);
                    barline(&mut x, "middle", Some("light-light"), None, None);
                    self.item(0, 0, t, Rank::Barline, What::Xml(x.text));
                }
            }
        }
        for c in &self.part.changes {
            let Some(p) = self.played.iter().find(|p| p.instrument == c.instrument.id) else { continue };
            let mut x = Xml::at(3);
            x.open("sound", &[]);
            x.open("instrument-change", &[("id", &p.id)]);
            if let Some(s) = p.sound {
                x.leaf("instrument-sound", &[], s.id);
            }
            x.close();
            x.close();
            self.item(0, 0, c.time, Rank::System, What::Xml(x.text));
        }
    }

    /// The clefs, transpositions, tunings and capos of a staff, and where it
    /// is shown.
    fn collect_staff(&mut self, sp: usize) {
        let st = self.staff(sp);
        let number = self.staff_no(sp);
        let number: Vec<(&str, &str)> = number.iter().map(|n| ("number", n.as_str())).collect();
        let mut prev = None;
        for &(t, kind) in &st.clefs {
            if prev == Some(kind) {
                continue;
            }
            prev = Some(kind);
            let mut attrs = number.clone();
            if !t.is_zero() && st.clefs_after.contains(&t) {
                attrs.push(("after-barline", "yes"));
            }
            let mut x = Xml::at(4);
            clef(&mut x, if st.tab.is_some() { ClefKind::Tab } else { kind }, &attrs);
            self.attributes(sp, t, Attributes { clefs: x.text, ..Default::default() });
        }

        // Transpositions: at bars, and where the key, the capo or the
        // instrument changes inside them.
        let mut times: Vec<Frac> = st.chord_transposition.iter().map(|c| c.0).chain(self.part.changes.iter().map(|c| c.time)).collect();
        times.sort();
        times.dedup();
        let mut prev = Interval::UNISON;
        let mut in_part = Interval::UNISON;
        for t in times {
            let iv = self.to_written(st, t).neg();
            if iv != prev && !st.percussion {
                let mut x = Xml::at(4);
                x.open("transpose", &number);
                transposition(&mut x, iv);
                x.close();
                self.attributes(sp, t, Attributes { transposes: x.text, ..Default::default() });
                prev = iv;
            }
            // In a score at concert pitch: how the part of its own reads.
            let own = self.part.transposition(self.part.instrument_on(st.place.as_ref(), t), t, false);
            let own = if self.score.concert && own.octaves().is_none() { own } else { Interval::UNISON };
            if own != in_part && !st.percussion {
                let mut x = Xml::at(4);
                x.open("for-part", &number);
                x.open("part-transpose", &[]);
                transposition(&mut x, own);
                x.close();
                x.close();
                self.attributes(sp, t, Attributes { for_parts: x.text, ..Default::default() });
                in_part = own;
            }
        }

        // Lines, strings, and where the staff is there.
        let frets = self.part.frets_on(st.place.as_ref());
        let mut times: Vec<Frac> = frets.iter().flat_map(|f| f.tunings.iter().map(|t| t.0).chain(f.capos.iter().map(|c| c.0))).collect();
        times.extend(self.score.measures.iter().map(|m| m.start));
        times.push(Frac::ZERO);
        times.sort();
        times.dedup();
        let mut prev = (None, 0, true);
        for t in times {
            // The strings are the lines of a tab staff; programs take a staff
            // with a tuning for one.
            let tuning = frets.filter(|_| st.tab.is_some()).and_then(|f| f.tuning_at(t));
            let now = (tuning, frets.map_or(0, |f| f.capo_at(t)), self.shown(sp, self.score.measure_at(t)));
            let start = t.is_zero();
            let mut x = Xml::at(5);
            if start {
                if st.ossia.is_some() {
                    x.leaf("staff-type", &[], "ossia");
                }
                let lines = st.tab.as_ref().map_or(st.lines, |t| t.strings);
                if lines != 5 || st.tab.is_some() {
                    x.number("staff-lines", lines as i64);
                }
            }
            if let Some(tuning) = now.0.as_ref().filter(|_| now.0 != prev.0) {
                let n = tuning.strings.len();
                for (i, s) in tuning.strings.iter().enumerate().rev() {
                    x.open("staff-tuning", &[("line", &(n - i).to_string())]);
                    x.leaf("tuning-step", &[], &STEP_NAMES[s.open.step as usize].to_string());
                    if s.open.alter != 0 {
                        x.number("tuning-alter", s.open.alter as i64);
                    }
                    x.number("tuning-octave", s.open.octave as i64);
                    x.close();
                }
            }
            if now.1 != prev.1 {
                x.number("capo", now.1 as i64);
            }
            if let Some(o) = st.ossia.as_ref().filter(|_| start) {
                x.leaf("staff-size", &[], &decimal(o.scale * 100.0));
            }
            let body = x.text;
            if !body.is_empty() || now.2 != prev.2 {
                let mut attrs = number.clone();
                if now.2 != prev.2 {
                    attrs.push(("print-object", if now.2 { "yes" } else { "no" }));
                }
                let mut x = Xml::at(4);
                if body.is_empty() {
                    x.empty("staff-details", &attrs);
                } else {
                    x.open("staff-details", &attrs);
                    x.raw(&body);
                    x.close();
                }
                self.attributes(sp, t, Attributes { details: x.text, ..Default::default() });
            }
            prev = now;
        }

        for r in self.ex.repeated.iter().filter(|r| r.staff == self.part.staves.start + sp) {
            let mut x = Xml::at(4);
            x.open("measure-style", &number);
            x.leaf("measure-repeat", &[("type", "start"), ("slashes", &r.bars.to_string())], &r.bars.to_string());
            x.close();
            self.attributes(sp, r.start, Attributes { styles: x.text, ..Default::default() });
            // It stops at the measure after the last one.
            if self.score.measures.last().is_some_and(|m| r.end < m.start + m.len) {
                let mut x = Xml::at(4);
                x.open("measure-style", &number);
                x.empty("measure-repeat", &[("type", "stop")]);
                x.close();
                self.attributes(sp, r.end, Attributes { styles: x.text, ..Default::default() });
            }
        }
    }

    /// Tempo and rehearsal marks and system text, and the chord symbols over
    /// the whole system.
    fn collect_marks(&mut self) {
        let last = self.ex.parts.last() == Some(&self.pi);
        let top = self.ex.parts.first() == Some(&self.pi);
        let mut marks: Vec<&(Frac, Mark)> = self.score.marks.iter().collect();
        marks.sort_by_key(|(t, m)| (*t, !matches!(m, Mark::Rehearsal(..))));
        for (t, mark) in marks {
            let below = matches!(mark, Mark::Text(m) if m.placement == Placement::Below);
            if !(if below { last } else { top }) {
                continue;
            }
            let obj = match mark {
                Mark::Tempo(_) => Some(Obj::Tempo),
                Mark::Rehearsal(..) => Some(Obj::Rehearsal),
                Mark::Segno => Some(Obj::Segno),
                Mark::Coda => Some(Obj::Coda),
                Mark::Text(_) => None,
            };
            if obj.and_then(|o| tweak::at(&self.score.tweaks, *t, o)).is_some_and(|t| t.hide) {
                continue;
            }
            let sp = if below { self.part.staves.len() - 1 } else { 0 };
            if let Some(xml) = self.mark(sp, mark, below) {
                let rank = if matches!(mark, Mark::Text(m) if m.bar.is_some_and(|b| !b.start)) { Rank::End } else { Rank::System };
                self.item(sp, 0, *t, rank, What::Xml(xml));
            }
        }
        for sp in 0..self.part.staves.len() {
            for kind in SymbolKind::ALL.into_iter().filter(|k| self.nt.symbol_staves[*k as usize][self.part.staves.start + sp]) {
                let of_kind = self.score.chords.iter().zip(&self.score.chord_kinds).filter(|(_, k)| **k == kind).map(|(c, _)| c);
                let hidden = |t: Frac| tweak::at(&self.score.tweaks, t, Obj::Symbol(kind)).is_some_and(|t| t.hide);
                let line: Vec<(Frac, &str, bool)> = of_kind.map(|(t, text)| (*t, text.as_str(), !hidden(*t))).collect();
                if kind == SymbolKind::Chords {
                    let st = self.staff(sp);
                    for (t, text, _) in line.into_iter().filter(|l| l.2) {
                        self.harmony(sp, 0, t, text, st.chord_transposition_at(t), true);
                    }
                } else {
                    let above = self.style.symbol_staves(kind, self.ex.opts.is_part_score()) == ChordStaves::Top;
                    self.analysis((sp, 0), kind, &line, above);
                }
            }
        }
    }

    pub(super) fn harmony(&mut self, sp: usize, vi: usize, t: Frac, text: &str, iv: Interval, above: bool) {
        let mut x = Xml::at(3);
        let text = crate::chord_symbols::transpose(text, iv, &self.style.chords);
        super::harmony::harmony(&mut x, &text, above, self.staff_no(sp).as_deref());
        self.item(sp, vi, t, Rank::Harmony, What::Xml(x.text));
    }

    // ── writing ──────────────────────────────────────────────────────────

    /// Bars that a multi-bar rest stands for, by its first measure: in part
    /// scores and scores of one part, as `rests.multi-rests` says.
    fn multi_rests(&self) -> BTreeMap<usize, usize> {
        let mut out = BTreeMap::new();
        let on = match self.style.rests.multi_rests.as_str() {
            "on" => true,
            "off" => false,
            _ => self.ex.opts.is_part_score() || self.score.parts.len() == 1,
        };
        if !on || self.score.parts.len() != 1 {
            return out;
        }
        let ms = &self.score.measures;
        let mut resting = vec![true; ms.len()];
        for e in self.staves().flat_map(|s| &s.voices).flat_map(|v| &v.events) {
            if !matches!(e.kind, EvKind::MeasureRest | EvKind::Skip) || !e.arts.is_empty() {
                resting[e.measure] = false;
            }
        }
        for m in ms.iter().zip(&mut resting).filter(|(m, _)| m.pickup || m.split_start || m.split_end || m.free) {
            *m.1 = false;
        }
        let marked = |mi: usize| self.items.keys().any(|k| k.0 == mi);
        let mut mi = 0;
        while mi < ms.len() {
            let mut end = mi;
            while resting[mi] && end + 1 < ms.len() && resting[end + 1] && !marked(end + 1) && ms[end].bar_end == BarType::Single && !ms[end].break_after && !ms[end + 1].repeat_start && ms[end + 1].volta.is_none() {
                end += 1;
            }
            if end > mi {
                out.insert(mi, end + 1 - mi);
            }
            mi = end + 1;
        }
        out
    }

    pub fn write(mut self, x: &mut Xml) {
        for (mi, n) in self.multi_rests() {
            let mut s = Xml::at(4);
            s.open("measure-style", &[]);
            let symbols = self.staves().any(|st| crate::layout::old_style_rest(&self.style.rests, n as u32, st));
            let attrs: &[(&str, &str)] = if symbols { &[("use-symbols", "yes")] } else { &[] };
            s.leaf("multiple-rest", attrs, &n.to_string());
            s.close();
            self.attributes(0, self.score.measures[mi].start, Attributes { styles: s.text, ..Default::default() });
        }
        x.open("part", &[("id", &format!("P{}", self.pi + 1))]);
        for mi in 0..self.score.measures.len() {
            self.measure(x, mi);
        }
        x.close();
    }

    fn measure(&mut self, x: &mut Xml, mi: usize) {
        let m = &self.score.measures[mi];
        let implicit = m.split_start || m.pickup;
        // The rest of a divided bar, and a pickup after the start, have the
        // number of a bar that is there already.
        let number = if m.split_start || m.pickup && mi > 0 { format!("X{}", self.ex.uncounted(mi)) } else { m.number.to_string() };
        let mut attrs = vec![("number", number.as_str())];
        if implicit {
            attrs.push(("implicit", "yes"));
        }
        x.open("measure", &attrs);
        self.print(x, mi);
        let before = mi.checked_sub(1).map(|i| &self.score.measures[i]);
        let volta = self.volta_label(mi);
        let repeat = m.repeat_start || before.is_some_and(|b| b.bar_end == BarType::RepeatStart);
        if repeat || volta.is_some() {
            barline(x, "left", repeat.then_some("heavy-light"), volta.as_deref().map(|v| (v, "start")), repeat.then_some("forward"));
        }

        let mut out = Emitter { x, at: self.warp.at(m.start), from: self.warp.at(m.start) };
        for sp in 0..self.part.staves.len() {
            let st = self.staff(sp);
            // What a voice of only spacers holds (chord symbols, dynamics)
            // goes between the notes of the first voice that has some:
            // programs give a symbol to the note after it.
            let spacers = |v: &Voice| v.events.iter().filter(|e| e.measure == mi).all(|e| e.kind == EvKind::Skip);
            let main = st.voices.iter().position(|v| !spacers(v)).unwrap_or(0);
            for vi in (0..st.voices.len()).filter(|&vi| vi != main && spacers(&st.voices[vi])) {
                if let Some(items) = self.items.remove(&(mi, sp, vi)) {
                    self.items.entry((mi, sp, main)).or_default().extend(items);
                }
            }
            for vi in 0..st.voices.len().max(1) {
                let mut items = self.items.remove(&(mi, sp, vi)).unwrap_or_default();
                self.settle_figures(mi, sp, vi, &mut items);
                items.sort_by_key(|i| (i.at, i.rank));
                self.voice(&mut out, mi, sp, vi, items);
            }
        }
        out.go(self, self.warp.at(m.start + m.len));
        self.barline_after(x, mi);
        x.close();
    }

    /// One voice of a measure: its notes, with the items between them.
    fn voice(&self, out: &mut Emitter, mi: usize, sp: usize, vi: usize, items: Vec<Item>) {
        let mut items = items.into_iter().peekable();
        if self.shown(sp, mi) {
            if let Some(v) = self.staff(sp).voices.get(vi) {
                let from = v.events.partition_point(|e| e.measure < mi);
                for (ei, e) in v.events.iter().enumerate().skip(from).take_while(|(_, e)| e.measure == mi) {
                    let t = self.warp.at(e.time);
                    self.items_until(out, &mut items, |i| i.at <= t);
                    // Slashes are on the notation staff: on the strings under
                    // it they would be notes without a fret.
                    if e.kind == EvKind::Skip || e.kind == EvKind::Slash && self.linked_tab(self.staff(sp)) {
                        continue;
                    }
                    out.go(self, t);
                    self.event(out.x, sp, vi, ei);
                    out.at = out.at + self.length(e);
                }
            }
        }
        self.items_until(out, &mut items, |_| true);
    }

    fn items_until(&self, out: &mut Emitter, items: &mut std::iter::Peekable<std::vec::IntoIter<Item>>, when: impl Fn(&Item) -> bool) {
        while let Some(i) = items.next_if(&when) {
            out.go(self, i.at);
            match i.what {
                What::Xml(s) => out.x.raw(&s),
                What::Figures(c) => c.write(out.x, None),
                What::Attributes(mut a) => {
                    while let Some(next) = items.next_if(|n| n.at == i.at && n.rank == Rank::Attributes) {
                        if let What::Attributes(b) = next.what {
                            a.add(&b);
                        }
                    }
                    a.write(out.x);
                }
            }
        }
    }

    /// Breaks written in the music, and how bars are numbered.
    fn print(&self, x: &mut Xml, mi: usize) {
        let new_system = mi > 0 && self.score.measures[mi - 1].break_after;
        if mi > 0 && !new_system {
            return;
        }
        let attrs: &[(&str, &str)] = if new_system { &[("new-system", "yes")] } else { &[] };
        if mi > 0 {
            x.empty("print", attrs);
            return;
        }
        x.open("print", attrs);
        let numbers = match self.style.bar_numbers.show.as_str() {
            "none" => "none",
            "all" => "measure",
            _ => "system",
        };
        x.leaf("measure-numbering", &[], numbers);
        x.close();
    }

    fn barline_after(&self, x: &mut Xml, mi: usize) {
        let ms = &self.score.measures;
        let m = &ms[mi];
        let mut kind = m.bar_end;
        if kind == BarType::Single {
            // A dashed barline of this part's own.
            let end = m.start + m.len;
            kind = self.staff(0).bars.iter().find(|b| b.end() == end).map_or(kind, |b| b.bar_end);
        }
        let next = ms.get(mi + 1);
        if kind == BarType::Single && self.style.barlines.double_before_key_change && next.is_some_and(|n| n.key_change) {
            kind = BarType::Double;
        }
        if kind == BarType::Single && self.style.free_meter.double_barlines && next.is_some_and(|n| n.time.is_free() != m.time.is_free()) {
            kind = BarType::Double;
        }
        if tweak::at(&self.score.tweaks, m.start + m.len, Obj::Barline).is_some_and(|t| t.hide) {
            kind = BarType::Invisible;
        }
        let ending = self.ending_after(mi);
        // Where a repeat starts, its own sign is the barline.
        let style = bar_style(kind).filter(|_| kind != BarType::RepeatStart);
        if style.is_some() || ending.is_some() {
            let repeat = matches!(kind, BarType::RepeatEnd | BarType::RepeatBoth).then_some("backward");
            barline(x, "right", style, ending.as_ref().map(|(l, how)| (l.as_str(), *how)), repeat);
        }
    }

    /// What the ending that starts at a measure says: its label, and its texts.
    fn volta_label(&self, mi: usize) -> Option<String> {
        let m = &self.score.measures[mi];
        let own = tweak::at(&self.score.tweaks, m.start, Obj::Volta);
        let label = m.volta.clone().filter(|_| !own.is_some_and(|t| t.hide))?;
        let Some(t) = tweak::texts(own) else { return Some(label) };
        let inner = t.before.iter().map(text_of).chain([label]).chain(t.along.iter().map(|a| &a.1).chain(&t.after).map(text_of));
        Some(inner.filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" "))
    }

    /// The ending that stops after a measure: its label, and whether its
    /// bracket is closed.
    fn ending_after(&self, mi: usize) -> Option<(String, &'static str)> {
        let ms: &[Measure] = &self.score.measures;
        let start = (0..=mi).rev().find(|&i| ms[i].volta.is_some())?;
        let label = self.volta_label(start)?;
        let stops = |i: usize| matches!(ms[i].bar_end, BarType::RepeatEnd | BarType::RepeatBoth | BarType::Final | BarType::Double) || i + 1 == ms.len() || ms[i + 1].volta.is_some();
        if (start..mi).any(stops) || !stops(mi) {
            return None;
        }
        let closed = matches!(ms[mi].bar_end, BarType::RepeatEnd | BarType::RepeatBoth);
        Some((label, if closed { "stop" } else { "discontinue" }))
    }

    /// Whether the dynamics of a staff go above it.
    pub(super) fn dynamics_above(&self, st: &Staff, v: &Voice, e: &Event) -> bool {
        use crate::ast::DynPlace;
        match v.dyn_line {
            Some(DynPlace::Above) => true,
            Some(DynPlace::Below | DynPlace::Between) => false,
            _ => e.dyn_above.unwrap_or((self.part.family == Family::Voice || st.verses > 0) && self.style.dynamics.vocal_above),
        }
    }
}

/// Where in a measure the writing is.
struct Emitter<'x> {
    x: &'x mut Xml,
    /// Written time.
    at: Frac,
    from: Frac,
}

impl Emitter<'_> {
    fn go(&mut self, w: &PartWriter, to: Frac) {
        let to = to.max(self.from);
        if to == self.at {
            return;
        }
        let (name, by) = if to < self.at { ("backup", self.at - to) } else { ("forward", to - self.at) };
        self.x.open(name, &[]);
        self.x.number("duration", w.ticks(by));
        self.x.close();
        self.at = to;
    }
}

/// A number as XML writes it: `1.5`, `2`.
pub(super) fn decimal(n: f64) -> String {
    let mut s = String::new();
    let _ = write!(s, "{n:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn transposition(x: &mut Xml, iv: Interval) {
    // Whole octaves apart, toward zero: a major ninth down is an octave and
    // a major second.
    let octaves = iv.steps / 7;
    x.number("diatonic", (iv.steps - 7 * octaves) as i64);
    x.number("chromatic", (iv.semis - 12 * octaves) as i64);
    if octaves != 0 {
        x.number("octave-change", octaves as i64);
    }
}

fn time(sig: &TimeSig, shown: bool) -> String {
    let mut x = Xml::at(4);
    let mut attrs = vec![];
    match sig.symbol {
        Some(TimeSymbol::Common) => attrs.push(("symbol", "common")),
        Some(TimeSymbol::Cut) => attrs.push(("symbol", "cut")),
        _ => {}
    }
    if !shown || sig.symbol == Some(TimeSymbol::Free) {
        attrs.push(("print-object", "no"));
    }
    x.open("time", &attrs);
    if sig.is_free() {
        x.leaf("senza-misura", &[], if sig.symbol == Some(TimeSymbol::X) { "X" } else { "" });
    } else {
        let beats = if sig.groups.is_empty() { sig.num.to_string() } else { sig.groups.iter().map(|g| g.to_string()).collect::<Vec<_>>().join("+") };
        x.leaf("beats", &[], &beats);
        x.number("beat-type", sig.den as i64);
    }
    x.close();
    x.text
}

fn key(x: &mut Xml, k: &Key, before: Option<&Key>, number: Option<usize>) {
    let number = number.map(|n| n.to_string());
    let attrs: Vec<(&str, &str)> = number.iter().map(|n| ("number", n.as_str())).collect();
    x.open("key", &attrs);
    if let Some(b) = before.filter(|b| b.shows_cancellation(*k)) {
        x.number("cancel", b.fifths() as i64);
    }
    x.number("fifths", k.fifths() as i64);
    let mode = match k.mode {
        Mode::Major => "major",
        Mode::Minor => "minor",
        Mode::Dorian => "dorian",
        Mode::Phrygian => "phrygian",
        Mode::Lydian => "lydian",
        Mode::Mixolydian => "mixolydian",
        Mode::Locrian => "locrian",
        Mode::None => "none",
    };
    x.leaf("mode", &[], mode);
    x.close();
}

fn clef(x: &mut Xml, kind: ClefKind, attrs: &[(&str, &str)]) {
    let (sign, line, octave) = match kind {
        ClefKind::Treble => ("G", 2, 0),
        ClefKind::Treble8vb => ("G", 2, -1),
        ClefKind::Treble8va => ("G", 2, 1),
        ClefKind::Treble15ma => ("G", 2, 2),
        ClefKind::Bass => ("F", 4, 0),
        ClefKind::Bass8vb => ("F", 4, -1),
        ClefKind::Bass8va => ("F", 4, 1),
        ClefKind::Alto => ("C", 3, 0),
        ClefKind::Tenor => ("C", 4, 0),
        ClefKind::Soprano => ("C", 1, 0),
        ClefKind::MezzoSoprano => ("C", 2, 0),
        ClefKind::Baritone => ("F", 3, 0),
        ClefKind::Percussion => ("percussion", 0, 0),
        ClefKind::Tab => ("TAB", 5, 0),
    };
    x.open("clef", attrs);
    x.leaf("sign", &[], sign);
    if line > 0 {
        x.number("line", line);
    }
    if octave != 0 {
        x.number("clef-octave-change", octave);
    }
    x.close();
}

fn bar_style(kind: BarType) -> Option<&'static str> {
    match kind {
        BarType::Single => None,
        BarType::Double => Some("light-light"),
        BarType::Final | BarType::RepeatEnd | BarType::RepeatBoth => Some("light-heavy"),
        BarType::RepeatStart => Some("heavy-light"),
        BarType::Dashed => Some("dashed"),
        BarType::Invisible => Some("none"),
    }
}

/// The numbers of the endings a label names: `1.–3.` is 1, 2 and 3.
fn ending_numbers(label: &str) -> String {
    endings(label).iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")
}

/// The same as numbers.
pub(crate) fn endings(label: &str) -> Vec<u32> {
    let mut out: Vec<u32> = vec![];
    let mut n: Option<u32> = None;
    let mut range = false;
    for c in label.chars().chain(std::iter::once(' ')) {
        if let Some(d) = c.to_digit(10) {
            n = Some(n.unwrap_or(0).saturating_mul(10).saturating_add(d));
            continue;
        }
        if let Some(k) = n.take().filter(|k| *k > 0 && *k < 100) {
            match out.last() {
                Some(&from) if range && from < k => out.extend(from + 1..=k),
                _ => out.push(k),
            }
            range = false;
        }
        range |= matches!(c, '-' | '–' | '—');
    }
    out
}

fn barline(x: &mut Xml, location: &str, style: Option<&str>, ending: Option<(&str, &str)>, repeat: Option<&str>) {
    x.open("barline", &[("location", location)]);
    if let Some(s) = style {
        x.leaf("bar-style", &[], s);
    }
    if let Some((label, how)) = ending {
        let attrs = [("number", ending_numbers(label)), ("type", how.to_string())];
        let attrs = [(attrs[0].0, attrs[0].1.as_str()), (attrs[1].0, attrs[1].1.as_str())];
        if how == "start" {
            x.leaf("ending", &attrs, label);
        } else {
            x.empty("ending", &attrs);
        }
    }
    if let Some(d) = repeat {
        x.empty("repeat", &[("direction", d)]);
    }
    x.close();
}

/// Whether an adjustment leaves the object out.
pub(super) fn hidden(t: Option<&Tweak>) -> bool {
    t.is_some_and(|t| t.hide)
}

/// The size of a staff in tenths, for a distance in staff spaces.
pub(super) fn tenths(spaces: f64) -> f64 {
    spaces * STAFF_TENTHS / 4.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endings_are_numbered_from_their_labels() {
        assert_eq!(ending_numbers("1."), "1");
        assert_eq!(ending_numbers("1., 2."), "1, 2");
        assert_eq!(ending_numbers("1.–3."), "1, 2, 3");
        assert_eq!(ending_numbers("Last time"), "");
    }

    #[test]
    fn transpositions_keep_octaves_apart() {
        let mut x = Xml::at(0);
        transposition(&mut x, Interval::new(-8, -14));
        assert_eq!(x.text, "<diatonic>-1</diatonic>\n<chromatic>-2</chromatic>\n<octave-change>-1</octave-change>\n");
    }
}
