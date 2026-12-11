//! Semantic model: resolves relative pitches, durations, measures, ties across
//! barlines, transposition, staff positions, accidentals and lyric alignment.

use std::collections::HashMap;

use crate::ast::{self, Articulation, BarType, Command, Item, Span, TempoSpec, TimeSpec};
use crate::instruments::{self, ClefKind, Family, Instrument, Notehead, StaffGrouping};
use crate::pitch::{Frac, Interval, Key, Mode, Pitch};
use crate::{Diagnostic, Options};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeSig {
    pub num: u32,
    pub den: u32,
    /// Additive groups (e.g. [3, 2, 2] for 3+2+2/8); empty if simple.
    pub groups: Vec<u32>,
    pub symbol: Option<TimeSymbol>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeSymbol {
    Common,
    Cut,
}

impl TimeSig {
    pub fn new(num: u32, den: u32) -> TimeSig {
        TimeSig { num, den, groups: vec![], symbol: None }
    }
    pub fn len(&self) -> Frac {
        Frac::new(self.num as i64, self.den as i64)
    }
    pub fn from_spec(spec: &TimeSpec) -> TimeSig {
        match spec {
            TimeSpec::Fraction(n, d) => TimeSig::new(*n, *d),
            TimeSpec::Additive(g, d) => TimeSig { num: g.iter().sum(), den: *d, groups: g.clone(), symbol: None },
            TimeSpec::Common => TimeSig { symbol: Some(TimeSymbol::Common), ..TimeSig::new(4, 4) },
            TimeSpec::Cut => TimeSig { symbol: Some(TimeSymbol::Cut), ..TimeSig::new(2, 2) },
        }
    }
    /// Beat boundaries used for beaming, as offsets within the measure.
    pub fn beam_groups(&self) -> Vec<Frac> {
        let unit = Frac::new(1, self.den as i64);
        let mut out = vec![];
        let mut t = Frac::ZERO;
        if !self.groups.is_empty() {
            for g in &self.groups {
                t = t + unit * Frac::int(*g as i64);
                out.push(t);
            }
            return out;
        }
        let (n, d) = (self.num, self.den);
        let step = if d >= 8 && n % 3 == 0 && n > 3 {
            // Compound meter: beam in dotted beats.
            unit * Frac::int(3)
        } else if d == 8 && n <= 3 {
            self.len()
        } else if d >= 8 && n % 3 != 0 && n > 4 {
            // Irregular eighth meters (5/8, 7/8): groups of 2 and 3 (2+3, 2+2+3).
            let mut groups = vec![];
            let mut rem = n;
            while rem > 0 {
                let g = if rem == 3 || rem == 5 && groups.is_empty() && false { 3 } else if rem >= 4 || rem == 2 { 2 } else { rem };
                groups.push(g);
                rem -= g;
            }
            if let Some(last) = groups.last_mut() {
                if *last == 1 {
                    groups.pop();
                    *groups.last_mut().unwrap() += 1;
                }
            }
            for g in groups {
                t = t + unit * Frac::int(g as i64);
                out.push(t);
            }
            return out;
        } else if d == 4 && n == 4 {
            // 4/4: eighths beam in half-bars.
            Frac::new(1, 2)
        } else if d == 2 {
            Frac::new(1, 2)
        } else {
            unit
        };
        while t < self.len() {
            t = t + step;
            out.push(if t > self.len() { self.len() } else { t });
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvKind {
    Note,
    Rest,
    /// Full-measure rest (one per measure).
    MeasureRest,
    Skip,
}

#[derive(Clone, Debug)]
pub struct Head {
    pub pitch: Pitch,
    pub written: Pitch,
    /// Staff position: half-spaces above the middle line.
    pub pos: i32,
    /// Accidental to print (alteration), if any.
    pub accidental: Option<i8>,
    pub cautionary: bool,
    pub force: bool,
    pub tie: bool,
    pub head: Notehead,
}

#[derive(Clone, Debug)]
pub struct Lyric {
    pub text: String,
    pub hyphen: bool,
    /// Draw an extender line to this event (index in the voice).
    pub extend_until: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct GraceNote {
    pub heads: Vec<Head>,
    pub log: u8,
    pub slash: bool,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub time: Frac,
    pub dur: Frac,
    pub log: u8,
    pub dots: u8,
    pub kind: EvKind,
    pub heads: Vec<Head>,
    pub arts: Vec<Articulation>,
    pub dynamics: Vec<String>,
    pub texts: Vec<(String, bool)>,
    pub chord_symbol: Option<String>,
    pub tuplet: Option<usize>,
    pub beam_start: bool,
    pub beam_end: bool,
    pub stem: Option<Dir>,
    pub lyrics: Vec<Option<Lyric>>,
    pub graces: Vec<GraceNote>,
    pub pedal: Option<bool>,
    pub ottava: i8,
    /// This event continues a tie from the previous one.
    pub tie_in: bool,
    pub measure: usize,
    pub span: Span,
}

impl Event {
    fn new(time: Frac, dur: Frac, log: u8, dots: u8, kind: EvKind, span: Span) -> Event {
        Event {
            time,
            dur,
            log,
            dots,
            kind,
            heads: vec![],
            arts: vec![],
            dynamics: vec![],
            texts: vec![],
            chord_symbol: None,
            tuplet: None,
            beam_start: false,
            beam_end: false,
            stem: None,
            lyrics: vec![],
            graces: vec![],
            pedal: None,
            ottava: 0,
            tie_in: false,
            measure: 0,
            span,
        }
    }
    pub fn end(&self) -> Frac {
        self.time + self.dur
    }
    pub fn is_note(&self) -> bool {
        self.kind == EvKind::Note
    }
}

#[derive(Clone, Debug)]
pub struct Tuplet {
    pub num: u32,
    pub den: u32,
    pub first: usize,
    pub last: usize,
}

#[derive(Clone, Debug)]
pub struct Hairpin {
    pub start: usize,
    pub end: usize,
    pub cresc: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Voice {
    pub events: Vec<Event>,
    pub tuplets: Vec<Tuplet>,
    pub slurs: Vec<(usize, usize)>,
    pub hairpins: Vec<Hairpin>,
}

#[derive(Clone, Debug)]
pub struct Staff {
    pub part: usize,
    pub index_in_part: usize,
    pub lines: u8,
    pub percussion: bool,
    pub clefs: Vec<(Frac, ClefKind)>,
    /// Written key per measure.
    pub keys: Vec<Key>,
    pub voices: Vec<Voice>,
    pub verses: usize,
}

impl Staff {
    pub fn clef_at(&self, t: Frac) -> ClefKind {
        let mut c = self.clefs[0].1;
        for (ct, k) in &self.clefs {
            if *ct <= t {
                c = *k;
            }
        }
        c
    }
}

#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub short: String,
    pub instrument: &'static Instrument,
    pub family: Family,
    pub grouping: StaffGrouping,
    pub staves: std::ops::Range<usize>,
}

#[derive(Clone, Debug)]
pub struct Measure {
    pub start: Frac,
    pub len: Frac,
    pub time: TimeSig,
    pub show_time: bool,
    /// Concert key in effect.
    pub key: Key,
    pub key_change: bool,
    pub bar_end: BarType,
    pub repeat_start: bool,
    pub break_after: bool,
    pub number: i32,
    pub pickup: bool,
    pub volta: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Mark {
    Tempo(TempoSpec),
    Rehearsal(String),
    Segno,
    Coda,
}

#[derive(Clone, Debug)]
pub struct Score {
    pub header: Vec<(String, String)>,
    pub parts: Vec<Part>,
    pub staves: Vec<Staff>,
    pub measures: Vec<Measure>,
    pub marks: Vec<(Frac, Mark)>,
    pub concert: bool,
}

impl Score {
    pub fn header(&self, key: &str) -> Option<&str> {
        self.header.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    pub fn measure_at(&self, t: Frac) -> usize {
        match self.measures.binary_search_by(|m| m.start.cmp(&t)) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        }
    }
}

// ── builder ──────────────────────────────────────────────────────────────

#[derive(Default)]
struct Timeline {
    times: Vec<(Frac, TimeSig)>,
    keys: Vec<(Frac, Key)>,
    partial: Option<Frac>,
    marks: Vec<(Frac, Mark)>,
    breaks: Vec<Frac>,
    voltas: Vec<(Frac, String)>,
}

impl Timeline {
    fn time_at(&self, t: Frac) -> TimeSig {
        let mut s = self.times[0].1.clone();
        for (tt, sig) in &self.times {
            if *tt <= t {
                s = sig.clone();
            }
        }
        s
    }
    fn key_at(&self, t: Frac) -> Key {
        let mut k = self.keys[0].1;
        for (tt, key) in &self.keys {
            if *tt <= t {
                k = *key;
            }
        }
        k
    }
    fn set_time(&mut self, t: Frac, sig: TimeSig) {
        self.times.retain(|(tt, _)| *tt != t);
        self.times.push((t, sig));
        self.times.sort_by(|a, b| a.0.cmp(&b.0));
    }
    fn set_key(&mut self, t: Frac, k: Key) {
        self.keys.retain(|(tt, _)| *tt != t);
        self.keys.push((t, k));
        self.keys.sort_by(|a, b| a.0.cmp(&b.0));
    }
    /// Length of the measure starting at `t` (given the pickup).
    fn measure_len_at(&self, t: Frac) -> Frac {
        if t.is_zero() {
            if let Some(p) = self.partial {
                return p;
            }
        }
        self.time_at(t).len()
    }
}

struct Ctx<'a> {
    src: &'a str,
    diags: &'a mut Vec<Diagnostic>,
}

impl Ctx<'_> {
    fn warn(&mut self, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::warning(self.src, span, msg));
    }
    fn error(&mut self, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::error(self.src, span, msg));
    }
}

fn dur_value(log: u8, dots: u8) -> Frac {
    // log 0 = breve (2), 1 = whole, 2 = half, ...
    let base = Frac::new(2, 1 << log);
    let mut total = base;
    let mut add = base;
    for _ in 0..dots {
        add = add / Frac::int(2);
        total = total + add;
    }
    total
}

/// Decompose a duration into displayable note values (largest first).
pub fn decompose(mut d: Frac) -> Vec<(u8, u8, Frac)> {
    let mut out = vec![];
    while d > Frac::ZERO && out.len() < 16 {
        let mut chosen = None;
        for log in 0..=8u8 {
            let base = dur_value(log, 0);
            if base <= d {
                let dotted2 = dur_value(log, 2);
                let dotted1 = dur_value(log, 1);
                chosen = Some(if dotted2 <= d && log < 7 {
                    (log, 2, dotted2)
                } else if dotted1 <= d {
                    (log, 1, dotted1)
                } else {
                    (log, 0, base)
                });
                break;
            }
        }
        match chosen {
            Some(c) => {
                d = d - c.2;
                out.push(c);
            }
            None => break,
        }
    }
    out
}

fn resolve_relative(prev: Pitch, step: u8, alter: i8, marks: i8) -> Pitch {
    let prev_d = prev.diatonic();
    let mut d = prev.octave as i32 * 7 + step as i32;
    while d - prev_d > 3 {
        d -= 7;
    }
    while prev_d - d > 3 {
        d += 7;
    }
    d += 7 * marks as i32;
    Pitch::from_diatonic(d, alter)
}

struct VoiceBuilder<'a, 'b> {
    cx: &'a mut Ctx<'b>,
    tl: &'a mut Timeline,
    time: Frac,
    last: ast::Duration,
    prev: Pitch,
    factor: Frac,
    voice: Voice,
    pending_symbol: Option<String>,
    pending_slurs: Vec<Option<String>>,
    pending_beam: bool,
    pending_graces: Vec<GraceNote>,
    pending_cmds: Vec<Command>,
    open_slurs: Vec<(Option<String>, usize)>,
    /// Open hairpins by name (`None` = the unnamed one).
    open_hairpins: Vec<(Option<String>, usize, bool)>,
    stem: Option<Dir>,
    clefs: Vec<(Frac, ClefKind)>,
    bars: Vec<(Frac, BarType, Span)>,
    ottava: i8,
    drum_lines: Option<u8>,
    part_name: String,
}

impl<'a, 'b> VoiceBuilder<'a, 'b> {
    fn heads(&mut self, specs: &[ast::PitchSpec]) -> Vec<Head> {
        let mut heads = Vec::new();
        let mut reference = self.prev;
        for (i, spec) in specs.iter().enumerate() {
            if let Some(name) = &spec.drum {
                let lines = self.drum_lines.unwrap_or(5);
                if let Some(d) = instruments::lookup_drum(name, lines) {
                    let pos = if lines == 2 { d.pos * 2 } else { d.pos };
                    let p = Pitch::from_diatonic(34 + pos, 0);
                    heads.push(Head { pitch: p, written: p, pos, accidental: None, cautionary: false, force: false, tie: false, head: d.head });
                    continue;
                }
            }
            let p = resolve_relative(reference, spec.step, spec.alter, spec.octave_marks);
            reference = p;
            if i == 0 {
                self.prev = p;
            }
            heads.push(Head {
                pitch: p,
                written: p,
                pos: 0,
                accidental: None,
                cautionary: spec.cautionary,
                force: spec.force_accidental,
                tie: false,
                head: Notehead::Normal,
            });
        }
        heads
    }

    fn push_event(&mut self, mut ev: Event) {
        ev.stem = self.stem;
        ev.ottava = self.ottava;
        if let Some(s) = self.pending_symbol.take() {
            ev.chord_symbol = Some(s);
        }
        if self.pending_beam {
            ev.beam_start = true;
            self.pending_beam = false;
        }
        ev.graces = std::mem::take(&mut self.pending_graces);
        let idx = self.voice.events.len();
        for id in std::mem::take(&mut self.pending_slurs) {
            self.open_slurs.push((id, idx));
        }
        self.time = ev.end();
        self.voice.events.push(ev);
        for cmd in std::mem::take(&mut self.pending_cmds) {
            self.attach(cmd, Span::default());
        }
    }

    fn duration(&mut self, d: Option<ast::Duration>) -> (u8, u8, Frac) {
        if let Some(d) = d {
            self.last = d;
        }
        let v = dur_value(self.last.log, self.last.dots) * self.factor;
        (self.last.log, self.last.dots, v)
    }

    /// Attach a post-event command to the most recent event.
    fn attach(&mut self, cmd: Command, span: Span) {
        let Some(idx) = self.voice.events.len().checked_sub(1) else {
            self.pending_cmds.push(cmd);
            return;
        };
        let ev = &mut self.voice.events[idx];
        match cmd {
            Command::Dynamic(d) => {
                ev.dynamics.push(d);
                // A dynamic ends the unnamed hairpin only; named ones need `\!@name`.
                if let Some((start, cresc)) = self.take_hairpin(&None) {
                    if start < idx {
                        self.voice.hairpins.push(Hairpin { start, end: idx, cresc });
                    }
                }
            }
            Command::Articulation(a) => ev.arts.push(a),
            Command::TextAbove(t) => ev.texts.push((t, true)),
            Command::TextBelow(t) => ev.texts.push((t, false)),
            Command::Pedal => ev.pedal = Some(true),
            Command::PedalUp => ev.pedal = Some(false),
            Command::HairpinCresc(ref id) | Command::HairpinDim(ref id) => {
                let cresc = matches!(cmd, Command::HairpinCresc(_));
                let id = id.clone();
                // Starting a hairpin ends the open one with the same name.
                if let Some((start, c)) = self.take_hairpin(&id) {
                    if start < idx {
                        self.voice.hairpins.push(Hairpin { start, end: idx, cresc: c });
                    }
                }
                self.open_hairpins.push((id, idx, cresc));
            }
            Command::HairpinEnd(id) => match self.take_hairpin(&id) {
                Some((start, cresc)) if start < idx => self.voice.hairpins.push(Hairpin { start, end: idx, cresc }),
                Some((start, cresc)) => {
                    // `\!` right after `\<` on the same note: end at the next note.
                    self.open_hairpins.push((id, start, cresc));
                }
                None => {
                    let name = id.map(|i| format!("@{i}")).unwrap_or_default();
                    self.cx.warn(span, format!("`\\!{name}` without a matching open hairpin"))
                }
            },
            _ => {}
        }
    }

    fn take_hairpin(&mut self, id: &Option<String>) -> Option<(usize, bool)> {
        let i = self.open_hairpins.iter().rposition(|h| &h.0 == id)?;
        let (_, start, cresc) = self.open_hairpins.remove(i);
        Some((start, cresc))
    }

    fn run(&mut self, items: &[Item]) {
        for item in items {
            match item {
                Item::Note { pitch, dur, arts, span } => {
                    let heads = self.heads(std::slice::from_ref(pitch));
                    let (log, dots, v) = self.duration(*dur);
                    let mut ev = Event::new(self.time, v, log, dots, EvKind::Note, *span);
                    ev.heads = heads;
                    ev.arts = arts.clone();
                    self.push_event(ev);
                }
                Item::Chord { pitches, dur, arts, span } => {
                    if pitches.is_empty() {
                        self.cx.warn(*span, "empty chord");
                        continue;
                    }
                    let heads = self.heads(pitches);
                    let (log, dots, v) = self.duration(*dur);
                    let mut ev = Event::new(self.time, v, log, dots, EvKind::Note, *span);
                    ev.heads = heads;
                    ev.arts = arts.clone();
                    self.push_event(ev);
                }
                Item::Rest { dur, arts, span } => {
                    let (log, dots, v) = self.duration(*dur);
                    let mut ev = Event::new(self.time, v, log, dots, EvKind::Rest, *span);
                    ev.arts = arts.clone();
                    self.push_event(ev);
                }
                Item::Skip { dur, span } => {
                    let (log, dots, v) = self.duration(*dur);
                    let ev = Event::new(self.time, v, log, dots, EvKind::Skip, *span);
                    self.push_event(ev);
                }
                Item::MeasureRest { count, span } => {
                    for _ in 0..*count {
                        let len = self.tl.measure_len_at(self.time);
                        let ev = Event::new(self.time, len, 1, 0, EvKind::MeasureRest, *span);
                        self.push_event(ev);
                    }
                }
                Item::Bar { kind, span } => self.bars.push((self.time, *kind, *span)),
                Item::SlurStart { postfix: true, id } if !self.voice.events.is_empty() => {
                    self.open_slurs.push((id.clone(), self.voice.events.len() - 1));
                }
                Item::SlurStart { id, .. } => self.pending_slurs.push(id.clone()),
                Item::SlurEnd { id } => {
                    // Close the most recent slur with the same name (unnamed slurs nest).
                    let found = self.open_slurs.iter().rposition(|s| &s.0 == id);
                    match (found, self.voice.events.len().checked_sub(1)) {
                        (Some(i), Some(e)) => {
                            let (_, s) = self.open_slurs.remove(i);
                            if s < e {
                                self.voice.slurs.push((s, e));
                            }
                        }
                        _ => {
                            let name = id.as_ref().map(|i| format!("@{i}")).unwrap_or_default();
                            self.cx.warn(Span::default(), format!("`){name}` without a matching `({name}` in {}", self.part_name))
                        }
                    }
                }
                Item::BeamStart { postfix: true } if !self.voice.events.is_empty() => {
                    self.voice.events.last_mut().unwrap().beam_start = true;
                }
                Item::BeamStart { .. } => self.pending_beam = true,
                Item::BeamEnd => {
                    if let Some(e) = self.voice.events.last_mut() {
                        e.beam_end = true;
                    }
                }
                Item::Tie => {
                    if let Some(e) = self.voice.events.last_mut() {
                        for h in &mut e.heads {
                            h.tie = true;
                        }
                    }
                }
                Item::ChordSymbol(s) => self.pending_symbol = Some(s.clone()),
                Item::Tuplet { num, den, items, span } => {
                    if *num == 0 || *den == 0 {
                        self.cx.error(*span, "tuplet ratio must be non-zero");
                        continue;
                    }
                    let saved = self.factor;
                    self.factor = self.factor * Frac::new(*den as i64, *num as i64);
                    let first = self.voice.events.len();
                    self.run(items);
                    let last = self.voice.events.len();
                    self.factor = saved;
                    if last > first {
                        let ti = self.voice.tuplets.len();
                        self.voice.tuplets.push(Tuplet { num: *num, den: *den, first, last: last - 1 });
                        for e in &mut self.voice.events[first..last] {
                            if e.tuplet.is_none() {
                                e.tuplet = Some(ti);
                            }
                        }
                    }
                }
                Item::Grace { items, slash } => {
                    for it in items {
                        let (specs, d) = match it {
                            Item::Note { pitch, dur, .. } => (vec![pitch.clone()], *dur),
                            Item::Chord { pitches, dur, .. } => (pitches.clone(), *dur),
                            _ => continue,
                        };
                        let heads = self.heads(&specs);
                        let log = d.map(|d| d.log).unwrap_or(4).max(3);
                        self.pending_graces.push(GraceNote { heads, log, slash: *slash });
                    }
                }
                Item::Cmd { cmd, span } => self.command(cmd.clone(), *span),
            }
        }
    }

    fn command(&mut self, cmd: Command, span: Span) {
        match cmd {
            Command::Key { tonic, mode } => {
                let k = Key { tonic: Pitch::new(tonic.step, tonic.alter, 4), mode };
                self.tl.set_key(self.time, k);
            }
            Command::KeyNone => self.tl.set_key(self.time, Key::open()),
            Command::Time(spec) => self.tl.set_time(self.time, TimeSig::from_spec(&spec)),
            Command::Clef(name) => {
                if let Some(c) = ClefKind::parse(&name) {
                    self.clefs.retain(|(t, _)| *t != self.time);
                    self.clefs.push((self.time, c));
                }
            }
            Command::Tempo(t) => self.tl.marks.push((self.time, Mark::Tempo(t))),
            Command::Partial(d) => {
                if self.time.is_zero() {
                    self.tl.partial = Some(dur_value(d.log, d.dots));
                } else {
                    self.cx.warn(span, "\\partial is only allowed at the beginning");
                }
            }
            Command::Rehearsal(s) => {
                let label = s.unwrap_or_else(|| {
                    let n = self.tl.marks.iter().filter(|m| matches!(m.1, Mark::Rehearsal(_))).count();
                    let letters: Vec<char> = ('A'..='Z').filter(|c| *c != 'I').collect();
                    letters[n % letters.len()].to_string()
                });
                self.tl.marks.push((self.time, Mark::Rehearsal(label)));
            }
            Command::Segno => self.tl.marks.push((self.time, Mark::Segno)),
            Command::Coda => self.tl.marks.push((self.time, Mark::Coda)),
            Command::Break => self.tl.breaks.push(self.time),
            Command::Volta(s) => self.tl.voltas.push((self.time, s)),
            Command::StemUp => self.stem = Some(Dir::Up),
            Command::StemDown => self.stem = Some(Dir::Down),
            Command::StemAuto => self.stem = None,
            Command::Ottava(n) => self.ottava = n,
            Command::Transpose(_) => self.cx.warn(span, "`transpose` must appear at the top level"),
            Command::Var(_) => {}
            other => self.attach(other, span),
        }
    }
}

pub fn build(src: &str, doc: &ast::Document, opts: &Options, diags: &mut Vec<Diagnostic>) -> Score {
    let mut cx = Ctx { src, diags };
    let mut tl = Timeline {
        times: vec![(Frac::ZERO, TimeSig::new(4, 4))],
        keys: vec![(Frac::ZERO, Key::default())],
        ..Default::default()
    };
    let mut concert = false;

    // Top-level directives.
    for item in &doc.globals {
        if let Item::Cmd { cmd, span } = item {
            match cmd {
                Command::Key { tonic, mode } => tl.set_key(Frac::ZERO, Key { tonic: Pitch::new(tonic.step, tonic.alter, 4), mode: *mode }),
                Command::KeyNone => tl.set_key(Frac::ZERO, Key::open()),
                Command::Time(spec) => tl.set_time(Frac::ZERO, TimeSig::from_spec(spec)),
                Command::Tempo(t) => tl.marks.push((Frac::ZERO, Mark::Tempo(t.clone()))),
                Command::Partial(d) => tl.partial = Some(dur_value(d.log, d.dots)),
                Command::Transpose(w) => concert = w == "concert",
                Command::Clef(_) => cx.warn(*span, "a top-level clef has no effect; put \\clef inside a part"),
                _ => {}
            }
        }
    }
    if let Some(t) = &opts.transpose {
        concert = t == "concert";
    }

    let fallback = instruments::lookup("voice").unwrap();
    let mut parts = Vec::new();
    let mut staves: Vec<Staff> = Vec::new();
    let mut transpositions: Vec<Interval> = Vec::new();
    let mut staff_bars: Vec<(usize, Vec<(Frac, BarType, Span)>)> = Vec::new();

    for (pi, pdef) in doc.parts.iter().enumerate() {
        if let Some(sel) = &opts.parts {
            let inst_id = instruments::lookup(&pdef.instrument).map(|i| i.id).unwrap_or("");
            let matched = sel.iter().any(|s| {
                s == &pi.to_string() || s.eq_ignore_ascii_case(&pdef.instrument) || s == inst_id || pdef.name.as_deref() == Some(s.as_str())
            });
            if !matched {
                continue;
            }
        }
        let inst = instruments::lookup(&pdef.instrument).unwrap_or(fallback);
        let known = instruments::lookup(&pdef.instrument).is_some();
        let name = pdef.name.clone().unwrap_or_else(|| if known { inst.name.to_string() } else { title_case(&pdef.instrument) });
        let short = pdef.short_name.clone().unwrap_or_else(|| if known { inst.short.to_string() } else { name.clone() });
        let part_index = parts.len();
        let first_staff = staves.len();

        let transposition = if concert {
            // Concert scores keep octave-transposing instruments at their written octave.
            match inst.transposition.octaves() {
                Some(_) => inst.transposition,
                None => Interval::UNISON,
            }
        } else {
            inst.transposition
        };

        for (si, sdef) in pdef.staves.iter().enumerate() {
            let clef = *inst.clefs.get(si).unwrap_or(inst.clefs.last().unwrap());
            let mut reference = inst.reference_pitch(si);
            if si >= inst.clefs.len() {
                reference = Pitch::from_diatonic(clef.info().middle, 0);
            }
            let mut voices = Vec::new();
            let mut clefs = vec![(Frac::ZERO, clef)];
            let mut bars = Vec::new();
            let nvoices = sdef.voices.len();
            for (vi, items) in sdef.voices.iter().enumerate() {
                let mut vb = VoiceBuilder {
                    cx: &mut cx,
                    tl: &mut tl,
                    time: Frac::ZERO,
                    last: ast::Duration { log: 3, dots: 0 },
                    prev: reference,
                    factor: Frac::int(1),
                    voice: Voice::default(),
                    pending_symbol: None,
                    pending_slurs: vec![],
                    pending_beam: false,
                    pending_graces: vec![],
                    pending_cmds: vec![],
                    open_slurs: vec![],
                    open_hairpins: vec![],
                    stem: if nvoices > 1 { Some(if vi % 2 == 0 { Dir::Up } else { Dir::Down }) } else { None },
                    clefs: clefs.clone(),
                    bars: vec![],
                    ottava: 0,
                    drum_lines: if inst.percussion { Some(inst.staff_lines) } else { None },
                    part_name: name.clone(),
                };
                vb.run(items);
                for (_, start, cresc) in std::mem::take(&mut vb.open_hairpins) {
                    let end = vb.voice.events.len().saturating_sub(1);
                    if end > start {
                        vb.voice.hairpins.push(Hairpin { start, end, cresc });
                    }
                }
                for (id, _) in vb.open_slurs.drain(..) {
                    let n = id.map(|i| format!("@{i}")).unwrap_or_default();
                    vb.cx.warn(sdef.span, format!("unclosed slur `({n}` in {}", name));
                }
                clefs = vb.clefs.clone();
                bars.extend(vb.bars.drain(..));
                voices.push(vb.voice);
            }
            staves.push(Staff {
                part: part_index,
                index_in_part: si,
                lines: inst.staff_lines,
                percussion: inst.percussion,
                clefs,
                keys: vec![],
                voices,
                verses: sdef.lyrics.len(),
            });
            let staff = staves.last_mut().unwrap();
            // Lyrics.
            for (verse, syls) in sdef.lyrics.iter().enumerate() {
                if let Some(v0) = staff.voices.get_mut(0) {
                    assign_lyrics(v0, verse, sdef.lyrics.len(), syls);
                }
            }
            staff_bars.push((staves.len() - 1, bars));
        }
        if staves.len() == first_staff {
            cx.warn(pdef.span, format!("part `{}` has no music", name));
            continue;
        }
        parts.push(Part {
            name,
            short,
            instrument: inst,
            family: inst.family,
            grouping: inst.grouping,
            staves: first_staff..staves.len(),
        });
        transpositions.push(transposition);
    }

    // ── measures ──
    let mut end = Frac::ZERO;
    for st in &staves {
        for v in &st.voices {
            if let Some(e) = v.events.last() {
                end = end.max(e.end());
            }
        }
    }
    let mut measures: Vec<Measure> = Vec::new();
    let mut t = Frac::ZERO;
    let mut number = if tl.partial.is_some() { 0 } else { 1 };
    loop {
        let sig = tl.time_at(t);
        let mut len = tl.measure_len_at(t);
        // A time change strictly inside this measure truncates it.
        if let Some((ct, _)) = tl.times.iter().find(|(ct, _)| *ct > t && *ct < t + len) {
            len = *ct - t;
        }
        let key = tl.key_at(t);
        let prev = measures.last();
        let show_time = prev.map_or(true, |p| p.time != sig);
        let key_change = prev.map_or(false, |p| p.key != key);
        measures.push(Measure {
            start: t,
            len,
            time: sig,
            show_time,
            key,
            key_change,
            bar_end: BarType::Single,
            repeat_start: false,
            break_after: false,
            number,
            pickup: t.is_zero() && tl.partial.is_some(),
            volta: None,
        });
        number += 1;
        t = t + len;
        if t >= end {
            break;
        }
        if measures.len() > 100_000 {
            break;
        }
    }
    let last = measures.len() - 1;
    measures[last].bar_end = BarType::Final;

    // Bar lines and bar checks.
    for (si, bars) in &staff_bars {
        for (bt, kind, span) in bars {
            let mi = measures.iter().position(|m| m.start == *bt);
            let me = measures.iter().position(|m| m.start + m.len == *bt);
            if mi.is_none() && me.is_none() && *bt > Frac::ZERO {
                cx.warn(*span, format!("bar check failed: `|` falls inside measure {} (staff {})", measures[measures_at(&measures, *bt)].number, si + 1));
                continue;
            }
            match kind {
                BarType::RepeatStart => {
                    if let Some(i) = mi {
                        measures[i].repeat_start = true;
                    }
                }
                BarType::RepeatBoth => {
                    if let Some(i) = mi {
                        measures[i].repeat_start = true;
                    }
                    if let Some(i) = me {
                        measures[i].bar_end = BarType::RepeatEnd;
                    }
                }
                BarType::Single => {}
                k => {
                    if let Some(i) = me {
                        measures[i].bar_end = *k;
                    }
                }
            }
        }
    }
    for b in &tl.breaks {
        if let Some(i) = measures.iter().position(|m| m.start + m.len == *b) {
            measures[i].break_after = true;
        } else {
            let i = measures_at(&measures, *b);
            if i > 0 {
                measures[i - 1].break_after = true;
            }
        }
    }
    for (vt, label) in &tl.voltas {
        let i = measures_at(&measures, *vt);
        measures[i].volta = Some(label.clone());
    }

    // ── per staff post-processing ──
    for (si, staff) in staves.iter_mut().enumerate() {
        let part = &parts[staff.part];
        let trans = transpositions[staff.part];
        // Split events across barlines.
        for v in &mut staff.voices {
            split_at_barlines(v, &measures);
        }
        // Written keys per measure.
        staff.keys = measures
            .iter()
            .map(|m| {
                if staff.percussion || !part.instrument.key_signature {
                    Key::open()
                } else if m.key.mode == Mode::None {
                    m.key
                } else {
                    m.key.transpose(trans.neg())
                }
            })
            .collect();
        // Written pitches and staff positions.
        let clefs = staff.clefs.clone();
        let clef_at = |t: Frac| {
            let mut c = clefs[0].1;
            for (ct, k) in &clefs {
                if *ct <= t {
                    c = *k;
                }
            }
            c
        };
        for v in &mut staff.voices {
            for e in &mut v.events {
                e.measure = measures_at(&measures, e.time);
                let clef = clef_at(e.time);
                if staff.percussion {
                    continue;
                }
                let ott = e.ottava;
                for h in e.heads.iter_mut().chain(e.graces.iter_mut().flat_map(|g| g.heads.iter_mut())) {
                    let mut w = h.pitch.transpose(trans.neg());
                    if ott != 0 {
                        w = w.transpose(Interval::new(-7 * ott as i32, -12 * ott as i32));
                    }
                    h.written = w;
                    h.pos = w.diatonic() - clef.info().middle;
                }
                e.heads.sort_by_key(|h| h.pos);
            }
        }
        if !staff.percussion {
            compute_accidentals(staff, &measures);
        }
        let _ = si;
    }

    // Range warnings (sounding pitch).
    for part in &parts {
        let (lo, hi) = part.instrument.range;
        for st in &staves[part.staves.clone()] {
            if st.percussion {
                continue;
            }
            for v in &st.voices {
                for e in &v.events {
                    for h in &e.heads {
                        let s = h.pitch.semitones();
                        if s < lo - 2 || s > hi + 2 {
                            cx.warn(e.span, format!("{} is outside the usual range of {}", h.pitch.name(), part.name));
                        }
                    }
                }
            }
        }
    }

    Score { header: doc.header.clone(), parts, staves, measures, marks: tl.marks, concert }
}

fn measures_at(measures: &[Measure], t: Frac) -> usize {
    match measures.binary_search_by(|m| m.start.cmp(&t)) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    }
}

fn title_case(s: &str) -> String {
    s.split(['-', '_'])
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Split notes and rests that cross barlines into tied pieces.
fn split_at_barlines(v: &mut Voice, measures: &[Measure]) {
    let old = std::mem::take(&mut v.events);
    let mut first_of = Vec::with_capacity(old.len());
    let mut last_of = Vec::with_capacity(old.len());
    let mut out: Vec<Event> = Vec::with_capacity(old.len());
    for e in old {
        first_of.push(out.len());
        let mi = measures_at(measures, e.time);
        let m_end = measures[mi].start + measures[mi].len;
        if e.end() <= m_end || e.tuplet.is_some() || e.kind == EvKind::MeasureRest || e.dur.is_zero() {
            out.push(e);
            last_of.push(out.len() - 1);
            continue;
        }
        // Cut into segments at each barline.
        let mut t = e.time;
        let mut first = true;
        let end = e.end();
        while t < end {
            let mi = measures_at(measures, t);
            let m_end = measures[mi].start + measures[mi].len;
            let seg_end = end.min(m_end);
            let pieces = decompose(seg_end - t);
            for (log, dots, val) in pieces {
                let mut piece = e.clone();
                piece.time = t;
                piece.dur = val;
                piece.log = log;
                piece.dots = dots;
                if !first {
                    piece.tie_in = e.kind == EvKind::Note;
                    piece.chord_symbol = None;
                    piece.dynamics.clear();
                    piece.texts.clear();
                    piece.graces.clear();
                    piece.arts.retain(|a| matches!(a, Articulation::Fermata));
                    piece.lyrics.iter_mut().for_each(|l| *l = None);
                    piece.beam_start = false;
                }
                let is_last = t + val >= end;
                for h in &mut piece.heads {
                    if !is_last {
                        h.tie = true;
                    }
                }
                if !is_last {
                    piece.arts.retain(|a| !matches!(a, Articulation::Fermata));
                    piece.beam_end = false;
                }
                out.push(piece);
                first = false;
                t = t + val;
            }
        }
        last_of.push(out.len() - 1);
    }
    for (s, e) in &mut v.slurs {
        *s = first_of[*s];
        *e = last_of[*e];
    }
    for h in &mut v.hairpins {
        h.start = first_of[h.start];
        h.end = last_of[h.end];
    }
    for t in &mut v.tuplets {
        t.first = first_of[t.first];
        t.last = last_of[t.last];
    }
    v.events = out;
}

fn compute_accidentals(staff: &mut Staff, measures: &[Measure]) {
    // Gather (time, voice, event) in time order across voices.
    let mut order: Vec<(Frac, usize, usize)> = vec![];
    for (vi, v) in staff.voices.iter().enumerate() {
        for (ei, e) in v.events.iter().enumerate() {
            order.push((e.time, vi, ei));
        }
    }
    order.sort();
    let mut state: HashMap<i32, i8> = HashMap::new();
    let mut cur_measure = usize::MAX;
    for (_, vi, ei) in order {
        let mi = staff.voices[vi].events[ei].measure;
        if mi != cur_measure {
            state.clear();
            cur_measure = mi;
        }
        let key = staff.keys[mi];
        let e = &mut staff.voices[vi].events[ei];
        let tie_in = e.tie_in;
        for g in &mut e.graces {
            for h in &mut g.heads {
                apply_acc(h, &mut state, key, false);
            }
        }
        // Within a chord, each distinct pitch is checked against the state before the chord.
        let before = state.clone();
        for h in &mut e.heads {
            let d = h.written.diatonic();
            let expected = *before.get(&d).unwrap_or(&key.alter_for(h.written.step));
            if tie_in {
                h.accidental = None;
                continue;
            }
            if h.written.alter != expected || h.force || h.cautionary {
                h.accidental = Some(h.written.alter);
            }
            state.insert(d, h.written.alter);
        }
        // Same step with different alterations within one chord: show both.
        let n = e.heads.len();
        for i in 0..n {
            for j in 0..n {
                if i != j && e.heads[i].written.diatonic() == e.heads[j].written.diatonic() && e.heads[i].written.alter != e.heads[j].written.alter {
                    let a = e.heads[i].written.alter;
                    e.heads[i].accidental = Some(a);
                }
            }
        }
    }
    let _ = measures;
}

fn apply_acc(h: &mut Head, state: &mut HashMap<i32, i8>, key: Key, tie_in: bool) {
    let d = h.written.diatonic();
    let expected = *state.get(&d).unwrap_or(&key.alter_for(h.written.step));
    if !tie_in && (h.written.alter != expected || h.force || h.cautionary) {
        h.accidental = Some(h.written.alter);
    }
    state.insert(d, h.written.alter);
}

fn assign_lyrics(v: &mut Voice, verse: usize, verses: usize, syls: &[ast::Syllable]) {
    for e in &mut v.events {
        if e.lyrics.len() < verses {
            e.lyrics.resize(verses, None);
        }
    }
    // Events strictly inside a slur (not its first note) are melismatic.
    let mut in_melisma = vec![false; v.events.len()];
    for (s, e) in &v.slurs {
        for i in (*s + 1)..=*e {
            if i < in_melisma.len() {
                in_melisma[i] = true;
            }
        }
    }
    let mut si = 0;
    for (i, e) in v.events.iter_mut().enumerate() {
        if e.kind != EvKind::Note || e.tie_in || in_melisma[i] {
            continue;
        }
        let Some(s) = syls.get(si) else { break };
        si += 1;
        if s.skip {
            continue;
        }
        e.lyrics[verse] = Some(Lyric { text: s.text.clone(), hyphen: s.hyphen, extend_until: None });
    }
    // Extenders: a syllable without hyphen followed by more notes before the next syllable.
    let n = v.events.len();
    for i in 0..n {
        let Some(l) = &v.events[i].lyrics.get(verse).cloned().flatten() else { continue };
        if l.hyphen {
            continue;
        }
        let mut last_note = None;
        for j in (i + 1)..n {
            let ej = &v.events[j];
            if ej.kind != EvKind::Note || ej.lyrics.get(verse).map_or(false, |x| x.is_some()) {
                break;
            }
            last_note = Some(j);
        }
        if let Some(j) = last_note {
            if let Some(Some(l)) = v.events[i].lyrics.get_mut(verse) {
                l.extend_until = Some(j);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_src(src: &str) -> (Score, Vec<Diagnostic>) {
        let (doc, mut diags) = crate::parser::parse(src);
        let s = build(src, &doc, &Options::default(), &mut diags);
        (s, diags)
    }

    #[test]
    fn relative_pitch() {
        let (s, _) = build_src("part violin { c4 e g c' b, }");
        let ev = &s.staves[0].voices[0].events;
        let names: Vec<_> = ev.iter().map(|e| e.heads[0].pitch.name()).collect();
        assert_eq!(names, vec!["c5", "e5", "g5", "c7", "b5"]);
    }

    #[test]
    fn measures_and_ties() {
        let (s, _) = build_src("time 3/4 \n part flute { c2 d2 e2 }");
        assert_eq!(s.measures.len(), 2);
        let ev = &s.staves[0].voices[0].events;
        // d2 crosses the barline: split into quarter + quarter tied.
        assert_eq!(ev.len(), 4);
        assert!(ev[1].heads[0].tie);
        assert!(ev[2].tie_in);
    }

    #[test]
    fn transposition_and_accidentals() {
        let (s, _) = build_src("key f major\npart clarinet { f4 bb a g# | g }");
        let st = &s.staves[0];
        assert_eq!(st.keys[0].fifths(), 1); // concert F → written G major
        let ev = &st.voices[0].events;
        assert_eq!(ev[0].heads[0].written.name(), "g4");
        assert_eq!(ev[0].heads[0].accidental, None);
        assert_eq!(ev[3].heads[0].written.name(), "a#4");
        assert_eq!(ev[3].heads[0].accidental, Some(1));
    }

    #[test]
    fn lyrics_melisma() {
        let (s, _) = build_src("part soprano { c4 (d e) f | lyrics { Glo- ri- a } }");
        let ev = &s.staves[0].voices[0].events;
        assert_eq!(ev[0].lyrics[0].as_ref().unwrap().text, "Glo");
        assert_eq!(ev[1].lyrics[0].as_ref().unwrap().text, "ri");
        assert!(ev[2].lyrics[0].is_none());
        assert_eq!(ev[3].lyrics[0].as_ref().unwrap().text, "a");
    }

    #[test]
    fn named_overlapping_spans() {
        let (s, d) = build_src("part violin { (@a c4 (@b d )@a e )@b f\\<@x g\\<@y a\\!@x b\\!@y }");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let v = &s.staves[0].voices[0];
        let mut slurs = v.slurs.clone();
        slurs.sort();
        assert_eq!(slurs, vec![(0, 1), (1, 2)]);
        let mut hp: Vec<_> = v.hairpins.iter().map(|h| (h.start, h.end)).collect();
        hp.sort();
        assert_eq!(hp, vec![(3, 5), (4, 6)]);
    }

    #[test]
    fn unnamed_slurs_nest_and_postfix() {
        let (s, _) = build_src("part violin { c4( (d e) f) g( a) }");
        let mut slurs = s.staves[0].voices[0].slurs.clone();
        slurs.sort();
        assert_eq!(slurs, vec![(0, 3), (1, 2), (4, 5)]);
    }

    #[test]
    fn lyrics_ignore_bar_checks() {
        let (s, _) = build_src("part soprano { c4 d e f | g1 | lyrics { a b c d | e } }");
        assert_eq!(s.staves[0].voices[0].events[4].lyrics[0].as_ref().unwrap().text, "e");
    }
}
