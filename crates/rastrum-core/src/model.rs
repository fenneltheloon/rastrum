//! Semantic model: resolves relative pitches, durations, bars, ties across
//! barlines, transposition, staff positions, accidentals and lyric alignment.
//!
//! Time and key signatures belong to parts. A `meter`/`key` at the top level or
//! in `#global[ … ]` applies to every part; one written inside a part applies
//! to that part's staves only. Each staff therefore has its own [`Bar`]s. The
//! score's [`Measure`]s are the stretches between barlines that *all* staves
//! share; when every part uses the same meter they are simply the bars.
//!
//! Polymeter alignment (`polymeter.align`): the first part sets the pulse. A
//! bar of another part whose meter has the same number of evenly spaced beats
//! (9/8 against 3/4) is scaled to the top part's bar length, so event times
//! are in *score time*; [`Bar::scale`] converts back to written values.


mod build;
pub use build::{build, Built};

use crate::fretted::{FretEvent, FretPrefs, Fretting, Tuning};
use crate::ast::{self, Articulation, BarType, BeamGroups, Command, Item, Markup, Span, SymbolKind, Technique, TempoSpec, TimeSpec};
use crate::instruments::{self, ClefKind, Family, Instrument, Notehead, StaffGrouping};
use crate::pitch::{Frac, Interval, Key, Mode, Pitch};
use crate::source::Sources;
use crate::style::Style;
use crate::codes::*;
use crate::levers::HarpLevers;
use crate::tweak::{self, nest, Obj, Timed, Tw, Tweak};
use crate::diagnostic::Builder;
use crate::{Diagnostic, Options};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TimeSig {
    pub num: u32,
    pub den: u32,
    /// Additive groups (e.g. [3, 2, 2] for 3+2+2/8); empty if simple.
    pub groups: Vec<u32>,
    pub symbol: Option<TimeSymbol>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimeSymbol {
    Common,
    Cut,
    /// Free meter (`#meter(none)`), with nothing drawn.
    Free,
    /// Free meter, with the X that cancels a time signature (Gould, p. 611).
    X,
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
            TimeSpec::None => TimeSig { symbol: Some(TimeSymbol::Free), ..TimeSig::new(4, 4) },
        }
    }
    /// Free meter (`#meter(none)`): its bars last from barline to barline, and
    /// its notes beam in quarters.
    pub fn is_free(&self) -> bool {
        matches!(self.symbol, Some(TimeSymbol::Free | TimeSymbol::X))
    }
    /// Number of main beats in the bar, if they are evenly spaced: 3/4 and 9/8
    /// have 3, 4/4 and 12/8 have 4, 2/2 and 6/8 have 2. Irregular meters
    /// (5/8, 7/8, 3+2+2/8) have uneven beats and give `None`.
    pub fn even_beats(&self) -> Option<u32> {
        if self.is_free() {
            return None;
        }
        if !self.groups.is_empty() {
            let g0 = self.groups[0];
            return self.groups.iter().all(|&g| g == g0).then_some(self.groups.len() as u32);
        }
        let (n, d) = (self.num, self.den);
        if n % 3 == 0 && n >= 6 {
            Some(n / 3)
        } else if d >= 8 && n == 3 {
            Some(1)
        } else if d >= 8 && n > 4 {
            None
        } else {
            Some(n)
        }
    }

    /// The beats of a bar, as offsets of their ends within it: one for each
    /// denominator in simple meters (4/4, 3/4, 2/2), dotted beats in compound
    /// meters (6/8, 12/8), the groups of additive meters (3+2+2/8) and groups
    /// of two and three in irregular ones (5/8, 7/8). Rhythm slashes fall on them.
    pub fn beats(&self) -> Vec<Frac> {
        let (n, d) = (self.num, self.den);
        let unit = Frac::new(1, d as i64);
        if !self.groups.is_empty() || (d >= 8 && n > 4 && n % 3 != 0) {
            return self.beam_groups(&[], None);
        }
        let step = if d >= 8 && n % 3 == 0 { unit * Frac::int(3) } else { unit };
        let mut out = vec![];
        let mut t = Frac::ZERO;
        while t < self.len() {
            t = t + step;
            out.push(if t > self.len() { self.len() } else { t });
        }
        out
    }

    /// Beat boundaries used for beaming, as offsets within the measure.
    /// `custom` (from `#beamgroups`) overrides the meter's own grouping, and
    /// repeats until the bar is full. It counts in `1/den`, or without one in
    /// the meter's unit.
    pub fn beam_groups(&self, custom: &[u32], den: Option<u32>) -> Vec<Frac> {
        let unit = Frac::new(1, den.unwrap_or(self.den) as i64);
        let mut out = vec![];
        let mut t = Frac::ZERO;
        let explicit = if !custom.is_empty() { custom } else { &self.groups[..] };
        if !explicit.is_empty() {
            for g in explicit.iter().cycle() {
                t = t + unit * Frac::int(*g as i64);
                if t >= self.len() {
                    out.push(self.len());
                    return out;
                }
                out.push(t);
            }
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
                let g = if rem == 3 { 3 } else if rem >= 4 || rem == 2 { 2 } else { rem };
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    Up,
    Down,
}

impl Dir {
    /// `up` or `down`; `None` for `auto`.
    pub fn named(s: &str) -> Option<Dir> {
        match s {
            "up" => Some(Dir::Up),
            "down" => Some(Dir::Down),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EvKind {
    Note,
    Rest,
    /// Full-measure rest (one per measure).
    MeasureRest,
    Skip,
    /// One bar of a bar repeat (`#bar-repeat`): bar `index` (from 0) of a
    /// sign that repeats the `bars` bars before it. `run` counts the
    /// repetitions of a run of such signs, from 1, for numbering them.
    BarRepeat { bars: u32, index: u32, run: u32 },
    /// A rhythm slash (`/`, `#slashes`): a stemless slash on the middle line.
    Slash,
}

impl EvKind {
    pub fn is_bar_repeat(self) -> bool {
        matches!(self, EvKind::BarRepeat { .. })
    }
}

#[derive(Clone, Debug, Hash)]
pub struct Head {
    pub pitch: Pitch,
    pub written: Pitch,
    /// Staff position: half-spaces above the middle line.
    pub pos: i32,
    /// Accidental to print (alteration), if any.
    pub accidental: Option<i8>,
    /// Draw the accidental in parentheses (a cautionary written `?`, or an
    /// automatic one set to `parentheses`).
    pub cautionary: bool,
    /// Put a natural before the accidental (archaic cancellation of a double
    /// accidental: ♮♯ after 𝄪).
    pub natural_prefix: bool,
    /// `?` was written: always print a cautionary in parentheses.
    pub ask_cautionary: bool,
    pub force: bool,
    /// The note was written with the accidental the key signature already
    /// gives it (`fs` in D major, `bn` in C major): a reminder is printed even
    /// where none is needed (`cautionary.written`).
    pub written_accidental: bool,
    pub tie: bool,
    /// `#tie(…)` on this note of a chord: the options of its tie.
    pub tie_tweak: Tw,
    pub head: Notehead,
    /// The string asked for in the score (`c4v5`, or a tab note's string).
    pub string: Option<u8>,
    /// Fretted instruments: the string and fret the note is played at,
    /// counted from the capo. `None` when no string can reach it.
    pub fret: Option<Fretting>,
    /// Bowed strings in scordatura written as fingered, where the strings are
    /// not all moved alike: from sounding to fingered pitch on its string.
    pub fingered: Option<Interval>,
    /// A dead (muted) note: `x` in tab, a cross notehead in notation.
    pub dead: bool,
    /// Fingerings written on this pitch inside a chord (`<c-1 e-3>`), until
    /// they are read for the instrument into `fingers`.
    pub finger_src: Vec<ast::Fingering>,
    /// The string was written (`c4v3`, a tab note), so it may be shown.
    pub string_written: bool,
    /// The fingerings drawn on this notehead (fingers, plucking fingers,
    /// string numbers), nearest the note first.
    pub fingers: Vec<crate::fingering::Finger>,
    /// `#notehead(…)` on this note: its shape and colour.
    pub look: ast::HeadLook,
    /// `#accidental(…)` on this note.
    pub acc: Tw,
    /// Fretted instruments: how far the string is bent when the note sounds,
    /// in semitones. Its `fret` is the one held, below the written pitch.
    pub bent: u8,
    /// The percussion instrument it was written as, by the first of its
    /// names in [`instruments::DRUMS`] or [`instruments::HAND_DRUMS`].
    pub drum: Option<&'static str>,
    /// How its harmonic is played, once worked out (see `crate::harmonics`).
    pub harm: Option<Box<crate::harmonics::Harmonic>>,
    /// Written as a fret (`5v3`): its pitch is a place on a string.
    pub from_tab: bool,
}

#[derive(Clone, Debug)]
pub struct Lyric {
    pub text: String,
    pub hyphen: bool,
    /// Draw an extender line to this event (index in the voice).
    pub extend_until: Option<usize>,
    /// The verse's label (`#lyrics(verse: "2.")`), on its first syllable.
    pub label: Option<String>,
    /// The rules in music it is under (see [`ast::ScopeNode`]).
    pub scope: u32,
    /// Where the syllable is written.
    pub span: Span,
    /// The options every object takes.
    pub tweak: Tw,
}

#[derive(Clone, Debug, Hash)]
pub struct GraceNote {
    pub heads: Vec<Head>,
    pub log: u8,
    pub slash: bool,
    /// The fretted pitch of a pre-bent note: small, stemless and in
    /// parentheses, joined to the note by the bend's line.
    pub prebend: bool,
    /// The options every object takes.
    pub tweak: Tw,
}

impl GraceNote {
    /// `#grace[ #note(color: red)[d16] ]`: what was written round it.
    fn adjust(&mut self, cmd: &Command) {
        use ast::Adjusted;
        match cmd {
            Command::Notehead(look) => self.heads.iter_mut().for_each(|h| h.look = std::mem::take(&mut h.look).within(look)),
            Command::Adjust { what: Adjusted::Note, tweak } => self.tweak = nest(self.tweak.take(), Some(tweak)),
            Command::Adjust { what: Adjusted::Accidental, tweak } => self.heads.iter_mut().for_each(|h| h.acc = nest(h.acc.take(), Some(tweak))),
            _ => {}
        }
    }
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
    /// Slides, bends, harmonics and open ties, with where each is written.
    pub techniques: Vec<(Technique, Span)>,
    /// `#trill(upper: flat)`: the trill's upper note, when its accidental was given
    /// (concert pitch until transposed, then written pitch).
    pub trill_upper: Option<Pitch>,
    /// Accidental to print above the trill sign.
    pub trill_acc: Option<i8>,
    pub dynamics: Vec<String>,
    /// Where each of `dynamics` is written (empty where Rastrum added it).
    pub dynamic_spans: Vec<Span>,
    /// The side of the staff its dynamics, and hairpins that start here, go
    /// on, where condensing chose one (`Some(true)`: above).
    pub dyn_above: Option<bool>,
    /// Staff text (`^"dolce"`, `#markup[…]`).
    pub texts: Vec<Markup>,
    /// Fingerings written after the note or chord (`c4-3`, `<c e g>4-135`),
    /// until they are read for the instrument into the heads' `fingers`.
    pub finger_src: Vec<ast::Fingering>,
    /// Condensing labels (`1.`, `2.`, `a2`), drawn above.
    pub labels: Vec<String>,
    /// The sounding chord, which is transposed with its staff when drawn
    /// (see [`Staff::chord_transposition`]). In a cue, as the cue writes it.
    pub chord_symbol: Option<String>,
    /// Where the chord symbol is written.
    pub chord_span: Span,
    /// The rules in music the chord symbol is under.
    pub chord_scope: u32,
    pub tuplet: Option<usize>,
    pub beam_start: bool,
    pub beam_end: bool,
    /// `\nobeam`: exclude from automatic beams.
    pub no_beam: bool,
    /// Automatic beaming enabled for this event (`\autobeam`).
    pub auto_beam: bool,
    /// The `#beamgroups` in effect.
    pub beat_groups: BeamGroups,
    pub stem: Option<Dir>,
    pub lyrics: Vec<Option<Lyric>>,
    pub graces: Vec<GraceNote>,
    /// The sounding pitches of its harmonics, small and in brackets after it.
    pub sounding: Vec<Head>,
    /// The brackets before it that show which hand takes its notes.
    pub hands: Vec<HandBracket>,
    pub pedal: Option<bool>,
    /// Where the pedal mark is written.
    pub pedal_span: Span,
    pub ottava: i8,
    /// Whether the octave line (or its absence) is written, `#ottava(1)` or
    /// `#ottava(0)`, or asked to be chosen, `#ottava(auto)`; `None` before
    /// any `#ottava`.
    pub ottava_by_hand: Option<bool>,
    /// Where the `#ottava` in effect at this event is written.
    pub ottava_span: Span,
    /// The rules in music that `#ottava` is under.
    pub ottava_scope: u32,
    /// This event continues a tie from the previous one.
    pub tie_in: bool,
    /// Where the tie from this event (`~`) is written.
    pub tie_span: Span,
    /// Where each slur that starts at this event is written (its `(`), in
    /// the order they were opened.
    pub slur_spans: Vec<Span>,
    /// A cue note: its size relative to normal notes. Its written pitch is
    /// set when the cue is made and kept as is.
    pub cue: Option<f64>,
    /// The label on a cue (its instrument name), and whether it goes above.
    pub cue_label: Option<(String, bool)>,
    /// The first of `labels` is the end label of a cue before this event
    /// (`cues.end-label`).
    pub cue_end: bool,
    /// Index of the score measure (layout unit) containing this event.
    pub measure: usize,
    /// Index of the staff's own bar containing this event.
    pub bar: usize,
    /// A harp pedal setting or change at this event.
    pub harp_pedals: Option<HarpPedals>,
    /// A lever harp's setting or change at this event.
    pub levers: Option<HarpLevers>,
    /// Drawbar organ settings at this event.
    pub drawbars: Vec<ast::DrawbarSpec>,
    /// Where each of `drawbars` is written.
    pub drawbar_spans: Vec<Span>,
    /// Stop-jamb diagrams at this event, and where each is written.
    pub stop_jambs: Vec<(ast::StopJambSpec, Span)>,
    /// Where the `#cue` whose label is on this event is written.
    pub cue_span: Span,
    /// How the note looks, as set in music (`#set noteheads(…)`).
    pub look: ast::Look,
    /// The rules in music it is under (see [`ast::ScopeNode`]): for its fret
    /// numbers, string numbers, labels and whatever else is not written as a
    /// text with a scope of its own.
    pub scope: u32,
    /// How the event, and what it carries that has no record of its own, is
    /// adjusted (`#prall(scale: 1.1)`).
    pub tweaks: Vec<(Obj, Tweak)>,
    pub span: Span,
}

/// A harp pedal setting (all seven pedals) or change (some), at an event.
#[derive(Clone, Debug, Hash, Default, PartialEq)]
pub struct HarpPedals {
    /// Alteration of each pedal by step (C = 0 … B = 6); `None`: unchanged.
    pub pedals: [Option<i8>; 7],
    /// `#pedals(auto)`: worked out from the music once the part is built.
    pub auto: bool,
    /// Added by Rastrum (an opening or a reminder after a tacet, or an
    /// automatic change), not written.
    pub generated: bool,
    pub show: Option<String>,
    pub enclosure: Option<String>,
    pub placement: Option<String>,
    pub text: Option<String>,
    pub scope: u32,
    pub span: Span,
    /// The options every object takes.
    pub tweak: Tw,
}

impl HarpPedals {
    /// All seven pedals are set.
    pub fn full(&self) -> bool {
        self.pedals.iter().all(Option::is_some)
    }
}

/// As derived, with floats hashed by their bits. The pattern names every
/// field, so a field added later must be added here too.
impl std::hash::Hash for Event {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.hash_as(self.measure, self.bar, self.tuplet, |event| event, state);
    }
}

impl Event {
    /// Hash the event with other numbers for its measure, bar and tuplet and
    /// for the events its lyrics' lines go to: the hash of the event as it is
    /// in a slice of the score, without making it (see `layout::slice`).
    pub(crate) fn hash_as<H: std::hash::Hasher>(&self, in_measure: usize, in_bar: usize, in_tuplet: Option<usize>, until: impl Fn(usize) -> usize, state: &mut H) {
        use std::hash::Hash;
        let Event { time, dur, log, dots, kind, heads, arts, techniques, trill_upper, trill_acc, dynamics, dynamic_spans, dyn_above, texts, finger_src, labels, chord_symbol, chord_span, chord_scope, tuplet: _, beam_start, beam_end, no_beam, auto_beam, beat_groups, stem, lyrics, graces, sounding, hands, pedal, pedal_span, ottava, ottava_by_hand, ottava_span, ottava_scope, tie_in, tie_span, slur_spans, cue, cue_label, cue_end, measure: _, bar: _, harp_pedals, levers, drawbars, drawbar_spans, stop_jambs, cue_span, look, scope, tweaks, span } = self;
        time.hash(state);
        dur.hash(state);
        log.hash(state);
        dots.hash(state);
        kind.hash(state);
        heads.hash(state);
        arts.hash(state);
        techniques.hash(state);
        sounding.hash(state);
        hands.hash(state);
        trill_upper.hash(state);
        trill_acc.hash(state);
        dynamics.hash(state);
        dynamic_spans.hash(state);
        dyn_above.hash(state);
        texts.hash(state);
        finger_src.hash(state);
        labels.hash(state);
        chord_symbol.hash(state);
        chord_span.hash(state);
        chord_scope.hash(state);
        in_tuplet.hash(state);
        beam_start.hash(state);
        beam_end.hash(state);
        no_beam.hash(state);
        auto_beam.hash(state);
        beat_groups.hash(state);
        stem.hash(state);
        lyrics.len().hash(state);
        for l in lyrics {
            l.as_ref().map(|Lyric { text, hyphen, extend_until, label, scope, span, tweak }| (text, hyphen, extend_until.map(&until), label, scope, span, tweak)).hash(state);
        }
        graces.hash(state);
        pedal.hash(state);
        pedal_span.hash(state);
        ottava.hash(state);
        ottava_by_hand.hash(state);
        ottava_span.hash(state);
        ottava_scope.hash(state);
        tie_in.hash(state);
        tie_span.hash(state);
        slur_spans.hash(state);
        cue.map(f64::to_bits).hash(state);
        cue_label.hash(state);
        cue_end.hash(state);
        in_measure.hash(state);
        in_bar.hash(state);
        harp_pedals.hash(state);
        levers.hash(state);
        drawbars.hash(state);
        drawbar_spans.hash(state);
        stop_jambs.hash(state);
        cue_span.hash(state);
        look.hash(state);
        scope.hash(state);
        tweaks.hash(state);
        span.hash(state);
    }
}

impl Event {
    /// Nothing is written on it: no marks, texts, dynamics or grace notes.
    fn is_bare(&self) -> bool {
        self.arts.is_empty()
            && self.techniques.is_empty()
            && self.dynamics.is_empty()
            && self.texts.is_empty()
            && self.labels.is_empty()
            && self.finger_src.is_empty()
            && self.chord_symbol.is_none()
            && self.graces.is_empty()
            && self.pedal.is_none()
            && self.harp_pedals.is_none()
            && self.levers.is_none()
            && self.drawbars.is_empty()
            && self.stop_jambs.is_empty()
            && self.cue_label.is_none()
            && self.lyrics.iter().all(Option::is_none)
    }

    /// A rhythmic slash: a note whose heads are all slashes, by their own
    /// `#notehead(slash)` or by `noteheads.shape` (`default_shape`, unless set
    /// in music). It gives a rhythm and no pitch to finger, so a tab staff
    /// draws the slash and no fret number.
    pub(crate) fn is_rhythmic_slash(&self, default_shape: &str) -> bool {
        let slash = |s: &str| crate::noteheads::shape_name(s) == Some("slash");
        let shape = self.look.shape.as_deref().unwrap_or(default_shape);
        self.kind == EvKind::Note
            && !self.heads.is_empty()
            && self.heads.iter().all(|h| match h.look.shape.as_deref() {
                Some(s) => slash(s),
                None => h.head == Notehead::Slash || (h.head == Notehead::Normal && slash(shape)),
            })
    }

    pub(crate) fn new(time: Frac, dur: Frac, log: u8, dots: u8, kind: EvKind, span: Span) -> Event {
        Event {
            time,
            dur,
            log,
            dots,
            kind,
            heads: vec![],
            arts: vec![],
            techniques: vec![],
            sounding: vec![],
            hands: vec![],
            trill_upper: None,
            trill_acc: None,
            dynamics: vec![],
            dynamic_spans: vec![],
            dyn_above: None,
            texts: vec![],
            finger_src: vec![],
            labels: vec![],
            chord_symbol: None,
            chord_span: Span::default(),
            chord_scope: 0,
            tuplet: None,
            beam_start: false,
            beam_end: false,
            no_beam: false,
            auto_beam: true,
            beat_groups: BeamGroups::default(),
            stem: None,
            lyrics: vec![],
            graces: vec![],
            pedal: None,
            pedal_span: Span::default(),
            ottava: 0,
            ottava_by_hand: None,
            ottava_span: Span::default(),
            ottava_scope: 0,
            tie_in: false,
            tie_span: Span::default(),
            slur_spans: vec![],
            cue: None,
            cue_label: None,
            cue_end: false,
            measure: 0,
            bar: 0,
            harp_pedals: None,
            levers: None,
            drawbars: vec![],
            drawbar_spans: vec![],
            stop_jambs: vec![],
            cue_span: Span::default(),
            look: ast::Look::default(),
            scope: 0,
            tweaks: vec![],
            span,
        }
    }
    /// How `obj` is adjusted.
    pub fn tweak(&self, obj: Obj) -> Option<&Tweak> {
        self.tweaks.iter().find(|t| t.0 == obj).map(|t| &t.1)
    }
    /// How the tie from `h`, one of its heads, is adjusted: `#tie(…)` on that
    /// note of the chord, inside `#tie(…)` on the whole.
    pub fn tie_tweak(&self, h: &Head) -> Tw {
        tweak::nest(h.tie_tweak.clone(), self.tweak(Obj::Tie))
    }
    /// Adjust `obj`, inside any adjustment it has.
    pub(crate) fn adjust(&mut self, obj: Obj, tweak: &Tweak) {
        tweak::add(&mut self.tweaks, obj, tweak);
    }
    pub fn end(&self) -> Frac {
        self.time + self.dur
    }
    pub fn is_note(&self) -> bool {
        self.kind == EvKind::Note
    }
}

#[derive(Clone, Debug, Hash)]
pub struct Tuplet {
    pub num: u32,
    pub den: u32,
    pub first: usize,
    pub last: usize,
    /// Where it is written.
    pub span: Span,
    /// The options every object takes.
    pub tweak: Tw,
}

#[derive(Clone, Debug, Hash)]
pub struct Hairpin {
    pub start: usize,
    pub end: usize,
    pub cresc: bool,
    /// Where it starts in the source (`-<`, `#cresc`).
    pub span: Span,
    /// How it looks, for `#cresc(…)` and `#dim(…)` (and `#dynamic(…)[<]` with
    /// options); `None`: a plain hairpin, `-<`.
    pub look: Option<Box<ast::CrescSpec>>,
    /// The options every object takes.
    pub tweak: Tw,
}

/// A line over a stretch of music (`#line(dashed)[ … ]`, `c4 #line@a … #endline@a`),
/// from the first event to the last, both included.
#[derive(Clone, Debug, Hash)]
pub struct Line {
    pub start: usize,
    pub end: usize,
    pub spec: ast::LineSpec,
    /// Where it starts in the source.
    pub span: Span,
    /// The options every object takes.
    pub tweak: Tw,
}

/// A vertical line beside the chord of an event (`#vline`).
#[derive(Clone, Debug, Hash)]
pub struct VLine {
    pub at: usize,
    pub spec: ast::VLineSpec,
    /// Where it is written.
    pub span: Span,
    /// The options every object takes.
    pub tweak: Tw,
}

/// Spans that are open while a voice is read, by name (`None`: the unnamed
/// one): hairpins and lines. Starting a span ends the open one with the same
/// name, so named spans may overlap and unnamed ones follow each other.
#[derive(Clone, Debug)]
struct OpenSpans<T> {
    open: Vec<(Option<String>, usize, T)>,
}

impl<T> Default for OpenSpans<T> {
    fn default() -> Self {
        OpenSpans { open: vec![] }
    }
}

impl<T> OpenSpans<T> {
    /// Open a span named `id` at event `at`; returns the span of that name
    /// it ends (its start and payload).
    fn open(&mut self, id: Option<String>, at: usize, payload: T) -> Option<(usize, T)> {
        let ended = self.take(&id);
        self.open.push((id, at, payload));
        ended
    }
    /// Close the open span named `id`: its start and payload.
    fn take(&mut self, id: &Option<String>) -> Option<(usize, T)> {
        let i = self.open.iter().rposition(|h| &h.0 == id)?;
        let (_, start, payload) = self.open.remove(i);
        Some((start, payload))
    }
    fn is_empty(&self) -> bool {
        self.open.is_empty()
    }
    fn drain(&mut self) -> Vec<(Option<String>, usize, T)> {
        std::mem::take(&mut self.open)
    }
}

#[derive(Clone, Debug, Default, Hash)]
pub struct Voice {
    pub events: Vec<Event>,
    pub tuplets: Vec<Tuplet>,
    pub slurs: Vec<(usize, usize)>,
    pub hairpins: Vec<Hairpin>,
    /// Lines over the music (`#line`), and vertical lines beside chords (`#vline`).
    pub lines: Vec<Line>,
    pub vlines: Vec<VLine>,
    /// A voice of cue notes, added over the part's own music (`#cue`).
    pub cue: bool,
    /// A `#dynamics[ … ]` line: where its marks go. `None` for any other voice.
    pub dyn_line: Option<ast::DynPlace>,
    /// A `#chords[ … ]` line: `Some(true)` with its symbols above the
    /// staff, `Some(false)` below. `None` for any other voice.
    pub chords: Option<bool>,
    /// What the symbols of such a line are.
    pub symbols: SymbolKind,
    /// `#sul(g)[ … ]` and `#barre(5)[ … ]` lines over the music.
    pub text_lines: Vec<TextLine>,
    /// `#count[ … ]`: bars numbered over a stretch of music.
    pub counts: Vec<BarCount>,
    /// A division of a `#divisi` after the first, until divisi is worked
    /// out: the passage (its index in the staff's `divisi_src`) and the
    /// division, counted from 0 (the first division is in the main voice).
    pub divisi: Option<(usize, usize)>,
    /// The music of an `#ossia` (its index in the staff's `ossia_src`),
    /// until it is moved to its own staff.
    pub ossia: Option<usize>,
    /// Its place among the voices of the `#voices` (or `#divisi`) block
    /// that started it, counted from 0 for the voice the block goes on in:
    /// even places take the upper side of the staff, odd ones the lower.
    /// `None` for voices placed by their order on the staff.
    pub slot: Option<usize>,
}

impl Voice {
    /// The note that head `h` of event `ei` goes on from by a tie that is
    /// drawn, with its event: the same written pitch just before it.
    pub(crate) fn tied_from(&self, ei: usize, h: &Head) -> Option<(&Event, &Head)> {
        let e = &self.events[ei];
        let before = &self.events[ei.checked_sub(1)?];
        if before.kind != EvKind::Note || before.end() != e.time {
            return None;
        }
        let drawn = |b: &Head| b.tie && !before.tie_tweak(b).is_some_and(|t| t.hide);
        before.heads.iter().find(|b| b.written == h.written && (e.tie_in || drawn(b))).map(|b| (before, b))
    }
}

/// Bars counted over a stretch of music (`#count(4, from: 2)[ … ]`): the
/// bars that start from `start` up to `end` are numbered from `from`, and
/// every `every`th number is printed above the staff.
#[derive(Clone, Debug, Hash)]
pub struct BarCount {
    pub start: Frac,
    pub end: Frac,
    pub every: Option<u32>,
    pub from: u32,
    pub parens: Option<bool>,
    /// The number of its first bar and how many bars it counts, where this
    /// is a stretch of it with texts along it.
    pub whole: Option<(u32, u32)>,
    pub scope: u32,
    /// Where it starts in the source.
    pub span: Span,
    /// The options every object takes.
    pub tweak: Tw,
}

/// A labelled line over a stretch of music: `sul G - - -`, `C V - - -┐`.
#[derive(Clone, Debug, Hash)]
pub struct TextLine {
    /// The first and last event.
    pub start: usize,
    pub end: usize,
    /// The element: `sul`, `barre`, `vibrato`, `palm-mute`, `let-ring` or
    /// `harmonic`.
    pub role: &'static str,
    /// As written (`g`, `½5`) until read for the instrument, then as printed.
    pub label: String,
    pub scope: u32,
    /// Where it starts in the source.
    pub span: Span,
    /// The options every object takes.
    pub tweak: Tw,
}

/// One bar of one part (all staves of a part share their bars).
#[derive(Clone, Debug, Hash)]
pub struct Bar {
    pub start: Frac,
    pub len: Frac,
    pub time: TimeSig,
    pub show_time: bool,
    /// Concert key in effect at the start of the bar.
    pub key: Key,
    /// The key at the start differs from the key the bar before ended in.
    pub key_change: bool,
    /// Concert key changes strictly inside the bar, in time order.
    pub inner_keys: Vec<(Frac, Key)>,
    pub bar_end: BarType,
    pub repeat_start: bool,
    pub number: i32,
    pub pickup: bool,
    /// Score time per written time: not 1 when polymeter alignment stretches
    /// or compresses this bar to fit the top part's bar (a 9/8 bar against
    /// 3/4 has scale 2/3). Event times and durations are in score time.
    pub scale: Frac,
    /// The bar has no meter: free meter, or a cadenza that is its own bar.
    pub free: bool,
    /// Cadenzas inside the bar, where its meter stops: start and length.
    pub stops: Vec<(Frac, Frac)>,
}

impl Bar {
    /// Rests filling `from..to` of the bar that show its beats (see
    /// [`beat_rests`]), as (log, dots, length in score time). A pickup bar's
    /// beats are the last ones of a full bar.
    fn rests(&self, from: Frac, to: Frac) -> Vec<(u8, u8, Frac)> {
        let stopped = self.stops.iter().filter(|s| s.0 + s.1 <= from).fold(Frac::ZERO, |a, s| a + s.1);
        let full = self.time.len();
        let len = self.len / self.scale;
        let shift = if self.pickup && len < full { full - len } else { Frac::ZERO };
        let at = |t: Frac| (t - self.start - stopped) / self.scale + shift;
        beat_rests(at(from), at(to), &self.time).into_iter().map(|(l, d, v)| (l, d, v * self.scale)).collect()
    }

    pub fn end(&self) -> Frac {
        self.start + self.len
    }
    /// The written time from the start of the bar to `t`, without the
    /// cadenzas in it; inside one, the time from where it starts.
    pub fn offset(&self, t: Frac) -> Frac {
        let mut off = t - self.start;
        for &(at, len) in &self.stops {
            if t >= at + len {
                off = off - len;
            } else if t >= at {
                return t - at;
            }
        }
        off / self.scale
    }
    /// The groups that notes as long as `e` are beamed in, and their unit.
    pub fn groups_for<'a>(&self, e: &'a Event, by_beat: bool) -> (&'a [u32], Option<u32>) {
        self.groups_of(&e.beat_groups, e.log, by_beat)
    }
    /// The same for notes of the duration `log`. `by_beat`: where
    /// `#beamgroups` has groups for some note values only, sixteenths and
    /// shorter without any go by quarters in meters of quarters and longer.
    pub fn groups_of<'a>(&self, groups: &'a BeamGroups, log: u8, by_beat: bool) -> (&'a [u32], Option<u32>) {
        let (g, den) = groups.of(1 << log.saturating_sub(1));
        if by_beat && g.is_empty() && !groups.by_value.is_empty() && log >= 5 && self.time.groups.is_empty() && self.time.den <= 4 {
            return (&[1], Some(4));
        }
        (g, den)
    }
    /// Which beat of the bar `t` is in, for automatic beams: notes with
    /// different numbers are not beamed together. Without a meter, beats are
    /// quarters. `custom`: the groups of `#beamgroups` and their unit
    /// ([`TimeSig::beam_groups`]).
    pub fn beam_group_at(&self, t: Frac, (custom, den): (&[u32], Option<u32>)) -> i64 {
        let off = self.offset(t);
        // Which stretch of the bar between cadenzas, or which cadenza.
        let mut stretch = 0;
        for &(at, len) in &self.stops {
            if t >= at + len {
                stretch += 2;
            } else if t >= at {
                stretch += 1;
            }
        }
        let quarters = self.free || stretch % 2 == 1;
        let (bounds, len) = if quarters && custom.is_empty() {
            (vec![Frac::new(1, 4)], Frac::new(1, 4))
        } else {
            (self.time.beam_groups(custom, den), self.time.len())
        };
        // Pickup beats line up with the end of a full bar.
        let off = if self.pickup && !quarters { off + len - self.len / self.scale } else { off };
        // A bar longer than its meter goes on with the same groups.
        let cycle = off.floor_div(len);
        let within = off - len * Frac::int(cycle);
        let beat = bounds.iter().filter(|b| **b <= within).count() as i64 + cycle * (bounds.len() as i64 + 1);
        beat + stretch * 1_000_000
    }
    /// Concert key the bar ends in.
    pub fn end_key(&self) -> Key {
        self.inner_keys.last().map_or(self.key, |k| k.1)
    }
}

#[derive(Clone, Debug, Hash)]
pub struct Staff {
    pub part: usize,
    pub index_in_part: usize,
    pub lines: u8,
    pub percussion: bool,
    pub clefs: Vec<(Frac, ClefKind)>,
    /// From when on its clef is written by hand (or by a cue), or chosen to
    /// fit the music. Chosen before the first entry.
    pub clefs_by_hand: Vec<(Frac, bool)>,
    /// Octave lines added to fit the music: start, end and octaves. Those
    /// written with `#ottava` are only on the events of their voice.
    pub octave_lines: Vec<(Frac, Frac, i8)>,
    /// This staff's bars.
    pub bars: Vec<Bar>,
    /// Barlines drawn inside its bars, in time order: they do not end the
    /// bar. Single and dashed ones are this part's own; the others (double,
    /// final and repeat barlines) go through every staff.
    pub inner_bars: Vec<(Frac, BarType)>,
    /// Written key per bar, at its start.
    pub keys: Vec<Key>,
    /// Written key changes inside bars (`#key` in the middle of a bar, or a
    /// `#capo` that moves the notation), in time order: the time, the new
    /// key and the key it replaces.
    pub inner_keys: Vec<(Frac, Key, Key)>,
    /// The interval that takes concert chord symbols to this staff's written
    /// pitch (the instrument's transposition, without a capo), from each
    /// time on: every bar's start, and the key and capo changes inside it.
    pub chord_transposition: Vec<(Frac, Interval)>,
    pub voices: Vec<Voice>,
    pub verses: usize,
    /// Times of clef changes, at a barline, that are drawn after the barline
    /// instead of before it (cue clefs with `cues.clef-position: after`).
    pub clefs_after: Vec<Frac>,
    /// A tablature staff: its strings, and whether it shows rhythms.
    pub tab: Option<TabStaff>,
    /// Where its clefs, keys, meters and barlines are written.
    pub sources: StaffSources,
    /// A divided staff of a section (`#divisi` on separate staves): which
    /// division it carries, from 0. `None` for the section's own staff and
    /// every other staff.
    pub divisi: Option<usize>,
    /// The staff's `#divisi` passages as written, until they are worked out.
    pub divisi_src: Vec<DivisiSrc>,
    /// An ossia staff: drawn small, only over its ossias.
    pub ossia: Option<OssiaStaff>,
    /// The staff's `#ossia`s as written, until they get their staves.
    pub ossia_src: Vec<OssiaSrc>,
    /// Where several voices share the staff as written: the start and end of
    /// each `#voices` and `#divisi` block, in time order.
    pub voice_blocks: Vec<(Frac, Frac)>,
    /// A staff of a player whose instruments need different kinds of staff
    /// (see `crate::doubling`).
    pub place: Option<StaffPlace>,
    /// How its clefs, key and time signatures, tuning and capo labels are
    /// adjusted, by time.
    pub tweaks: Timed,
}

/// Where a staff belongs among those of a player who changes between
/// instruments with different kinds of staff.
#[derive(Clone, Debug, Hash)]
pub struct StaffPlace {
    /// The player's staves (one, or one instrument's braced staves) this is
    /// one of: 0, and one more for each instrument with staves of its own.
    pub slot: usize,
    /// Its row among them, from the top. Staves of one row are drawn in the
    /// same place, one after the other.
    pub row: usize,
    /// When it is there: its lines are drawn only then.
    pub spans: Vec<(Frac, Frac)>,
    /// The instruments played on it, each from when the player takes it up.
    pub instruments: Vec<(Frac, &'static Instrument)>,
    /// Their full and short names, from when they apply to the slot.
    pub names: Vec<(Frac, String, String)>,
    /// The tunings and capos of those instruments.
    pub frets: Option<Frets>,
}

impl StaffPlace {
    /// Whether the staff is there at `t`.
    pub fn there(&self, t: Frac) -> bool {
        self.spans.iter().any(|s| s.0 <= t && t < s.1)
    }
    /// Whether the staff is there right before `t`.
    pub fn there_before(&self, t: Frac) -> bool {
        self.spans.iter().any(|s| s.0 < t && t <= s.1)
    }
    /// Whether the staff is there at some time in `from..to`.
    pub fn overlaps(&self, from: Frac, to: Frac) -> bool {
        self.spans.iter().any(|s| s.0 < to && s.1 > from)
    }
    pub fn names_at(&self, t: Frac) -> (&str, &str) {
        let n = self.names.iter().rev().find(|n| n.0 <= t).or(self.names.first());
        n.map_or(("", ""), |n| (&n.1, &n.2))
    }
}

/// An `#ossia` as written in a staff.
#[derive(Clone, Debug, Hash)]
pub struct OssiaSrc {
    pub start: Frac,
    pub end: Frac,
    pub spec: ast::OssiaSpec,
    /// Clef changes written inside it.
    pub clefs: Vec<(Frac, ClefKind)>,
    pub span: Span,
}

/// What makes a staff an ossia staff.
#[derive(Clone, Debug)]
pub struct OssiaStaff {
    /// Its stretches of music: start, end, label.
    pub segments: Vec<(Frac, Frac, String)>,
    /// Size against a normal staff.
    pub scale: f64,
    /// Above the part's staff (else below).
    pub above: bool,
}

impl std::hash::Hash for OssiaStaff {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let OssiaStaff { segments, scale, above } = self;
        segments.hash(state);
        scale.to_bits().hash(state);
        above.hash(state);
    }
}

impl OssiaStaff {
    /// Has music between `from` and `to`.
    pub fn overlaps(&self, from: Frac, to: Frac) -> bool {
        self.segments.iter().any(|s| s.0 < to && s.1 > from)
    }
}

/// A `#divisi` as written in a staff.
#[derive(Clone, Debug, Hash)]
pub struct DivisiSrc {
    pub start: Frac,
    /// Where the first division ends: the passage's end.
    pub end: Frac,
    pub divisions: usize,
    pub spec: ast::DivisiSpec,
    pub span: Span,
}

/// A divisi passage of a part, as notated.
#[derive(Clone, Debug, Hash)]
pub struct DivisiPassage {
    pub start: Frac,
    pub end: Frac,
    /// How it is notated: chords, voices or staves (never auto).
    pub mode: ast::DivisiMode,
    pub divisions: usize,
    /// The name of each division's staff, after the part's name
    /// (`1`, `2`, `solo`, `gli altri`).
    pub names: Vec<String>,
    /// What marks the return to one line after it (`unis.`, `tutti`).
    pub unison: String,
    /// It has a solo division.
    pub solo: bool,
    pub span: Span,
}

/// Where the signs of a staff are written, by the time they take effect,
/// for the preview's click-to-source. Spans hash as nothing, so these leave
/// the layout cache alone.
#[derive(Clone, Debug, Default, Hash)]
pub struct StaffSources {
    pub clefs: Vec<(Frac, Span)>,
    pub keys: Vec<(Frac, Span)>,
    pub times: Vec<(Frac, Span)>,
    /// Barlines written in the music (`|`, `||`, `:|`).
    pub bars: Vec<(Frac, Span)>,
    /// The part's label where the part is written (`#part(flute)`): for what
    /// nothing in its music writes, such as its opening clef.
    pub part: Span,
}

impl StaffSources {
    /// The span of the latest entry at or before `t`.
    pub fn at(list: &[(Frac, Span)], t: Frac) -> Option<Span> {
        list.iter().filter(|(at, _)| *at <= t).max_by_key(|(at, _)| *at).map(|(_, s)| *s)
    }
}

/// What makes a staff a tablature staff.
#[derive(Clone, Debug)]
pub struct TabStaff {
    /// Number of lines: the strings of the first tuning.
    pub strings: u8,
    /// Draw stems, beams, flags and dots (and rests).
    pub rhythms: bool,
    /// Shown alone, without a notation staff above it.
    pub alone: bool,
    /// Distance between strings, in staff spaces.
    pub line_spacing: f64,
}

/// As derived, with floats hashed by their bits. The pattern names every
/// field, so a field added later must be added here too.
impl std::hash::Hash for TabStaff {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let TabStaff { strings, rhythms, alone, line_spacing } = self;
        strings.hash(state);
        rhythms.hash(state);
        alone.hash(state);
        line_spacing.to_bits().hash(state);
    }
}

/// Tunings, capos and hand positions of a fretted part over time.
#[derive(Clone, Debug, Default, Hash)]
pub struct Frets {
    pub tunings: Vec<(Frac, Tuning)>,
    pub capos: Vec<(Frac, u8)>,
    pub positions: Vec<(Frac, Option<u8>)>,
    /// The instrument's standard tuning, to tell when another is in use.
    pub standard: Option<Tuning>,
    /// Where the player takes up an instrument, and its standard tuning:
    /// the entries of `tunings` and `capos` there say how it is strung then.
    pub taken_up: Vec<(Frac, Option<Tuning>)>,
    /// Where each of `tunings` and of `capos` is written.
    pub tuning_spans: Vec<(Frac, Span)>,
    pub capo_spans: Vec<(Frac, Span)>,
}

impl Frets {
    fn at<T: Clone>(list: &[(Frac, T)], t: Frac, default: T) -> T {
        let mut v = default;
        for (lt, x) in list {
            if *lt <= t {
                v = x.clone();
            }
        }
        v
    }
    pub fn tuning_at(&self, t: Frac) -> Option<Tuning> {
        let mut v = self.standard.clone();
        for (lt, x) in &self.tunings {
            if *lt <= t {
                v = Some(x.clone());
            }
        }
        // No strings: an instrument that is not fretted.
        v.filter(|t| t.len() > 0)
    }
    /// The standard tuning of the instrument in hand at `t`.
    pub fn standard_at(&self, t: Frac) -> Option<&Tuning> {
        self.taken_up.iter().rev().find(|x| x.0 <= t).map_or(self.standard.as_ref(), |x| x.1.as_ref())
    }
    /// Whether the player takes up an instrument at `t`.
    pub fn taken_up_at(&self, t: Frac) -> bool {
        self.taken_up.iter().any(|x| x.0 == t)
    }
    pub fn capo_at(&self, t: Frac) -> u8 {
        Self::at(&self.capos, t, 0)
    }
    pub fn position_at(&self, t: Frac) -> Option<u8> {
        Self::at(&self.positions, t, None)
    }
}

impl Staff {
    /// The rules in music in effect at `t`: those of the first note, rest or
    /// spacer of its music from there on. `None` for a staff with none.
    pub fn scope_at(&self, t: Frac) -> Option<u32> {
        let music = |v: &&Voice| !v.cue && v.dyn_line.is_none() && v.chords.is_none() && !v.events.is_empty();
        let events = &self.voices.iter().find(music)?.events;
        let next = events.partition_point(|e| e.time < t).min(events.len() - 1);
        Some(events[next].scope)
    }

    pub fn clef_at(&self, t: Frac) -> ClefKind {
        let mut c = self.clefs[0].1;
        for (ct, k) in &self.clefs {
            if *ct <= t {
                c = *k;
            }
        }
        c
    }
    /// Index of the bar containing `t`.
    pub fn bar_at(&self, t: Frac) -> usize {
        bar_index(&self.bars, t)
    }
    /// The start of the stretch of bar `bi` that `t` is in: the bar's start,
    /// or the last barline inside it before `t`. A dashed barline only shows
    /// how the bar divides, so it starts nothing.
    pub fn stretch_start(&self, bi: usize, t: Frac) -> Frac {
        let start = self.bars.get(bi).map_or(Frac::ZERO, |b| b.start);
        let inner = self.inner_bars.iter().rev().find(|(at, k)| *at <= t && *k != BarType::Dashed).map(|b| b.0);
        inner.map_or(start, |i| i.max(start))
    }
    /// Written key at `t`.
    pub fn key_at(&self, t: Frac) -> Key {
        let bi = self.bar_at(t);
        let start = self.bars.get(bi).map_or(Frac::ZERO, |b| b.start);
        match self.inner_keys.iter().rev().find(|k| k.0 <= t && k.0 > start) {
            Some(k) => k.1,
            None => self.keys.get(bi).copied().unwrap_or_default(),
        }
    }
    /// Written key bar `bi` ends in.
    pub fn end_key(&self, bi: usize) -> Key {
        let start = self.keys.get(bi).copied().unwrap_or_default();
        match self.bars.get(bi) {
            Some(b) => self.inner_keys.iter().rev().find(|k| k.0 > b.start && k.0 < b.end()).map_or(start, |k| k.1),
            None => start,
        }
    }
    /// The interval from concert chord symbols to written ones at `t`.
    pub fn chord_transposition_at(&self, t: Frac) -> Interval {
        self.chord_transposition.iter().rev().find(|c| c.0 <= t).map_or(Interval::UNISON, |c| c.1)
    }
    /// The written key change inside a bar at `t`: the new key and the old.
    pub fn inner_key_at(&self, t: Frac) -> Option<(Key, Key)> {
        self.inner_keys.iter().find(|k| k.0 == t).map(|k| (k.1, k.2))
    }
}

#[derive(Clone, Debug, Hash)]
pub struct Part {
    /// The part's label (`violin1`).
    pub handle: String,
    /// The labels of the players on its staves: its own, or everyone's on a
    /// staff that players share (see `crate::condense`).
    pub players: Vec<String>,
    pub name: String,
    pub short: String,
    pub instrument: &'static Instrument,
    pub family: Family,
    pub grouping: StaffGrouping,
    pub staves: std::ops::Range<usize>,
    /// A fretted instrument's tunings and capos.
    pub frets: Option<Frets>,
    /// The tunings of the player's bowed instruments, by instrument id.
    pub bowed: FretsById,
    /// When those move the written pitch as a whole.
    pub retuned: Vec<crate::scordatura::Retuned>,
    /// A player who is tacet in this movement, shown on its first system only
    /// (`movements.first-system: all`).
    pub tacet: bool,
    /// `#instrument-change(…)` changes, in time order: the player picks up
    /// another instrument from each one's time.
    pub changes: Vec<InstrumentChange>,
    /// The rules in music in effect where the part's music starts (see
    /// [`ast::ScopeNode`]): for texts that belong to no note.
    pub scope: u32,
    /// `#divisi` passages, in time order. When any is on separate staves,
    /// the part's first staff is the section's own staff and the others are
    /// its divided staves; a system shows one or the other.
    pub divisi: Vec<DivisiPassage>,
    /// The notes of divisions drawn as another division's chords, as
    /// written: for the editor, which shows what each note is.
    pub divisi_merged: Vec<Event>,
}

/// The player changes instrument: `#instrument-change(piccolo)`.
#[derive(Clone, Debug, Hash)]
pub struct InstrumentChange {
    /// When the new instrument takes over: the start of the bar if only
    /// rests come before it in that bar, else where it was written.
    pub time: Frac,
    pub instrument: &'static Instrument,
    pub name: String,
    pub short: String,
    /// The name in the warning and above the first note: `name:` if given,
    /// else the instrument's own name.
    pub label: String,
    pub label_short: String,
    /// The `staff:` given with the change.
    pub staff: Option<ast::StaffChange>,
    /// Which of the player's staves it is played on (see [`StaffPlace::slot`]).
    pub slot: usize,
    /// Where `#instrument-change(…)` was written.
    pub written: Frac,
    /// The rules in music it is under.
    pub scope: u32,
    pub span: Span,
    /// How its texts are adjusted.
    pub tweak: Tw,
}

impl Part {
    /// The divisi passages on separate staves that overlap `from..to`, and
    /// the number of divided staves a system over that stretch shows (0:
    /// the section's own staff).
    pub fn divided_staves(&self, from: Frac, to: Frac) -> usize {
        self.divisi.iter().filter(|d| d.mode == ast::DivisiMode::Staves && d.start < to && d.end > from).map(|d| d.divisions).max().unwrap_or(0)
    }
    /// The instrument played at time `t`.
    pub fn instrument_at(&self, t: Frac) -> &'static Instrument {
        self.changes.iter().rev().find(|c| c.time <= t).map_or(self.instrument, |c| c.instrument)
    }
    /// The instrument of the part's staff at `place` at `t`: the one played on it
    /// then, or, while the player is on another staff, last or first.
    pub fn instrument_on(&self, place: Option<&StaffPlace>, t: Frac) -> &'static Instrument {
        match place {
            Some(p) => p.instruments.iter().rev().find(|i| i.0 <= t).or(p.instruments.first()).map_or(self.instrument, |i| i.1),
            None => self.instrument_at(t),
        }
    }
    /// The tunings and capos of the part's staff at `place`.
    pub fn frets_on<'a>(&'a self, place: Option<&'a StaffPlace>) -> Option<&'a Frets> {
        match place {
            Some(p) => p.frets.as_ref(),
            None => self.frets.as_ref(),
        }
    }
    /// Which of the player's staves is played on at `t`.
    pub fn slot_at(&self, t: Frac) -> usize {
        self.changes.iter().rev().find(|c| c.time <= t).map_or(0, |c| c.slot)
    }
    /// The part's staff `row` (from 0) at `t`, among all of the score's staves.
    pub fn staff_at<S: std::borrow::Borrow<Staff>>(&self, staves: &[S], row: usize, t: Frac) -> Option<usize> {
        if staves[self.staves.clone()].iter().all(|s| s.borrow().place.is_none()) {
            return self.staves.clone().nth(row);
        }
        let slot = self.slot_at(t);
        self.staves.clone().find(|&i| staves[i].borrow().ossia.is_none() && staves[i].borrow().place.as_ref().is_some_and(|p| p.slot == slot && p.row == row && p.there(t)))
    }
    /// The full and short names at time `t`.
    pub fn names_at(&self, t: Frac) -> (&str, &str) {
        match self.changes.iter().rev().find(|c| c.time <= t) {
            Some(c) => (&c.name, &c.short),
            None => (&self.name, &self.short),
        }
    }
}

/// A stretch of music between barlines shared by every staff: the unit of
/// horizontal layout and line breaking.
#[derive(Clone, Debug, Hash)]
pub struct Measure {
    pub start: Frac,
    pub len: Frac,
    /// Time signature of the top staff's bar at the start.
    pub time: TimeSig,
    /// Some staff shows a time signature at the start.
    pub show_time: bool,
    /// Some staff changes key at the start.
    pub key_change: bool,
    pub bar_end: BarType,
    pub repeat_start: bool,
    pub break_after: bool,
    /// The measure ends in the middle of its bar, at a system break: the
    /// bar goes on in the next measure, on the next system, and no barline
    /// ends this one (`#break` written inside a bar).
    pub split_end: bool,
    /// The measure goes on with a bar begun in the measure before (on the
    /// system before, or after a repeat or double barline inside the bar): no
    /// time signature, its bar number in parentheses.
    pub split_start: bool,
    /// Number of the top staff's bar at the start.
    pub number: i32,
    pub pickup: bool,
    /// The top staff's bar has no meter (see [`Bar::free`]).
    pub free: bool,
    pub volta: Option<String>,
    /// Where the volta is written.
    pub volta_span: Span,
    /// The rules in music the volta is under, and those of `#global[ … ]`
    /// that its bar number is under.
    pub volta_scope: u32,
    pub number_scope: u32,
    /// Every staff's bar starts here and ends with this measure.
    pub aligned: bool,
}

#[derive(Clone, Debug, Hash)]
pub enum Mark {
    Tempo(TempoSpec),
    /// Label and, if given on the mark itself, its enclosure (box, circle, none).
    /// Label, enclosure, and the rules in music it is under.
    Rehearsal(String, Option<String>, u32),
    Segno,
    Coda,
    /// System text (`^"Fine"` in `#global[ … ]`, `#markup(system: true)`).
    Text(Markup),
}

#[derive(Clone, Debug, Hash)]
pub struct Score {
    pub header: Vec<(String, String)>,
    pub parts: Vec<Part>,
    pub staves: Vec<std::sync::Arc<Staff>>,
    pub measures: Vec<Measure>,
    pub marks: Vec<(Frac, Mark)>,
    pub concert: bool,
    /// Automatic rehearsal marks (`#mark` without a label) in the score.
    pub auto_marks: usize,
    /// The system-wide chord line (a top-level `#chords[ … ]`): each symbol
    /// at its time, drawn above the staves `chords.system` chooses.
    /// Those of the system-wide `#numerals[ … ]` and `#figured-bass[ … ]`
    /// come after them.
    pub chords: Vec<(Frac, String)>,
    /// What each of `chords` is.
    pub chord_kinds: Vec<SymbolKind>,
    /// Where each of `marks` and of `chords` is written.
    pub mark_spans: Vec<Span>,
    pub chord_spans: Vec<Span>,
    /// The rules in music each of `chords` is under.
    pub chord_scopes: Vec<u32>,
    /// How barlines, bar numbers, voltas, marks and the system-wide chord
    /// symbols are adjusted, by time.
    pub tweaks: Timed,
    /// Players who share a staff in some systems and not in others.
    pub condensed: Vec<CondensedGroup>,
}

/// Players of a section, who share staves while they are on the same
/// instrument (see `crate::condense`). A system shows the staves whose
/// players are together in all of it.
#[derive(Clone, Debug, Hash)]
pub struct CondensedGroup {
    /// Per measure, what the players hold.
    pub holds: Vec<Holding>,
    /// The shared staves and the players' own, in the order they are drawn:
    /// one that goes in different places in different systems is here twice.
    pub staves: Vec<SharedStaff>,
}

/// What the players of a section hold in a measure or a run of measures.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct Holding {
    /// A number for each player: the same for those who can share a staff.
    pub together: Vec<usize>,
    /// The lowest note of the highest instrument each player plays.
    pub highest: Vec<Option<i32>>,
    /// The same for the instrument each holds at the start.
    pub held: Vec<Option<i32>>,
}

#[derive(Clone, Debug, Hash)]
pub struct SharedStaff {
    /// Its players, by their place in the section.
    pub players: Vec<usize>,
    /// Its part in the score.
    pub part: usize,
    /// Per measure of a shared staff: who plays (`1.`), empty if everyone
    /// does; `None` where nobody does or the players are apart.
    pub labels: Vec<Option<String>>,
}

impl Holding {
    /// This stretch and the one after it, as one.
    pub(crate) fn then(&self, next: &Holding) -> Holding {
        let (a, b) = (&self.together, &next.together);
        Holding {
            together: (0..a.len()).map(|k| (0..k).find(|&o| (a[o], b[o]) == (a[k], b[k])).unwrap_or(k)).collect(),
            highest: self.highest.iter().zip(&next.highest).map(|(x, y)| (*x).max(*y)).collect(),
            held: self.held.clone(),
        }
    }

    /// The players who are together, in player order.
    pub(crate) fn sets(&self) -> Vec<Vec<usize>> {
        let ids = &self.together;
        (0..ids.len()).filter(|&k| ids[..k].iter().all(|i| *i != ids[k])).map(|k| (k..ids.len()).filter(|&o| ids[o] == ids[k]).collect()).collect()
    }

    /// The players of each staff, from the top. Players together who have no
    /// shared staff (`shared`), as their music does not fit on one, keep
    /// their own. Those on a higher instrument go above; instruments within
    /// a whole tone, as clarinets in A and B♭, are as high as each other.
    pub(crate) fn staves(&self, shared: &dyn Fn(&[usize]) -> bool) -> Vec<Vec<usize>> {
        let mut sets: Vec<Vec<usize>> = self.sets().into_iter().flat_map(|s| if s.len() == 1 || shared(&s) { vec![s] } else { s.into_iter().map(|k| vec![k]).collect() }).collect();
        sets.sort();
        let height = |set: &[usize]| set.iter().filter_map(|&k| self.highest[k]).max().or(self.held[set[0]]);
        let mut out: Vec<Vec<usize>> = vec![];
        for set in sets {
            let above = |o: &Vec<usize>| matches!((height(&set), height(o)), (Some(a), Some(b)) if a > b + 2);
            let at = out.iter().rposition(|o| !above(o)).map_or(0, |i| i + 1);
            out.insert(at, set);
        }
        out
    }
}

impl CondensedGroup {
    /// The staves shown in a system of measures `first..=last`.
    pub fn shown(&self, first: usize, last: usize) -> Vec<&SharedStaff> {
        let all = self.holds[first + 1..=last].iter().fold(self.holds[first].clone(), |a, b| a.then(b));
        let mut rest = self.staves.iter();
        all.staves(&|set| self.staves.iter().any(|s| s.players == set)).iter().filter_map(|set| rest.find(|s| s.players == *set)).collect()
    }
}

impl Score {
    pub fn header(&self, key: &str) -> Option<&str> {
        self.header.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
    /// The measure that a text at a barline at `t` belongs to: the one that
    /// ends there, or the one that a start repeat starts.
    pub fn bar_text_measure(&self, t: Frac, start: bool) -> usize {
        let mi = self.measure_at(t);
        if !start && mi > 0 && self.measures[mi].start == t { mi - 1 } else { mi }
    }
    pub fn measure_at(&self, t: Frac) -> usize {
        match self.measures.binary_search_by(|m| m.start.cmp(&t)) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        }
    }
    /// Whether a staff of `part` is shown in measure `mi`: divided staves and
    /// ossias are there for their passages, and a player's staves while they
    /// are used.
    pub fn shown(&self, part: &Part, st: &Staff, mi: usize) -> bool {
        let m = &self.measures[mi];
        let (from, to) = (m.start, m.start + m.len);
        if let Some(o) = &st.ossia {
            return o.overlaps(from, to);
        }
        if let Some(p) = &st.place {
            return p.overlaps(from, to);
        }
        let divided = part.divided_staves(from, to);
        match st.divisi {
            Some(k) => k < divided,
            None => divided == 0,
        }
    }
}

// ── builder ──────────────────────────────────────────────────────────────

/// Time and key signature changes for one scope (global or one part).
#[derive(Clone, Default, Hash)]
struct TimeKeys {
    times: Vec<(Frac, TimeSig)>,
    keys: Vec<(Frac, Key)>,
    /// Where each change is written: its time, whether it is a key (else a
    /// meter) and its span.
    spans: Vec<(Frac, bool, Span)>,
    /// How the signatures are adjusted.
    tweaks: Timed,
    /// Polymeter alignment: the mode and the reference (top) part's meters.
    align: Option<(Align, Vec<(Frac, TimeSig)>)>,
    /// Bars given their own length, by start: `#bar-length`, and `#partial`
    /// after the start of the music, whose bar is not counted (`false`).
    lens: Vec<(Frac, Frac, bool)>,
    /// Barlines written so far: they end the bars of free meter.
    barlines: Vec<Frac>,
    /// The meters set for every part (`#global`, the top level). A bar of
    /// free meter that comes from there is shared by every part.
    shared: Vec<(Frac, TimeSig)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Align {
    Beats,
    Bars,
}

/// Score time per written time for a bar in `part` against a `reference` bar.
fn meter_scale(mode: Align, part: &TimeSig, reference: &TimeSig) -> Frac {
    if part.len() == reference.len() || part.is_free() || reference.is_free() {
        return Frac::int(1);
    }
    let fits = match mode {
        Align::Bars => true,
        Align::Beats => matches!((part.even_beats(), reference.even_beats()), (Some(a), Some(b)) if a == b),
    };
    if fits { reference.len() / part.len() } else { Frac::int(1) }
}

impl TimeKeys {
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
    /// Score time per written time at `t` (see [`Bar::scale`]).
    fn scale_at(&self, t: Frac) -> Frac {
        match &self.align {
            Some((mode, reference)) => {
                let mut r = &reference[0].1;
                for (rt, sig) in reference {
                    if *rt <= t {
                        r = sig;
                    }
                }
                meter_scale(*mode, &self.time_at(t), r)
            }
            None => Frac::int(1),
        }
    }
    fn written(&mut self, t: Frac, key: bool, span: Span, tweak: Tw) {
        set_tweak(&mut self.tweaks, t, if key { Obj::Key } else { Obj::Time }, tweak);
        self.spans.retain(|(tt, k, _)| *tt != t || *k != key);
        self.spans.push((t, key, span));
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
    /// The length of the bar starting at `t`, given the pickup, the bars with
    /// a length of their own, and the cadenzas, which either are the bar or
    /// lengthen it.
    fn bar_len_at(&self, t: Frac, tl: &Timeline) -> Frac {
        if let Some(c) = tl.cadenza_at(t) {
            return c.len;
        }
        let own = self.lens.iter().find(|l| l.0 == t).map(|l| l.1);
        let mut len = match (tl.partial, own) {
            (Some(p), _) if t.is_zero() => p,
            (_, Some(l)) => l * self.scale_at(t),
            _ if self.time_at(t).is_free() => return self.free_len(t, tl),
            _ => self.time_at(t).len() * self.scale_at(t),
        };
        for c in &tl.cadenzas {
            if c.start > t && c.start < t + len {
                len = len + c.len;
            }
        }
        len
    }
    /// The length of the bar of free meter starting at `t`: to the next
    /// barline written in the part (or in any part, if they share the meter),
    /// the next time signature, or the end of the music.
    fn free_len(&self, t: Frac, tl: &Timeline) -> Frac {
        let next = |v: &[Frac]| v.iter().copied().filter(|b| *b > t).min();
        let shared = if self.shares_meter(t) { next(&tl.free_bars) } else { None };
        let change = self.times.iter().map(|x| x.0).filter(|b| *b > t).min();
        let end = [next(&self.barlines), shared, change].into_iter().flatten().min().or((tl.end > t).then_some(tl.end));
        match end {
            Some(e) => e - t,
            // Nothing says how long it is: a convenient length.
            None if tl.surveying => Frac::ZERO,
            None => Frac::int(1),
        }
    }
    /// Whether the meter at `t` is one set for every part.
    fn shares_meter(&self, t: Frac) -> bool {
        self.times.iter().filter(|x| x.0 <= t).next_back().is_some_and(|x| self.shared.contains(x))
    }
}

/// Score-wide events: pickup, marks, breaks, voltas, cadenzas.
#[derive(Clone, Default, Hash)]
struct Timeline {
    partial: Option<Frac>,
    marks: Vec<(Frac, Mark, Span)>,
    breaks: Vec<(Frac, Span)>,
    /// Each ending: its label, the rules in music it is under, and where it
    /// is written.
    voltas: Vec<(Frac, String, u32, Span)>,
    /// The rules in `#global[ … ]` in effect from each time on.
    scopes: Vec<(Frac, u32)>,
    /// How what is drawn at a time for every part is adjusted.
    tweaks: Timed,
    /// Every part's cadenzas, by start (see [`survey`]).
    cadenzas: Vec<Cadenza>,
    /// Barlines any part writes in a free meter that every part shares.
    free_bars: Vec<Frac>,
    /// Where the music ends, once known.
    end: Frac,
    /// The last bar is cut off at `end`, by a barline written there.
    short_end: bool,
    /// Only finding cadenzas and barlines (see [`survey`]).
    surveying: bool,
    /// The cadenzas met while surveying.
    found: Vec<Cadenza>,
}

/// A `#cadenza[ … ]`: when it starts and how long its music is.
#[derive(Clone, Debug, PartialEq, Hash)]
struct Cadenza {
    start: Frac,
    len: Frac,
    spec: ast::CadenzaSpec,
    span: Span,
}

impl Timeline {
    /// The rules that the number of a bar from `t` is under.
    fn number_scope_at(&self, t: Frac) -> u32 {
        self.scopes.iter().rev().find(|s| s.0 <= t).map_or(0, |s| s.1)
    }

    fn cadenza_at(&self, t: Frac) -> Option<&Cadenza> {
        self.cadenzas.iter().find(|c| c.start == t && !c.len.is_zero())
    }
    /// `t` is strictly inside a cadenza.
    fn in_cadenza(&self, t: Frac) -> bool {
        self.cadenzas.iter().any(|c| c.start < t && t < c.start + c.len)
    }
}

pub(crate) struct Ctx<'a> {
    sources: &'a Sources,
    diags: &'a mut Vec<Diagnostic>,
    /// Engraving a part score (`#only(in: parts)` applies), not the full score.
    part_score: bool,
    /// Every part's label, for checking `#cue(@…)`.
    handles: Vec<String>,
    /// Read pitches the old way (an unwritten accidental is natural) and
    /// suggest the key-relative spelling of each note (`rastrum migrate`).
    legacy_pitch: bool,
    /// Place the first note of a staff the old way (from the instrument's own
    /// clef), and suggest the octave marks that it needs now.
    legacy_octaves: bool,
    /// Notes on a step the key alters: part label, time, step, the written
    /// accidental and the key's, where written. For `W0014`.
    spellings: Vec<Spelling>,
}

type Spelling = (String, Frac, u8, Option<i8>, i8, Span);

/// A `#cue` as written: where it is and what it shows.
#[derive(Clone, Debug, Hash)]
pub(crate) struct CueReq {
    pub start: Frac,
    pub end: Frac,
    /// The rules in music it is under.
    pub scope: u32,
    pub spec: ast::CueSpec,
    pub span: Span,
    /// How its label is adjusted.
    pub tweak: Tw,
}

impl Ctx<'_> {
    pub(crate) fn warn(&mut self, span: Span, msg: impl Into<String>) -> Builder<'_> {
        Builder::push(self.diags, self.sources, Diagnostic::warning(self.sources, span, msg))
    }
    pub(crate) fn error(&mut self, span: Span, msg: impl Into<String>) -> Builder<'_> {
        Builder::push(self.diags, self.sources, Diagnostic::error(self.sources, span, msg))
    }
}

pub(crate) fn dur_value(log: u8, dots: u8) -> Frac {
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

/// Music that no tuplet boundary divides: events `first..=last`, `written`
/// long in the note values of the tuplet they are in.
struct Atom {
    first: usize,
    last: usize,
    written: Frac,
}

/// The note value a `#tuplet` in the time of `den` counts, if it is not
/// written (`unit: 8`). Music all in one value counts that value: `c8 d e f g a`
/// is two triplets of eighths. Mixed values subdivide a larger one, so there it
/// is the smallest value whose tuplet lasts at least a quarter: `c8 d16 e f8`
/// is one triplet.
fn tuplet_unit<'a>(atoms: impl Iterator<Item = &'a Atom>, den: u32) -> Frac {
    // The largest undotted value in `w` (a tuplet inside may have any length).
    let base = |w: Frac| (0..=8).map(|log| dur_value(log, 0)).find(|&v| v <= w).unwrap_or(dur_value(8, 0));
    let mut lengths: Vec<Frac> = atoms.map(|a| a.written).collect();
    lengths.sort();
    lengths.dedup();
    let Some(&shortest) = lengths.first() else { return Frac::new(1, 8) };
    let mut unit = base(shortest);
    if lengths.len() == 1 && unit == shortest {
        return unit;
    }
    while unit * Frac::int(den as i64) < Frac::new(1, 4) {
        unit = unit * Frac::int(2);
    }
    unit
}

/// How many of `atoms` the first tuplet takes, if a tuplet is `len` long in
/// written values: up to the first multiple of `len` where a note ends (three
/// quarters in a passage of eighth triplets are one triplet), or all of them.
fn tuplet_atoms(atoms: &[Atom], len: Frac) -> usize {
    let mut t = Frac::ZERO;
    for (i, a) in atoms.iter().enumerate() {
        t = t + a.written;
        if Frac::int(t.floor_div(len)) * len == t {
            return i + 1;
        }
    }
    atoms.len()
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

/// The interval a capo on `fret` raises the strings by, spelled as players
/// name it (capo 3 is a minor third).
pub(crate) fn capo_interval(fret: u8) -> Interval {
    const STEPS: [i32; 12] = [0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6];
    let f = fret as i32;
    Interval::new(STEPS[(f % 12) as usize] + 7 * (f / 12), f)
}

/// A bracket that shows which hand takes the notes of a chord.
#[derive(Clone, Debug, Hash)]
pub struct HandBracket {
    pub right: bool,
    /// How many of its notes: from the top for the right hand, and from the
    /// bottom for the left. None: all.
    notes: Option<usize>,
    pub tweak: Tw,
}

impl HandBracket {
    /// From the mark as written: `right`, `left 2`.
    fn read(m: Markup) -> HandBracket {
        HandBracket { right: m.text.starts_with("right"), notes: m.text.split_once(' ').and_then(|n| n.1.parse().ok()), tweak: m.tweak }
    }

    /// The staff positions of the lowest and highest notes it takes among the
    /// heads of a chord, and of the nearest one it leaves to the other hand.
    pub fn reach(&self, heads: &[Head]) -> Option<(i32, i32, Option<i32>)> {
        let mut all: Vec<i32> = heads.iter().map(|h| h.pos).collect();
        all.sort();
        let n = self.notes.unwrap_or(all.len()).min(all.len());
        let cut = if self.right { all.len() - n } else { n };
        let (below, above) = all.split_at(cut);
        let (taken, other) = if self.right { (above, below.last()) } else { (below, above.first()) };
        Some((*taken.first()?, *taken.last()?, other.copied()))
    }
}

/// Read every fingering for the instrument that plays it (see
/// [`crate::fingering`]), add string numbers, and word position, hand, sul
/// and barré labels.
fn read_fingerings(cx: &mut Ctx, parts: &[Part], staves: &mut [Staff], style: &Style, hidden: &[String]) {
    use crate::fingering::{self as fg, Context, Kind};
    for part in parts {
        let several = staves[part.staves.clone()].iter().any(|s| s.place.is_some());
        // A tab staff under notation leaves the fingering to it.
        let notation: Vec<usize> = part.staves.clone().filter(|&i| staves[i].tab.as_ref().is_none_or(|t| t.alone)).collect();
        let has_tab = part.staves.clone().any(|i| staves[i].tab.is_some());
        for (k, &si) in notation.iter().enumerate() {
            let staff = &mut staves[si];
            let row = staff.place.as_ref().map(|p| p.row);
            let on_tab = staff.tab.is_some();
            for v in staff.voices.iter_mut() {
                // A string number repeated on the next notes is printed once.
                let mut last_string: Option<u8> = None;
                for e in v.events.iter_mut() {
                    let inst = part.instrument_at(e.time);
                    // Its place among the staves of the instrument in hand.
                    let (k, n) = match row.filter(|_| several) {
                        Some(row) => (row, inst.clefs.len().max(row + 1)),
                        None => (k, notation.len()),
                    };
                    let chosen = Kind::chosen(&e.look, style);
                    let kind = chosen.unwrap_or_else(|| Kind::of(inst, crate::fretted::is_fretted(inst.id)).on_staff(inst, k, n));
                    let fcx = Context { kind, style, staff: k, staves: n, has_tab, on_tab, instrument: chosen.map_or(inst.name, Kind::chosen_name), inst };
                    if style.hand.labels == "bracket" && !on_tab && e.kind == EvKind::Note {
                        let (hands, texts) = std::mem::take(&mut e.texts).into_iter().partition(|m| m.role == "hand");
                        e.texts = texts;
                        if !hidden.iter().any(|x| x == "hand") {
                            e.hands = hands.into_iter().map(HandBracket::read).collect();
                        }
                    }
                    for m in e.texts.iter_mut() {
                        match m.role {
                            "position" => m.text = fg::position_label(&m.text, style),
                            "hand" => m.text = fg::hand_label(m.text.starts_with("right"), style),
                            _ => {}
                        }
                    }
                    let pitch_src: Vec<Vec<ast::Fingering>> = e.heads.iter_mut().map(|h| std::mem::take(&mut h.finger_src)).collect();
                    let event_src = std::mem::take(&mut e.finger_src);
                    if e.heads.is_empty() {
                        continue;
                    }
                    let mut problems = vec![];
                    // The note as its player reads and fingers it, also in a
                    // score at concert pitch.
                    let fingered = e.heads.last().map(|h| h.pitch.semitones() - inst.transposition.semis);
                    let fingers = fg::resolve(&pitch_src, &event_src, fingered, &fcx, &mut problems);
                    for p in problems {
                        let b = if p.error { cx.error(p.span, p.msg).code(E0207) } else { cx.warn(p.span, p.msg).code(W0013) };
                        let _ = b.help(p.help);
                    }
                    let single = e.heads.len() == 1;
                    for (h, f) in e.heads.iter_mut().zip(fingers) {
                        // `#show fingering: none` hides them, glyphs and arcs too.
                        let left_out = |f: &fg::Finger| on_tab && f.role == "fingering" && style.fingering.tab == "none";
                        h.fingers = f.into_iter().filter(|f| !left_out(f) && !hidden.iter().any(|x| x == f.role)).collect();
                        if let (Some(s), true, false) = (h.string, h.string_written, e.tie_in) {
                            let repeated = single && last_string == Some(s);
                            if let (Some(sn), false, false) = (fg::string_number(s, &fcx), repeated, hidden.iter().any(|x| x == "string-number")) {
                                h.fingers.push(fg::Finger { scope: e.scope, ..sn });
                            }
                        }
                    }
                    last_string = match e.heads.as_slice() {
                        [h] if h.string_written => h.string,
                        _ => None,
                    };
                }
                fg::resolve_shifts(&mut v.events, |e| match Kind::chosen(&e.look, style) {
                    Some(kind) => kind == Kind::Fretted,
                    None => crate::fretted::is_fretted(part.instrument_at(e.time).id),
                });
                let lines = std::mem::take(&mut v.text_lines);
                v.text_lines = lines
                    .into_iter()
                    .map(|mut l| {
                        let t = v.events.get(l.start).map_or(Frac::ZERO, |e| e.time);
                        match l.role {
                            "sul" => l.label = fg::sul_label(&l.label, part.instrument_at(t), part.bowed_at(part.instrument_at(t), t).as_ref(), style),
                            "barre" => l.label = fg::barre_label(&l.label, style),
                            _ => {}
                        }
                        l
                    })
                    .collect();
            }
        }
    }
}

/// The open string that sounds `pitch` at `t`, if there is one.
fn open_string(fr: &Frets, t: Frac, pitch: Pitch) -> Option<u8> {
    let tuning = fr.tuning_at(t)?;
    let capo = fr.capo_at(t);
    (1..=tuning.len() as u8).find(|&s| tuning.semitones(Fretting { string: s, fret: 0 }, capo) == Some(pitch.semitones()))
}

/// The heads of one note or grace note of a voice: voice, event, grace.
type HeadsAt = (usize, usize, Option<usize>);

/// Choose strings and frets for every note and grace note of the voices of a
/// staff, together: no two notes sounding at once share a string, in one voice
/// or in two, unless they are the same pitch. Returns the notes that take the
/// string of a note another voice still holds: their voice, event and head.
pub(crate) fn assign_frets(voices: &mut [&mut Voice], fr: &Frets, prefs: FretPrefs, shape: &str) -> Vec<(usize, usize, usize)> {
    use crate::fretted::{FretNote, STAY};
    // How strongly each note wants to stay on the string of the one before:
    // a bend cannot leave it, a slide hardly, and hammer-ons and pull-offs
    // (slurs) are played on one string where the hand allows it.
    let mut follow: Vec<Vec<f64>> = vec![];
    for v in voices.iter_mut() {
        bend_frets(v);
        let mut f = vec![0.0f64; v.events.len()];
        for &(a, b) in &v.slurs {
            f[a + 1..=b].iter_mut().for_each(|f| *f = 1.0);
        }
        for ei in 1..v.events.len() {
            for (t, _) in &v.events[ei - 1].techniques {
                match t {
                    Technique::Bend { .. } => f[ei] = STAY,
                    Technique::Slide { .. } => f[ei] = f[ei].max(10.0),
                    _ => {}
                }
            }
        }
        follow.push(f);
    }
    // The moments to fret, in order: the graces of each time, then its notes
    // in all voices. A rhythmic slash has no pitch to play, so it neither
    // moves the hand nor takes a string.
    let mut moments: Vec<(Frac, Vec<HeadsAt>)> = vec![];
    let mut starts: Vec<(Frac, usize, usize)> = vec![];
    for (vi, v) in voices.iter().enumerate() {
        starts.extend(v.events.iter().enumerate().filter(|(_, e)| e.kind == EvKind::Note && fr.tuning_at(e.time).is_some()).map(|(ei, e)| (e.time, vi, ei)));
    }
    starts.sort();
    for now in starts.chunk_by(|a, b| a.0 == b.0) {
        for &(t, vi, ei) in now {
            moments.extend((0..voices[vi].events[ei].graces.len()).map(|gi| (t, vec![(vi, ei, Some(gi))])));
        }
        let main: Vec<HeadsAt> = now.iter().filter(|&&(_, vi, ei)| !voices[vi].events[ei].is_rhythmic_slash(shape)).map(|&(_, vi, ei)| (vi, ei, None)).collect();
        if !main.is_empty() {
            moments.push((now[0].0, main));
        }
    }
    let heads_at = |voices: &[&mut Voice], (vi, ei, gi): HeadsAt| -> Vec<(i32, Option<u8>)> {
        let e = &voices[vi].events[ei];
        let heads = gi.map_or(&e.heads, |gi| &e.graces[gi].heads);
        heads.iter().map(|h| (h.harm.as_ref().map_or(h.pitch, |m| m.finger()).semitones() - h.bent as i32, h.string)).collect()
    };
    // Each moment's notes, and which note every head is: heads of the same
    // pitch in different voices are one note on one string.
    let mut evs: Vec<FretEvent> = vec![];
    let mut heads_of: Vec<Vec<(HeadsAt, usize, usize)>> = vec![];
    let mut held: Vec<(usize, usize)> = vec![];
    for (t, struck) in &moments {
        held.retain(|&(vi, ei)| voices[vi].events[ei].end() > *t && !struck.iter().any(|s| s.0 == vi && s.2.is_none()));
        let mut notes: Vec<FretNote> = vec![];
        let mut heads: Vec<(HeadsAt, usize, usize)> = vec![];
        let before = heads_of.last();
        let all = struck.iter().map(|&at| (at, false)).chain(held.iter().map(|&(vi, ei)| ((vi, ei, None), true)));
        for (at, is_held) in all {
            let (vi, ei, gi) = at;
            let e = &voices[vi].events[ei];
            for (hi, (semitones, string)) in heads_at(voices, at).into_iter().enumerate() {
                // The note this one goes on from: itself when held, the
                // tied note, or the one a slur, slide or bend comes from.
                let note_of = |ei: usize, hi: usize| before.and_then(|b| b.iter().find(|h| h.0 == (vi, ei, None) && h.1 == hi)).map(|h| h.2);
                let from = if is_held {
                    note_of(ei, hi).map(|k| (k, STAY))
                } else if gi.is_none() && e.graces.is_empty() && ei > 0 {
                    let prev = &voices[vi].events[ei - 1];
                    let tied = prev.heads.iter().position(|p| p.tie && p.pitch.semitones() == e.heads[hi].pitch.semitones());
                    let tied = tied.and_then(|p| note_of(ei - 1, p)).map(|k| (k, STAY));
                    let follows = || note_of(ei - 1, hi).filter(|_| follow[vi][ei] > 0.0).map(|k| (k, follow[vi][ei]));
                    tied.or_else(follows)
                } else {
                    None
                };
                let same = heads.iter().map(|h| (h.0 .0, h.2)).find(|&(ov, k)| {
                    let n = &notes[k];
                    ov != vi && n.semitones == semitones && (n.string.is_none() || string.is_none() || n.string == string)
                });
                let k = match same {
                    Some((_, k)) => {
                        let n = &mut notes[k];
                        n.string = n.string.or(string);
                        n.from = [n.from, from].into_iter().flatten().max_by(|a, b| a.1.total_cmp(&b.1));
                        k
                    }
                    None => {
                        notes.push(FretNote { semitones, string, held: is_held, from });
                        notes.len() - 1
                    }
                };
                heads.push((at, hi, k));
            }
        }
        evs.push(FretEvent { notes, position: fr.position_at(*t), capo: fr.capo_at(*t) });
        heads_of.push(heads);
        held.extend(struck.iter().filter(|s| s.2.is_none()).map(|s| (s.0, s.1)));
    }
    // Runs with one tuning are assigned together.
    let tunings: Vec<Tuning> = moments.iter().filter_map(|m| fr.tuning_at(m.0)).collect();
    let mut taken = vec![];
    let mut start = 0;
    while start < evs.len() {
        let mut end = start + 1;
        while end < evs.len() && tunings[end] == tunings[start] {
            end += 1;
        }
        let res = crate::fretted::assign(&tunings[start], &evs[start..end], prefs);
        for (m, r) in (start..end).zip(res) {
            let struck = |at: &HeadsAt| moments[m].1.contains(at);
            for &(at, hi, k) in heads_of[m].iter().filter(|h| struck(&h.0)) {
                let (vi, ei, gi) = at;
                let e = &mut voices[vi].events[ei];
                match gi {
                    Some(gi) => e.graces[gi].heads[hi].fret = r[k],
                    None => e.heads[hi].fret = r[k],
                }
            }
            // A note on the string of one that is still held.
            for &((vi, ei, gi), hi, k) in heads_of[m].iter().filter(|h| struck(&h.0) && h.0 .2.is_none()) {
                debug_assert!(gi.is_none());
                let on = r[k].map(|f| f.string);
                let cuts = heads_of[m].iter().any(|h| !struck(&h.0) && h.2 != k && on.is_some() && voices[h.0 .0].events[h.0 .1].heads[h.1].fret.map(|f| f.string) == on);
                if cuts {
                    taken.push((vi, ei, hi));
                }
            }
        }
        start = end;
    }
    // A tied note stays on its string.
    for v in voices.iter_mut() {
        for ei in 1..v.events.len() {
            let (a, b) = v.events.split_at_mut(ei);
            let prev = &a[ei - 1];
            for h in &mut b[0].heads {
                if let Some(p) = prev.heads.iter().find(|p| p.tie && p.pitch.semitones() == h.pitch.semitones()) {
                    if p.fret.is_some() {
                        h.fret = p.fret;
                    }
                }
            }
        }
    }
    taken
}

/// Work out how far the string is bent at every note of `v`: up to the note
/// after a `#bend`, held over ties, and before a `#prebend` note is plucked.
fn bend_frets(v: &mut Voice) {
    for ei in 0..v.events.len() {
        let (before, rest) = v.events.split_at_mut(ei);
        let e = &mut rest[0];
        if e.kind != EvKind::Note {
            continue;
        }
        let prev = before.last().filter(|p| p.kind == EvKind::Note);
        let bends = prev.is_some_and(|p| p.techniques.iter().any(|t| matches!(t.0, Technique::Bend { .. })));
        let pre = e.techniques.iter().find_map(|t| if let Technique::PreBend { quarters, .. } = t.0 { Some(quarters / 2) } else { None });
        for (hi, h) in e.heads.iter_mut().enumerate() {
            let semis = h.pitch.semitones();
            let from = prev.and_then(|p| if bends { p.heads.get(hi) } else { p.heads.iter().find(|x| x.tie && x.pitch.semitones() == semis) });
            // A string bends only up from the fret it is held at.
            let up = from.map_or(0, |p| semis - (p.pitch.semitones() - p.bent as i32));
            h.bent = pre.unwrap_or(up.clamp(0, 12) as u8);
        }
    }
}

/// The notes that techniques add to a notation staff: the touched note of an
/// artificial harmonic, and the fretted note before a pre-bend.
fn add_technique_notes(v: &mut Voice) {
    for e in &mut v.events {
        crate::harmonics::add_touched(e);
        for (t, _) in e.techniques.clone() {
            match t {
                Technique::PreBend { quarters, .. } => {
                    let semis = quarters as i32 / 2;
                    let steps = (semis + 1) / 2;
                    let heads = e.heads.iter().map(|h| {
                        let p = h.pitch.transpose(Interval::new(-steps, -semis));
                        Head { pitch: p, written: p, tie: false, fingers: vec![], finger_src: vec![], force: false, ask_cautionary: false, written_accidental: false, ..h.clone() }
                    }).collect();
                    e.graces.push(GraceNote { heads, log: 3, slash: false, prebend: true, tweak: None });
                }
                _ => {}
            }
        }
    }
}

/// Warn about slides and bends with no note to go to, and bends below the
/// fret the string is held at.
fn check_techniques(cx: &mut Ctx, v: &Voice, fretted: bool) {
    for (ei, e) in v.events.iter().enumerate() {
        for (t, span) in e.techniques.iter().filter(|t| t.0.to_next()) {
            let bend = matches!(t, Technique::Bend { .. });
            let what = if bend { "bend" } else { "slide" };
            let Some(next) = v.events.get(ei + 1).filter(|n| n.kind == EvKind::Note) else {
                let help = if bend { "give the amount for a bend with no note after it: `#bend(1/2)`" } else { "slide away from a note with `#slide(out: down)`" };
                cx.warn(*span, format!("a {what} needs a note to go to")).code(W0024).label("no note comes after it").help(help);
                continue;
            };
            let below = |(a, b): (&Head, &Head)| b.pitch.semitones() < a.pitch.semitones() - a.bent as i32;
            if bend && fretted && e.heads.iter().zip(&next.heads).any(below) {
                cx.warn(*span, "a string cannot be bent below its fret").code(W0024).label("the next note is lower than the fretted one").help("use `#slide`, or start from a bent string with `#prebend`");
            }
        }
    }
}

/// Spell a MIDI semitone number with sharps or with flats.
pub(crate) fn spell_semitones(semis: i32, sharps: bool) -> Pitch {
    // (step, alter) per pitch class.
    const SHARP: [(u8, i8); 12] = [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (3, 0), (3, 1), (4, 0), (4, 1), (5, 0), (5, 1), (6, 0)];
    const FLAT: [(u8, i8); 12] = [(0, 0), (1, -1), (1, 0), (2, -1), (2, 0), (3, 0), (4, -1), (4, 0), (5, -1), (5, 0), (6, -1), (6, 0)];
    let pc = semis.rem_euclid(12) as usize;
    let (step, alter) = if sharps { SHARP[pc] } else { FLAT[pc] };
    Pitch::new(step, alter, (semis.div_euclid(12) - 1) as i8)
}

/// How long the accidental is after the letter that `text` starts with, as the
/// parser reads it.
fn accidental_len(text: &str) -> usize {
    let b = text.as_bytes();
    let mut len = 0;
    while let Some(&c) = b.get(1 + len) {
        let word = |i: usize| b.get(i).is_some_and(|c| c.is_ascii_alphabetic());
        let command = c == b'#' && (word(2 + len) || b.get(2 + len) == Some(&b'<') || matches!(b.get(2 + len), Some(b'>' | b'!')) && b.get(3 + len) == Some(&b'@'));
        if !matches!(c, b's' | b'f' | b'#' | b'x' | b'b' | b'n') || command {
            break;
        }
        len += 1;
    }
    len
}

/// What a voice's next note is read from: the nearest of its octaves.
#[derive(Clone, Copy, Debug)]
struct Near {
    /// The note before, or for the first note the middle line of the clef.
    prev: Pitch,
    /// The time the staff starts, or changes to an instrument that is read
    /// afresh, until the first note after it is read. A `#clef` at that time
    /// places that note.
    begins: Option<Frac>,
    /// Where the first note was read from before a `#clef` counted
    /// (`Options::legacy_octaves`).
    old: Pitch,
}

impl Near {
    fn first(at: Frac, reference: Pitch) -> Near {
        Near { prev: reference, begins: Some(at), old: reference }
    }
    fn note(p: Pitch) -> Near {
        Near { prev: p, begins: None, old: p }
    }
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

/// Tunings, capos and positions by instrument id.
pub type FretsById = Vec<(&'static str, Frets)>;

/// A `#instrument-change(…)` as written.
struct RawChange {
    time: Frac,
    id: String,
    name: Option<String>,
    short: Option<String>,
    staff: Option<ast::StaffChange>,
    /// The rules in music it is under.
    scope: u32,
    span: Span,
    tweak: Tw,
}

/// A hairpin before its end is known: whether it grows, where it is
/// written, its look and its adjustment.
type OpenHairpin = (bool, Span, Option<Box<ast::CrescSpec>>, Tw);

/// A `#sul`, `#barre` or technique line before its end is known.
#[derive(Clone)]
struct OpenLine {
    role: &'static str,
    label: String,
    scope: u32,
    /// The number of its first event.
    start: usize,
    /// The hand position before a barré.
    before: Option<Option<u8>>,
    span: Span,
    tweak: Tw,
}

struct VoiceBuilder<'a, 'b> {
    cx: &'a mut Ctx<'b>,
    tl: &'a mut Timeline,
    tk: &'a mut TimeKeys,
    time: Frac,
    last: ast::Duration,
    /// What the next note's octave is read from.
    near: Near,
    factor: Frac,
    voice: Voice,
    /// A chord symbol for the next event, and the rules in music it is under.
    pending_symbol: Option<(String, u32, Span, Tw)>,
    /// Numerals and figures written on notes: they become lines of their own.
    on_notes: Vec<OnNote>,
    /// Reading a system-wide line of symbols.
    system_symbols: bool,
    pending_slurs: Vec<(Option<String>, Span, Tw)>,
    pending_beam: bool,
    pending_beam_tweak: Tw,
    /// How the next item is adjusted.
    tweak_next: Tw,
    /// As `Staff::tweaks`: clefs, tunings and capos.
    staff_tweaks: Timed,
    pending_graces: Vec<GraceNote>,
    pending_cmds: Vec<(Command, Span, Tw)>,
    /// Commands for the next event (`#pedals`, `#levers`, `#manual`, `#drawbars`, `#stop-jamb`).
    next_cmds: Vec<(Command, Span, Tw)>,
    open_slurs: Vec<(Option<String>, usize, Span, Tw)>,
    /// Open hairpins by name (`None` = the unnamed one).
    open_hairpins: OpenSpans<OpenHairpin>,
    /// Open lines by name; lines over bracketed music have names of their own.
    open_lines_by_name: OpenSpans<(ast::LineSpec, Span, Tw)>,
    /// `#line(…)[ … ]` met before its first event: it starts at the next one.
    pending_lines: Vec<(Option<String>, ast::LineSpec, Span, Tw)>,
    /// `#dynamics[ … ]` lines and the further voices of `#voices[ … ][ … ]`
    /// met in this voice, each to be built from where it was written.
    lines: Vec<(Lane, Vec<Item>)>,
    clefs: Vec<(Frac, ClefKind)>,
    /// Where each of `clefs` is written.
    clef_spans: Vec<(Frac, Span)>,
    /// As `Staff::clefs_by_hand`.
    clefs_by_hand: Vec<(Frac, bool)>,
    bars: Vec<(Frac, BarType, Span)>,
    ottava: i8,
    ottava_by_hand: Option<bool>,
    ottava_span: Span,
    auto_beam: bool,
    beat_groups: BeamGroups,
    part_name: String,
    /// The `#global[ … ]` timeline: text written here is system text.
    global: bool,
    /// The label of the part being built.
    handle: String,
    cues: Vec<CueReq>,
    /// Tunings, capos and positions so far of the player's fretted and bowed
    /// instruments, by instrument id: each keeps its own.
    frets: FretsById,
    /// The player's instruments, each from when it is taken up, as far as
    /// they are known: the first voice of the first staff says.
    insts: Vec<(Frac, &'static Instrument)>,
    /// Which of the part's staves this is.
    staff_index: usize,
    /// This voice settles the player's instruments for the others.
    leads: bool,
    /// How many of `insts` before now needed notes read afresh, as at the
    /// start of a part (see `follow_instrument`).
    read_afresh: usize,
    /// `#tab(show: …, rhythms: …)`.
    tab_show: Option<String>,
    tab_rhythms: Option<String>,
    /// `#instrument-change(…)`s read in this voice.
    inst_changes: Vec<RawChange>,
    /// Texts for the next note (`#position(3)`).
    pending_texts: Vec<Markup>,
    /// Texts attached to a start repeat, for the next event, and the time of it.
    pending_bar_texts: Vec<(Frac, Markup)>,
    /// When the last barline written is.
    last_bar: Frac,
    /// Open `#sul`/`#barre` lines.
    open_lines: Vec<OpenLine>,
    /// How notes look from here on (`#set noteheads(…)` in music).
    look: ast::Look,
    /// The rules in music the notes are under, innermost last.
    scopes: Vec<u32>,
    /// The rules in music the `#ottava` in effect is under.
    ottava_scope: u32,
    /// Open `#count[ … ]`s.
    open_counts: Vec<BarCount>,
    /// The heads of the last note or chord, for a bare duration (`a4 8`)
    /// to repeat.
    last_heads: Vec<Head>,
    /// What a bare duration repeats: the last note or chord (`Note`), rest
    /// (`Rest`, after `r` or `R`), spacer (`Skip`) or rhythm slash (`Slash`).
    repeat_kind: Option<EvKind>,
    /// `#divisi` passages read in this voice, numbered from `divisi_base`.
    divisi: Vec<DivisiSrc>,
    divisi_base: usize,
    /// Inside a `#divisi` (a divisi in it is drawn as voices).
    divisi_depth: u32,
    /// This is one of the staff's own voices (not a further voice of
    /// `#voices` or a division).
    main_lane: bool,
    /// `#ossia`s read in this voice, numbered from `ossia_base`.
    ossias: Vec<OssiaSrc>,
    ossia_base: usize,
    /// Start and end of the first voice of each `#voices` and `#divisi` read.
    voice_blocks: Vec<(Frac, Frac)>,
    /// Events (by number) that take their length from the bar or beat, not
    /// from a written value: `R`, `S`, bar repeats, automatic slashes and
    /// the wait for another part's cadenza. No tuplet counts them. In order.
    off_grid: Vec<usize>,
    /// Inside a `#cadenza[ … ]`, where there is no meter and nothing waits.
    in_cadenza: bool,
}

impl<'a, 'b> VoiceBuilder<'a, 'b> {
    /// The instrument in the player's hands now.
    fn instrument(&self) -> Option<&'static Instrument> {
        self.insts.iter().rev().find(|i| i.0 <= self.time).or(self.insts.first()).map(|i| i.1)
    }
    fn fretted(&self) -> bool {
        self.instrument().is_some_and(|i| crate::fretted::is_fretted(i.id))
    }
    /// The tunings and capos of the instrument in hand, if it is fretted.
    fn frets(&self) -> Option<&Frets> {
        let id = self.instrument()?.id;
        self.frets.iter().find(|f| f.0 == id && crate::fretted::is_fretted(id)).map(|f| &f.1)
    }
    fn frets_mut(&mut self) -> Option<&mut Frets> {
        self.strings_mut().filter(|f| f.0).map(|f| f.1)
    }
    /// The tunings of the instrument in hand, fretted (`true`) or bowed.
    fn strings_mut(&mut self) -> Option<(bool, &mut Frets)> {
        let id = self.instrument()?.id;
        self.frets.iter_mut().find(|f| f.0 == id).map(|f| (crate::fretted::is_fretted(id), &mut f.1))
    }
    /// Take up instrument `id` now. Voices built later know of it.
    fn take_up(&mut self, id: &str, span: Span) {
        let Some(new) = instruments::lookup(id) else { return };
        add_frets(&mut self.frets, new);
        if self.time.is_zero() && self.leads {
            // Before any music: the player starts on it.
            self.insts = vec![(Frac::ZERO, new)];
            self.near = Near::first(Frac::ZERO, new.reference_pitch(self.staff_index));
        }
        if self.insts.iter().any(|i| i.0 == self.time) {
            return;
        }
        let read_afresh = self.instrument().is_some_and(|old| reads_afresh(old, new));
        if read_afresh && !self.leads && !self.insts.is_empty() {
            self.cx
                .error(span, format!("the change to {} is not in the part's first voice", new.name))
                .code(E0114)
                .label("the other voices and staves were read without it")
                .help("write this `#instrument-change(…)` in the first voice of the part's first staff");
        }
        self.insts.push((self.time, new));
        self.insts.sort_by_key(|i| i.0);
    }
    /// The number of changes up to `t` after which notes are read afresh.
    fn afresh_until(&self, t: Frac) -> usize {
        self.insts.windows(2).filter(|w| w[1].0 <= t && reads_afresh(w[0].1, w[1].1)).count()
    }
    /// After a change to another kind of staff, the first note is read as at
    /// the start of a part for the new instrument.
    fn follow_instrument(&mut self) {
        let n = self.afresh_until(self.time);
        if n != self.read_afresh {
            self.read_afresh = n;
            let at = self.insts.windows(2).filter(|w| w[1].0 <= self.time && reads_afresh(w[0].1, w[1].1)).last().map_or(self.time, |w| w[1].0);
            if let Some(i) = self.instrument() {
                self.near = Near::first(at, i.reference_pitch(self.staff_index));
            }
        }
    }
    /// What the next note is read from. The first one is read from the clef
    /// the staff starts with, if one is written there.
    fn near(&mut self) -> Near {
        self.follow_instrument();
        if let (Some(at), Some(inst)) = (self.near.begins, self.instrument()) {
            let written = self.clef_spans.iter().any(|c| c.0 == at);
            if let Some((_, clef)) = self.clefs.iter().find(|c| written && c.0 == at && c.1.is_pitched()) {
                self.near.prev = inst.reference_in(*clef);
            }
        }
        self.near
    }

    /// The same for a voice that starts here. (Before, it did not follow a
    /// change of instrument at the same time.)
    fn near_for_another(&mut self) -> Near {
        let before = self.near;
        let now = self.near();
        Near { old: if before.begins == now.begins { now.old } else { before.old }, ..now }
    }

    fn heads(&mut self, specs: &[ast::PitchSpec]) -> Vec<Head> {
        let near = self.near();
        let mut heads = Vec::new();
        let mut reference = if self.cx.legacy_octaves { near.old } else { near.prev };
        for (i, spec) in specs.iter().enumerate() {
            if let Some(name) = &spec.drum {
                let lines = self.instrument().filter(|i| i.percussion).map_or(5, |i| i.staff_lines);
                if let Some(d) = instruments::lookup_drum(name, lines) {
                    let pos = if lines == 2 { d.pos * 2 } else { d.pos };
                    let p = Pitch::from_diatonic(34 + pos, 0);
                    heads.push(Head { pitch: p, written: p, pos, accidental: None, cautionary: false, natural_prefix: false, ask_cautionary: false, force: false, written_accidental: false, tie: spec.tie.is_some(), tie_tweak: spec.tie_tweak.clone(), head: d.head, string: None, fret: None, fingered: None, dead: false, finger_src: vec![], string_written: false, fingers: vec![], look: spec.look.clone(), acc: spec.acc.clone(), bent: 0, drum: Some(d.names[0]), harm: None, from_tab: false });
                    continue;
                }
            }
            if let Some(fret) = spec.tab {
                let string = spec.string.unwrap_or(1);
                let Some(p) = self.tab_pitch(fret, string, spec.span) else { continue };
                reference = p;
                if i == 0 {
                    self.near = Near::note(p);
                }
                let dead = fret.is_none();
                let head = if dead { Notehead::X } else { Notehead::Normal };
                heads.push(Head { pitch: p, written: p, pos: 0, accidental: None, cautionary: false, natural_prefix: false, ask_cautionary: false, force: false, written_accidental: false, tie: spec.tie.is_some(), tie_tweak: spec.tie_tweak.clone(), head, string: Some(string), fret: None, fingered: None, dead, finger_src: spec.fingering.clone(), string_written: true, fingers: vec![], look: spec.look.clone(), acc: spec.acc.clone(), bent: 0, drum: None, harm: None, from_tab: true });
                continue;
            }
            // Pitches follow the concert key: in D major `f` is F♯, `fn` F♮.
            let key_alter = self.tk.key_at(self.time).alter_for(spec.step);
            let alter = if self.cx.legacy_pitch {
                let old = spec.alter.unwrap_or(0);
                self.suggest_spelling(spec, old, key_alter);
                old
            } else {
                spec.alter.unwrap_or(key_alter)
            };
            // The old `n` always printed its natural.
            let force = spec.force_accidental || self.cx.legacy_pitch && spec.alter == Some(0);
            if key_alter != 0 && !self.global {
                self.cx.spellings.push((self.handle.clone(), self.time, spec.step, spec.alter, key_alter, spec.span));
            }
            let p = resolve_relative(reference, spec.step, alter, spec.octave_marks);
            reference = p;
            if i == 0 {
                self.near = Near::note(p);
                if self.cx.legacy_octaves {
                    self.suggest_octave(spec, near.prev, p);
                }
            }
            let bowed = self.instrument().is_some_and(|i| i.family == Family::Strings);
            if spec.string.is_some() && !self.fretted() && !bowed {
                {
                    let (n, name) = (spec.string.unwrap(), self.part_name.clone());
                    self.cx.warn(spec.span, format!("`s{n}` chooses a string, but {name} has no strings")).code(W0006).label("ignored");
                }
            }
            heads.push(Head { pitch: p, written: p, pos: 0, accidental: None, cautionary: false, natural_prefix: false, ask_cautionary: spec.cautionary, force, written_accidental: spec.alter == Some(key_alter) && !self.cx.legacy_pitch, tie: spec.tie.is_some(), tie_tweak: spec.tie_tweak.clone(), head: Notehead::Normal, string: spec.string, fret: None, fingered: None, dead: false, finger_src: spec.fingering.clone(), string_written: spec.string.is_some(), fingers: vec![], look: spec.look.clone(), acc: spec.acc.clone(), bent: 0, drum: None, harm: None, from_tab: false });
        }
        heads
    }

    /// `rastrum migrate`: the octave marks with which a note read from `near`
    /// is `p`, as a suggestion (`W0029`).
    fn suggest_octave(&mut self, spec: &ast::PitchSpec, near: Pitch, p: Pitch) {
        let (f, local) = self.cx.sources.local(spec.span.start);
        let text = &f.text[local..];
        let after = 1 + accidental_len(text);
        let start = after + text[after..].bytes().take_while(|b| matches!(b, b'!' | b'?')).count();
        let end = start + text[start..].bytes().take_while(|b| matches!(b, b'\'' | b',')).count();
        let marks = (p.diatonic() - resolve_relative(near, spec.step, 0, 0).diatonic()) / 7;
        let new = if marks < 0 { "," } else { "'" }.repeat(marks.unsigned_abs() as usize);
        // Given even when nothing changes, so that `rastrum migrate` sees
        // every place a note in a variable is played.
        let new = if marks == spec.octave_marks as i32 { text[start..end].to_string() } else { new };
        let span = Span { start: spec.span.start + start, end: spec.span.start + end };
        self.cx.warn(spec.span, "first note placed from the instrument's clef").code(W0029).suggest(span, new.clone(), format!("write `{}{new}`", &text[..start]));
    }

    /// `rastrum migrate`: the key-relative spelling of a note written with
    /// the old absolute accidentals, as a suggestion (`W0015`).
    fn suggest_spelling(&mut self, spec: &ast::PitchSpec, old: i8, key_alter: i8) {
        let (f, local) = self.cx.sources.local(spec.span.start);
        let text = &f.text[local..];
        let len = accidental_len(text);
        let written = &text[1..1 + len];
        let natural_mark = written.contains('n');
        // As it was written, if it was.
        let spell = |a: i8| if a != 0 && a == old { written.to_string() } else { crate::pitch::spell_alter(a) };
        // The old `n` always printed its natural.
        let bang = if natural_mark && !text[1 + len..].starts_with('!') { "!" } else { "" };
        // In this key: nothing where the key gives the alteration. In every
        // key: the alteration written out, for music (a variable) that is
        // played in several keys.
        let here = if old == key_alter { String::new() } else { spell(old) } + bang;
        let anywhere = spell(old) + bang;
        let span = Span { start: spec.span.start + 1, end: spec.span.start + 1 + len };
        let letter = &text[..1];
        // Given even when nothing changes, so that `rastrum migrate` sees every
        // key a note is played in.
        self.cx
            .warn(spec.span, "pitch written with absolute accidentals")
            .code(W0015)
            .suggest(span, here.clone(), format!("write `{letter}{here}`"))
            .suggest(span, anywhere.clone(), format!("or `{letter}{anywhere}`, the same in every key"));
    }

    /// The hand position from now on, on a fretted instrument.
    fn set_position(&mut self, p: Option<u8>) {
        let now = self.time;
        if let Some(f) = self.frets_mut() {
            f.positions.retain(|(t, _)| *t != now);
            f.positions.push((now, p));
        }
    }

    /// The sounding pitch of a tab note, spelled for the key.
    fn tab_pitch(&mut self, fret: Option<u8>, string: u8, span: Span) -> Option<Pitch> {
        let Some(frets) = self.frets() else {
            {
                let name = self.part_name.clone();
                self.cx.error(span, "tab notes need a fretted instrument").code(E0201).label(format!("{name} has no strings"));
            }
            return None;
        };
        let tuning = frets.tuning_at(self.time)?;
        let capo = frets.capo_at(self.time);
        if string as usize > tuning.len() {
            {
                let (name, n) = (self.part_name.clone(), tuning.len());
                self.cx.error(span, format!("there is no string {string}")).code(E0201).label(format!("{name} has {n} strings"));
            }
            return None;
        }
        let semis = tuning.semitones(Fretting { string, fret: fret.unwrap_or(0) }, capo)?;
        let physical = fret.unwrap_or(0) as i32 + capo.max(tuning.strings[string as usize - 1].first_fret) as i32;
        if physical > tuning.frets as i32 {
            {
                let (f, n) = (fret.unwrap_or(0), tuning.frets);
                self.cx.warn(span, format!("fret {f} is past the end of the fingerboard")).code(W0008).note(format!("the fingerboard has {n} frets"));
            }
        }
        let sharps = self.tk.key_at(self.time).fifths() >= 0;
        Some(spell_semitones(semis, sharps))
    }

    /// The rules in music in effect here (see [`ast::ScopeNode`]).
    fn scope(&self) -> u32 {
        self.scopes.last().copied().unwrap_or(0)
    }

    fn push_event(&mut self, mut ev: Event) {
        ev.look = self.look.clone();
        ev.stem = ev.look.stem.as_deref().filter(|_| !ev.look.stem_outside).and_then(Dir::named);
        ev.scope = self.scope();
        ev.ottava_scope = self.ottava_scope;
        ev.ottava = self.ottava;
        ev.ottava_by_hand = self.ottava_by_hand;
        ev.ottava_span = self.ottava_span;
        ev.auto_beam = self.auto_beam;
        ev.beat_groups = self.beat_groups.clone();
        if let Some((s, scope, sp, tw)) = self.pending_symbol.take() {
            if let Some(t) = tw {
                ev.adjust(Obj::Symbol(self.voice.symbols), &t);
            }
            ev.chord_symbol = Some(s);
            ev.chord_scope = scope;
            ev.chord_span = sp;
        }
        if self.pending_beam {
            ev.beam_start = true;
            self.pending_beam = false;
            if let Some(t) = self.pending_beam_tweak.take() {
                ev.adjust(Obj::Beam, &t);
            }
        }
        ev.graces = std::mem::take(&mut self.pending_graces);
        if matches!(ev.kind, EvKind::Note | EvKind::Rest | EvKind::Slash) {
            ev.texts.extend(std::mem::take(&mut self.pending_texts));
        }
        for (t, mut m) in std::mem::take(&mut self.pending_bar_texts) {
            m.bar = Some(ast::AtBar { after: t - ev.time, start: true });
            ev.texts.push(m);
        }
        let idx = self.voice.events.len();
        for (id, sp, tw) in std::mem::take(&mut self.pending_slurs) {
            self.open_slurs.push((id, idx, sp, tw));
        }
        for (id, spec, sp, tw) in std::mem::take(&mut self.pending_lines) {
            self.open_lines_by_name.open(id, idx, (spec, sp, tw));
        }
        for (cmd, span, tweak) in std::mem::take(&mut self.next_cmds) {
            match cmd {
                Command::Ottava(_) => {
                    if let Some(t) = &tweak {
                        ev.adjust(Obj::Ottava, t);
                    }
                }
                Command::TextHere(ms) => {
                    ev.texts.extend(ms.into_iter().map(|m| Markup { span: ast::Written(span), tweak: tweak.clone(), ..m }));
                    // A registration goes outside the other texts at its note.
                    ev.texts.sort_by_key(|m| m.role == "registration");
                }
                Command::Drawbars(d) => {
                    ev.drawbars.push(ast::DrawbarSpec { tweak, ..d });
                    ev.drawbar_spans.push(span);
                }
                Command::StopJamb(j) => ev.stop_jambs.push((ast::StopJambSpec { tweak, ..j }, span)),
                Command::Pedals(p) => {
                    let mut hp = HarpPedals { auto: p.auto, show: p.show, enclosure: p.enclosure, placement: p.placement, text: p.text, scope: p.scope, span, tweak, ..Default::default() };
                    for (step, alter) in p.pedals {
                        hp.pedals[step as usize] = Some(alter);
                    }
                    // Two at one time: the later wins, pedal by pedal.
                    if let Some(old) = ev.harp_pedals.take() {
                        for i in 0..7 {
                            if hp.pedals[i].is_none() {
                                hp.pedals[i] = old.pedals[i];
                            }
                        }
                    }
                    ev.harp_pedals = Some(hp);
                }
                Command::Levers(l) => {
                    let mut l = HarpLevers::new(l, span, tweak);
                    // Two at one time: the later wins, string by string.
                    if let Some(old) = ev.levers.take() {
                        l.over(old);
                    }
                    ev.levers = Some(l);
                }
                _ => {}
            }
        }
        self.time = ev.end();
        self.voice.events.push(ev);
        for (cmd, span, tweak) in std::mem::take(&mut self.pending_cmds) {
            self.attach(cmd, span, tweak);
        }
    }

    /// Push an event whose length comes from the bar or beat (see `off_grid`).
    fn push_off_grid(&mut self, ev: Event) {
        self.off_grid.push(self.voice.events.len());
        self.push_event(ev);
    }

    /// Divide the events from `first` on, the music of a `#tuplet`, into its
    /// tuplets. `self.factor` is the factor of the music around it.
    fn group_tuplets(&mut self, first: usize, num: u32, den: u32, unit: Option<ast::Duration>, span: Span, tweak: Tw) {
        let ratio = self.factor * Frac::new(den as i64, num as i64);
        let scale = if self.in_cadenza { Frac::int(1) } else { self.tk.scale_at(self.voice.events[first].time) };
        // What cannot be divided: a note or rest, or a whole tuplet inside this one.
        let mut runs: Vec<Vec<Atom>> = vec![vec![]];
        let mut i = first;
        while i < self.voice.events.len() {
            let e = &self.voice.events[i];
            if self.off_grid.binary_search(&i).is_ok() || e.dur.is_zero() {
                runs.push(vec![]);
                i += 1;
                continue;
            }
            // The outermost tuplet from here was added last.
            let mut inner = self.voice.tuplets.iter().rev().take_while(|t| t.first >= first);
            let last = inner.find(|t| t.first == i).map_or(i, |t| t.last);
            let end = self.voice.events[last].end();
            runs.last_mut().unwrap().push(Atom { first: i, last, written: (end - e.time - self.held(e.time, end)) / (ratio * scale) });
            i = last + 1;
        }
        let unit = unit.map_or_else(|| tuplet_unit(runs.iter().flatten(), den), |d| dur_value(d.log, d.dots));
        let len = unit * Frac::int(num as i64);
        for run in runs {
            let mut rest = &run[..];
            while !rest.is_empty() {
                let n = tuplet_atoms(rest, len);
                let (a, b) = (rest[0].first, rest[n - 1].last);
                rest = &rest[n..];
                // Spacers alone print nothing.
                if self.voice.events[a..=b].iter().all(|e| e.kind == EvKind::Skip) {
                    continue;
                }
                let ti = self.voice.tuplets.len();
                self.voice.tuplets.push(Tuplet { num, den, first: a, last: b, span, tweak: tweak.clone() });
                for e in &mut self.voice.events[a..=b] {
                    e.tuplet.get_or_insert(ti);
                }
            }
        }
    }

    fn duration(&mut self, d: Option<ast::Duration>) -> (u8, u8, Frac) {
        if let Some(d) = d {
            self.last = d;
        }
        let v = dur_value(self.last.log, self.last.dots) * self.factor * self.scale();
        (self.last.log, self.last.dots, v)
    }

    /// Score time per written time here.
    fn scale(&self) -> Frac {
        if self.in_cadenza { Frac::int(1) } else { self.tk.scale_at(self.time) }
    }

    /// A length of `v` from now, held through the cadenzas of other parts
    /// that start inside it.
    fn hold(&self, mut v: Frac) -> Frac {
        if !self.in_cadenza {
            for c in &self.tl.cadenzas {
                if c.start > self.time && c.start < self.time + v {
                    v = v + c.len;
                }
            }
        }
        v
    }

    /// How much of the time from `from` to `to` is held (see `hold`).
    fn held(&self, from: Frac, to: Frac) -> Frac {
        if self.in_cadenza {
            return Frac::ZERO;
        }
        self.tl.cadenzas.iter().filter(|c| c.start > from && c.start < to).fold(Frac::ZERO, |a, c| a + c.len)
    }

    /// Wait for a cadenza of another part that starts now: a bar rest under a
    /// pause where it is a bar of its own, else a gap in the bar.
    fn wait(&mut self) {
        if self.in_cadenza {
            return;
        }
        let Some(c) = self.tl.cadenza_at(self.time).cloned() else { return };
        let rest = self.main_lane && self.bar_bounds(self.time).0 == self.time;
        let mut ev = Event::new(self.time, c.len, 1, 0, if rest { EvKind::MeasureRest } else { EvKind::Skip }, c.span);
        if rest {
            if c.spec.pause {
                ev.arts.push(Articulation::Fermata);
            }
            if self.cx.part_score && !c.spec.label.is_empty() {
                ev.texts.push(Markup { text: c.spec.label.clone(), placement: ast::Placement::Above, span: ast::Written(c.span), ..Markup::default() });
            }
        }
        self.push_off_grid(ev);
    }

    /// Whether `item` belongs to the music after a barline here, so that a
    /// cadenza of another part comes before it.
    fn waits_for_cadenza(item: &Item) -> bool {
        match item {
            // What closes or marks the note before.
            Item::Bar { .. } | Item::SlurEnd { .. } | Item::BeamEnd | Item::Tie { .. } | Item::SlurStart { postfix: true, .. } | Item::BeamStart { postfix: true } => false,
            // These wait inside, or are the cadenza.
            Item::Cadenza { .. } | Item::Voices { .. } | Item::Divisi { .. } | Item::Only { .. } | Item::DynamicsLine { .. } | Item::ChordsLine { .. } => false,
            Item::Cmd { cmd, .. } => matches!(
                cmd,
                Command::Key { .. }
                    | Command::KeyNone
                    | Command::Time(_)
                    | Command::Clef(_)
                    | Command::Tempo(_)
                    | Command::Partial(_)
                    | Command::BarLength(..)
                    | Command::Rehearsal { .. }
                    | Command::Segno
                    | Command::Coda
                    | Command::Volta(_)
                    | Command::Ottava(_)
                    | Command::OttavaAuto
                    | Command::Tuning { .. }
                    | Command::Capo(_)
                    | Command::Position(_)
                    | Command::PositionMark { .. }
                    | Command::LineStart { .. }
                    | Command::LineOpen { here: true, .. }
                    | Command::CountStart { .. }
                    | Command::ChangeInstrument { .. }
                    | Command::Pedals(_)
                    | Command::Levers(_)
                    | Command::Extension(_)
                    | Command::Drawbars(_)
                    | Command::StopJamb(_)
                    | Command::TextHere(_)
            ),
            _ => true,
        }
    }

    /// Whether the next music in `items` is a cadenza of this voice's own.
    fn cadenza_next(items: &[Item]) -> Option<bool> {
        items.iter().find_map(|i| match i {
            Item::Cadenza { .. } => Some(true),
            Item::Voices { .. } | Item::Divisi { .. } | Item::Cue { .. } => i.blocks().first().and_then(|b| Self::cadenza_next(b)),
            Item::Note { .. }
            | Item::Chord { .. }
            | Item::Repeat { .. }
            | Item::Rest { .. }
            | Item::Skip { .. }
            | Item::MeasureRest { .. }
            | Item::MeasureSkip { .. }
            | Item::BarRepeat { .. }
            | Item::Slash { .. }
            | Item::Slashes { .. }
            | Item::Tuplet { .. } => Some(false),
            _ => None,
        })
    }

    /// The start and length of the bar that holds time `t` (in this voice's
    /// meters, as `compute_bars` makes them).
    fn bar_bounds(&self, t: Frac) -> (Frac, Frac) {
        let mut start = Frac::ZERO;
        for _ in 0..100_000 {
            let mut len = self.tk.bar_len_at(start, self.tl);
            if let Some((ct, _)) = self.tk.times.iter().find(|(ct, _)| *ct > start && *ct < start + len) {
                len = *ct - start;
            }
            if len <= Frac::ZERO || start + len > t {
                return (start, len);
            }
            start = start + len;
        }
        (start, Frac::ZERO)
    }

    /// The length from now to the next beat of the bar, as a note value.
    fn to_next_beat(&self) -> (u8, u8, Frac) {
        if self.in_cadenza {
            return (3, 0, Frac::new(1, 4));
        }
        let (start, len) = self.bar_bounds(self.time);
        let scale = self.tk.scale_at(start);
        // The meter stops during a cadenza inside the bar.
        let stopped = |to: Frac| self.tl.cadenzas.iter().filter(|c| c.start > start && c.start < to).fold(Frac::ZERO, |a, c| a + c.len);
        let off = self.time - start - stopped(self.time);
        let len = len - stopped(start + len);
        let pickup = self.tl.partial.is_some() && start.is_zero() || self.tk.lens.iter().any(|l| l.0 == start && !l.2);
        let sig = self.tk.time_at(start);
        // A pickup bar's beats are the last ones of a full bar.
        let shift = if pickup { sig.len() * scale - len } else { Frac::ZERO };
        // A bar longer than its meter goes on with the same beats.
        let bar = sig.len() * scale;
        let cycle = bar * Frac::int((off + shift).floor_div(bar));
        let next = sig.beats().into_iter().map(|b| b * scale + cycle - shift).find(|&b| b > off);
        let end = if len > Frac::ZERO { next.map_or(len, |b| b.min(len)) } else { next.unwrap_or(off) };
        let v = if end > off { end - off } else { bar / Frac::int(sig.beats().len().max(1) as i64) };
        let (log, dots, _) = decompose(v / scale).first().copied().unwrap_or((3, 0, v));
        (log, dots, self.hold(v))
    }

    /// `#bar-repeat(bars, times: n)`: `bars × times` bars, each one bar of a
    /// repeat sign.
    fn bar_repeat(&mut self, bars: u32, times: u32, span: Span, tweak: Tw) {
        let (start, len) = self.bar_bounds(self.time);
        if self.time != start {
            let rest = start + len - self.time;
            self.cx
                .warn(span, "a bar repeat starts at a barline")
                .code(W0017)
                .label("in the middle of a bar")
                .help("fill the bar first, or put the bar repeat after the next `|`");
            self.push_off_grid(Event::new(self.time, rest, 1, 0, EvKind::Skip, span));
        }
        let before = self.voice.events.iter().filter(|e| e.kind != EvKind::Skip || e.chord_symbol.is_some()).map(|e| e.time).min();
        let first_bar = before.map(|t| self.bar_bounds(t).0);
        let mut full = 0;
        if let Some(fb) = first_bar {
            let mut t = fb;
            while t < self.time && full < bars {
                t = t + self.tk.bar_len_at(t, self.tl);
                full += 1;
            }
        }
        if full < bars {
            let what = if bars == 1 { "a bar".to_string() } else { format!("{bars} bars") };
            self.cx
                .warn(span, format!("nothing to repeat: {what} of music must come before it"))
                .code(W0017)
                .label(if full == 0 { "no music before it".to_string() } else { format!("only {full} bar{} before it", if full == 1 { "" } else { "s" }) });
        }
        // Continue the numbering of a run of the same sign.
        let mut run = match self.voice.events.last() {
            Some(e) if e.end() == self.time => match e.kind {
                EvKind::BarRepeat { bars: b, index, run } if b == bars && index + 1 == bars => run,
                _ => 0,
            },
            _ => 0,
        };
        for _ in 0..times {
            run += 1;
            for index in 0..bars {
                self.wait();
                let len = self.bar_bounds(self.time).1;
                let mut ev = Event::new(self.time, len, 1, 0, EvKind::BarRepeat { bars, index, run }, span);
                if let Some(t) = &tweak {
                    ev.adjust(Obj::Event, t);
                }
                self.push_off_grid(ev);
            }
        }
    }

    /// Attach a post-event command to the most recent event.
    fn attach(&mut self, cmd: Command, span: Span, tweak: Tw) {
        let cmd = match cmd {
            // A text at a barline needs no event before it, unless it is for
            // the staff and the bar that ends there.
            Command::Markup(m) if m.bar.is_some_and(|b| b.start || self.global || m.system == Some(true)) => {
                let m = Markup { span: ast::Written(span), tweak, ..m };
                if self.global || m.system == Some(true) {
                    self.tl.marks.push((self.last_bar, Mark::Text(m), span));
                } else {
                    self.pending_bar_texts.push((self.last_bar, m));
                }
                return;
            }
            cmd => cmd,
        };
        let Some(idx) = self.voice.events.len().checked_sub(1) else {
            self.pending_cmds.push((cmd, span, tweak));
            return;
        };
        if let Command::Adjust { what, tweak } = cmd {
            self.adjust_last(what, &tweak);
            return;
        }
        let inst = self.instrument().map(|i| i.id);
        let ev = &mut self.voice.events[idx];
        // What the adjustment of a mark without a record of its own is for.
        let obj = match &cmd {
            Command::Dynamic(d) => crate::commands::DYNAMICS.iter().find(|n| *n == d).map(|n| Obj::Dynamic(n)),
            Command::Articulation(a) => Some(Obj::Art(*a)),
            Command::Trill(_) => Some(Obj::Art(Articulation::Trill)),
            Command::Technique(_) => Some(Obj::Technique(ev.techniques.len())),
            Command::Pedal | Command::PedalUp => Some(Obj::Pedal),
            _ => None,
        };
        if let (Some(obj), Some(t)) = (obj, &tweak) {
            ev.adjust(obj, t);
        }
        match cmd {
            Command::Dynamic(d) => {
                ev.dynamics.push(d);
                ev.dynamic_spans.push(span);
                // A dynamic ends the unnamed hairpin only; named ones need `\!@name`.
                if let Some((start, (cresc, hs, look, tweak))) = self.take_hairpin(&None) {
                    if start < idx {
                        self.voice.hairpins.push(Hairpin { start, end: idx, cresc, span: hs, look, tweak });
                    }
                }
            }
            Command::Articulation(a) => ev.arts.push(a),
            Command::Technique(t) => {
                if ev.kind != EvKind::Note {
                    self.cx.warn(span, "a playing technique needs a note").code(W0024).label("on a rest");
                    return;
                }
                ev.techniques.push((t, span));
            }
            Command::NoteLine { role, label, scope } => {
                if ev.kind != EvKind::Note {
                    self.cx.warn(span, "a playing technique needs a note").code(W0024).label("on a rest");
                } else {
                    self.voice.text_lines.push(TextLine { start: idx, end: idx, role, label, scope, span, tweak });
                }
            }
            Command::Trill(alter) => {
                if !ev.arts.contains(&Articulation::Trill) {
                    ev.arts.push(Articulation::Trill);
                }
                // The upper note is the next step above the highest note.
                if let Some(top) = ev.heads.iter().max_by_key(|h| h.pitch.diatonic()) {
                    ev.trill_upper = Some(Pitch::from_diatonic(top.pitch.diatonic() + 1, alter));
                }
            }
            Command::Markup(mut m) => {
                m.span = ast::Written(span);
                m.tweak = tweak;
                // System text goes on the timeline: once per system, in every part.
                if self.global && m.system == Some(false) {
                    self.cx.warn(span, "`system: false` has no effect here").code(W0006).note("text in `#global[ … ]` is always system text");
                }
                if self.global || m.system == Some(true) {
                    let t = ev.time;
                    self.tl.marks.push((t, Mark::Text(m), span));
                } else {
                    if let Some(b) = &mut m.bar {
                        b.after = self.last_bar - ev.time;
                    }
                    ev.texts.push(m);
                }
            }
            Command::Fingering(f) => {
                if ev.kind != EvKind::Note {
                    self.cx.warn(span, "a fingering needs a note").code(W0013).label("on a rest");
                } else {
                    // `-0` on a fretted note: play it on an open string if one sounds it.
                    if let (Some(frets), [h]) = (self.frets.iter().find(|f| Some(f.0) == inst).map(|f| &f.1), ev.heads.as_mut_slice()) {
                        let known = crate::fretted::is_fretted(inst.unwrap_or_default()) || !frets.tunings.is_empty();
                        if known && h.string.is_none() && !f.pluck && f.signs.first() == Some(&ast::FingerSign::Digits("0".into())) {
                            h.string = open_string(frets, ev.time, h.pitch);
                        }
                    }
                    ev.finger_src.push(ast::Fingering { tweak, ..f });
                }
            }
            Command::Notehead(look) => {
                for h in &mut ev.heads {
                    h.look = std::mem::take(&mut h.look).within(&look);
                }
                // A slash is all head.
                if ev.kind == EvKind::Slash {
                    let slash = Tweak { color: look.color.as_deref().and_then(crate::color::parse), ..Tweak::default() };
                    ev.adjust(Obj::Event, &slash.within(&look.tweak.map(|t| *t).unwrap_or_default()));
                }
            }
            Command::Hand { right, notes, scope } => {
                // `read_fingerings` prints it.
                let text = format!("{}{}", if right { "right" } else { "left" }, notes.map_or(String::new(), |n| format!(" {n}")));
                ev.texts.push(Markup { text, role: "hand", scope, span: ast::Written(span), tweak, ..Markup::default() });
            }
            Command::Pedal => (ev.pedal, ev.pedal_span) = (Some(true), span),
            Command::PedalUp => (ev.pedal, ev.pedal_span) = (Some(false), span),
            Command::NoBeam => ev.no_beam = true,
            Command::HairpinCresc(_) | Command::HairpinDim(_) | Command::Cresc { .. } => {
                let (cresc, id, look) = match cmd {
                    Command::HairpinCresc(id) => (true, id, None),
                    Command::HairpinDim(id) => (false, id, None),
                    Command::Cresc { cresc, id, spec } => (cresc, id, Some(spec)),
                    _ => unreachable!(),
                };
                // Starting a hairpin ends the open one with the same name.
                if let Some((start, (c, hs, lk, tw))) = self.open_hairpins.open(id, idx, (cresc, span, look, tweak)) {
                    if start < idx {
                        self.voice.hairpins.push(Hairpin { start, end: idx, cresc: c, span: hs, look: lk, tweak: tw });
                    }
                }
            }
            Command::HairpinEnd(id) => match self.open_hairpins.take(&id) {
                Some((start, (cresc, hs, look, tweak))) if start < idx => self.voice.hairpins.push(Hairpin { start, end: idx, cresc, span: hs, look, tweak }),
                Some((start, payload)) => {
                    // `\!` right after `\<` on the same note: end at the next note.
                    self.open_hairpins.open(id, start, payload);
                }
                None => {
                    let name = id.map(|i| format!("@{i}")).unwrap_or_default();
                    {
                        self.cx.warn(span, format!("`!{name}` ends no hairpin")).code(W0005).label("no hairpin with this name is open");
                    }
                }
            },
            Command::LineOpen { id, spec, here: false } => {
                // Like a hairpin: starting a line ends the open one with the same name.
                if let Some((start, (spec, ls, tweak))) = self.open_lines_by_name.open(id, idx, (spec, span, tweak)) {
                    self.voice.lines.push(Line { start, end: idx, spec, span: ls, tweak });
                }
            }
            Command::VLine(spec) => {
                if ev.kind != EvKind::Note {
                    self.cx.warn(span, "a vertical line needs a note or chord").code(W0013).label("on a rest");
                } else {
                    self.voice.vlines.push(VLine { at: idx, spec, span, tweak });
                }
            }
            _ => {}
        }
    }

    /// A symbol of a `#chords` line or its like, for the next spacer.
    fn symbol(&mut self, text: &str, span: Span, tweak: Tw) {
        if let Some((_, _, sp, _)) = &self.pending_symbol {
            self.cx
                .warn(*sp, "no spacer comes after this symbol, so the next one takes its place")
                .code(W0006)
                .secondary(span, "the next symbol")
                .help(format!("give each symbol its time: `{}`", self.voice.symbols.example()));
        }
        self.pending_symbol = Some((text.to_string(), self.scope(), span, tweak));
    }

    /// At the end of a line of spacers: a chord symbol or an unattached mark
    /// written after the last spacer (`#chords[ C 1 | G7 ]`,
    /// `#global[ s1 "attacca" ]`) goes where the line ends, on an empty
    /// spacer there.
    fn finish_line(&mut self) {
        if self.pending_symbol.is_some() || !self.pending_cmds.is_empty() {
            self.push_event(Event::new(self.time, Frac::ZERO, 1, 0, EvKind::Skip, Span::default()));
        }
    }

    /// Adjust `what` of the last event: of all the events that an item such
    /// as `R*4` made.
    fn adjust_last(&mut self, what: ast::Adjusted, tweak: &Tweak) {
        use ast::Adjusted;
        let Some(last) = self.voice.events.last() else { return };
        let (written, kind) = (last.span, last.kind);
        let fits = match what {
            Adjusted::Rest => matches!(kind, EvKind::Rest | EvKind::MeasureRest | EvKind::BarRepeat { .. }),
            Adjusted::Dots => matches!(kind, EvKind::Note | EvKind::Rest | EvKind::Slash),
            _ => matches!(kind, EvKind::Note | EvKind::Slash),
        };
        if !fits {
            return;
        }
        let n = self.voice.events.iter().rev().take_while(|e| e.span == written && e.kind == kind).count().max(1);
        let from = self.voice.events.len() - n;
        for ev in &mut self.voice.events[from..] {
            let obj = match what {
                Adjusted::Note | Adjusted::Rest => Obj::Event,
                Adjusted::Dots => Obj::Dots,
                Adjusted::Flag => Obj::Flag,
                Adjusted::Stem => Obj::Stem,
                Adjusted::Accidental => {
                    for h in &mut ev.heads {
                        h.acc = nest(h.acc.take(), Some(tweak));
                    }
                    continue;
                }
            };
            ev.adjust(obj, tweak);
            // `#note(stem: up)`, the innermost that says it.
            if what == Adjusted::Note {
                if let Some(d) = ev.tweak(Obj::Event).and_then(|t| t.opt("stem")).map(str::to_string) {
                    ev.stem = Dir::named(&d);
                    (ev.look.stem, ev.look.stem_outside) = (Some(d), false);
                }
            }
        }
    }

    fn take_hairpin(&mut self, id: &Option<String>) -> Option<(usize, OpenHairpin)> {
        self.open_hairpins.take(id)
    }

    /// `#endline` (or the end of `#line(…)[ … ]`): end the open line named
    /// `id` at the last event.
    fn close_line(&mut self, id: Option<String>, span: Span) {
        if let Some(i) = self.pending_lines.iter().rposition(|l| l.0 == id) {
            // A line over music with no events in it.
            self.pending_lines.remove(i);
            return;
        }
        let Some(end) = self.voice.events.len().checked_sub(1) else { return };
        match self.open_lines_by_name.take(&id) {
            Some((start, (spec, span, tweak))) => self.voice.lines.push(Line { start, end, spec, span, tweak }),
            None => {
                let name = id.map(|i| format!("@{i}")).unwrap_or_default();
                self.cx.warn(span, format!("`#endline{name}` ends no line")).code(W0005).label("no line with this name is open");
            }
        }
    }

    fn run(&mut self, items: &[Item]) {
        for (i, item) in items.iter().enumerate() {
            if self.tl.cadenza_at(self.time).is_some() && Self::waits_for_cadenza(item) && Self::cadenza_next(&items[i..]) != Some(true) {
                self.wait();
            }
            let tweak = self.tweak_next.take();
            match item {
                Item::Cmd { cmd: Command::TweakNext(t), .. } => self.tweak_next = Some(t.clone()),
                Item::Note { pitch, dur, arts, span } => {
                    let heads = self.heads(std::slice::from_ref(pitch));
                    self.last_heads = heads.clone();
                    self.repeat_kind = Some(EvKind::Note);
                    let (log, dots, v) = self.duration(*dur);
                    let mut ev = Event::new(self.time, self.hold(v), log, dots, EvKind::Note, *span);
                    ev.heads = heads;
                    ev.arts = arts.clone();
                    self.push_event(ev);
                }
                Item::Chord { pitches, dur, arts, span } => {
                    if pitches.is_empty() {
                        self.cx.warn(*span, "empty chord").code(W0007).label("left out");
                        continue;
                    }
                    let heads = self.heads(pitches);
                    // A repeat (`<c e~ g>4 8`) takes the pitches, not the ties.
                    self.last_heads = heads.iter().map(|h| Head { tie: false, tie_tweak: None, ..h.clone() }).collect();
                    self.repeat_kind = Some(EvKind::Note);
                    let (log, dots, v) = self.duration(*dur);
                    let mut ev = Event::new(self.time, self.hold(v), log, dots, EvKind::Note, *span);
                    ev.heads = heads;
                    ev.arts = arts.clone();
                    if let Some(t) = pitches.iter().find_map(|p| p.tie) {
                        ev.tie_span = t;
                    }
                    self.push_event(ev);
                }
                Item::Repeat { dur, arts, span } => {
                    let (log, dots, v) = self.duration(*dur);
                    let kind = match self.repeat_kind {
                        // A rest repeats as a rest, a full-bar rest too.
                        Some(EvKind::Rest | EvKind::MeasureRest) => EvKind::Rest,
                        Some(k @ (EvKind::Skip | EvKind::Slash)) => k,
                        Some(EvKind::Note) if !self.last_heads.is_empty() => EvKind::Note,
                        _ => {
                            self.cx
                                .error(*span, "nothing to repeat")
                                .code(E0119)
                                .label("a duration on its own repeats the last note, chord or rest")
                                .help("write the pitch: `a4 8` is a quarter A and an eighth A");
                            // Keep time as a spacer would.
                            self.push_event(Event::new(self.time, self.hold(v), log, dots, EvKind::Skip, *span));
                            continue;
                        }
                    };
                    let mut ev = Event::new(self.time, self.hold(v), log, dots, kind, *span);
                    if kind == EvKind::Note {
                        // The same pitches, without what was written on them
                        // alone: their fingerings, a forced or cautionary accidental.
                        ev.heads = self
                            .last_heads
                            .iter()
                            .map(|h| Head { force: false, ask_cautionary: false, written_accidental: false, finger_src: vec![], acc: None, look: ast::HeadLook { tweak: None, ..h.look.clone() }, ..h.clone() })
                            .collect();
                    }
                    if kind != EvKind::Skip {
                        ev.arts = arts.clone();
                    }
                    self.push_event(ev);
                }
                Item::Rest { dur, arts, span } => {
                    self.repeat_kind = Some(EvKind::Rest);
                    let (log, dots, v) = self.duration(*dur);
                    let mut ev = Event::new(self.time, self.hold(v), log, dots, EvKind::Rest, *span);
                    ev.arts = arts.clone();
                    self.push_event(ev);
                }
                Item::Skip { dur, count, span } => {
                    self.repeat_kind = Some(EvKind::Skip);
                    let (log, dots, v) = self.duration(*dur);
                    let v = self.hold(v * Frac::int(*count as i64));
                    let ev = Event::new(self.time, v, log, dots, EvKind::Skip, *span);
                    self.push_event(ev);
                }
                Item::MeasureRest { count, span } => {
                    self.repeat_kind = Some(EvKind::MeasureRest);
                    for _ in 0..*count {
                        if self.in_cadenza {
                            // No bars here: a rest as long as one of the meter.
                            for (log, dots, v) in decompose(self.tk.time_at(self.time).len()) {
                                self.push_off_grid(Event::new(self.time, v, log, dots, EvKind::Rest, *span));
                            }
                            continue;
                        }
                        self.wait();
                        let len = self.tk.bar_len_at(self.time, self.tl);
                        let ev = Event::new(self.time, len, 1, 0, EvKind::MeasureRest, *span);
                        self.push_off_grid(ev);
                    }
                }
                Item::MeasureSkip { count, span } => {
                    // One spacer over the bars, as `s1*4` is, so a mark on
                    // `S*4` goes at its start. Each bar has its own length,
                    // so meter changes are followed.
                    self.repeat_kind = Some(EvKind::Skip);
                    let mut len = Frac::ZERO;
                    for _ in 0..*count {
                        if self.in_cadenza {
                            len = len + self.tk.time_at(self.time).len();
                            continue;
                        }
                        // Over a cadenza of another part, and the bar after it.
                        if let Some(c) = self.tl.cadenza_at(self.time + len) {
                            len = len + c.len;
                        }
                        len = len + self.tk.bar_len_at(self.time + len, self.tl);
                    }
                    self.push_off_grid(Event::new(self.time, len, 1, 0, EvKind::Skip, *span));
                }
                Item::BarRepeat { bars, times, span } => self.bar_repeat(*bars, *times, *span, tweak),
                Item::Slash { dur, arts, span } => {
                    self.repeat_kind = Some(EvKind::Slash);
                    let (log, dots, v) = match dur {
                        Some(d) => (d.log, d.dots, self.hold(dur_value(d.log, d.dots) * self.factor * self.scale())),
                        None => self.to_next_beat(),
                    };
                    let mut ev = Event::new(self.time, v, log, dots, EvKind::Slash, *span);
                    ev.arts = arts.clone();
                    if dur.is_some() {
                        self.push_event(ev);
                    } else {
                        self.push_off_grid(ev);
                    }
                }
                Item::Slashes { bars, span } => {
                    let mut end = if self.in_cadenza {
                        self.time + self.tk.time_at(self.time).len() * Frac::int(*bars as i64)
                    } else {
                        let (start, len) = self.bar_bounds(self.time);
                        start + len
                    };
                    for _ in 1..*bars {
                        if self.in_cadenza {
                            break;
                        }
                        if let Some(c) = self.tl.cadenza_at(end) {
                            end = end + c.len;
                        }
                        end = end + self.tk.bar_len_at(end, self.tl);
                    }
                    while self.time < end {
                        self.wait();
                        let (log, dots, v) = self.to_next_beat();
                        let mut ev = Event::new(self.time, v, log, dots, EvKind::Slash, *span);
                        if let Some(t) = &tweak {
                            ev.adjust(Obj::Event, t);
                        }
                        self.push_off_grid(ev);
                    }
                }
                Item::Bar { kind, span } => {
                    self.bars.push((self.time, *kind, *span));
                    self.last_bar = self.time;
                    // `#barline(double, color: red) |`: the plain one adds nothing.
                    if tweak.is_some() {
                        set_tweak(&mut self.tl.tweaks, self.time, Obj::Barline, tweak);
                    }
                    if !self.in_cadenza && *kind != BarType::Dashed {
                        self.tk.barlines.push(self.time);
                    }
                }
                Item::Cadenza { spec, items, span } => {
                    let start = self.time;
                    let outer = std::mem::replace(&mut self.in_cadenza, true);
                    self.run(items);
                    self.in_cadenza = outer;
                    if outer {
                        continue;
                    }
                    let len = self.time - start;
                    if self.tl.surveying {
                        self.tl.found.push(Cadenza { start, len, spec: spec.clone(), span: *span });
                    }
                    // Another part's cadenza at the same time may be longer.
                    if let Some(rest) = self.tl.cadenza_at(start).map(|c| c.len - len).filter(|r| *r > Frac::ZERO) {
                        self.push_off_grid(Event::new(self.time, rest, 1, 0, EvKind::Skip, *span));
                    }
                }
                Item::DynamicsLine { place, items, span } => {
                    self.lines.push((Lane::Dynamics { at: self.time, place: *place, span: *span }, items.clone()));
                }
                Item::ChordsLine { kind, place, items, span } => {
                    self.lines.push((Lane::Symbols { kind: *kind, at: self.time, place: *place, span: *span }, items.clone()));
                }
                Item::Voices { voices, span } => {
                    // A block that is only `#dynamics[ … ]` lines is a dynamics
                    // voice; of the others, the first goes on in this voice and
                    // the rest start here.
                    let (at, near) = (self.time, self.near_for_another());
                    let only_lines = |v: &Vec<Item>| !v.is_empty() && v.iter().all(|i| matches!(i, Item::DynamicsLine { .. } | Item::ChordsLine { .. }));
                    let (lines, music): (Vec<&Vec<Item>>, Vec<&Vec<Item>>) = voices.iter().partition(|v| only_lines(v));
                    for v in lines {
                        for item in v {
                            match item {
                                Item::DynamicsLine { place, items, span } => self.lines.push((Lane::Dynamics { at, place: *place, span: *span }, items.clone())),
                                Item::ChordsLine { kind, place, items, span } => self.lines.push((Lane::Symbols { kind: *kind, at, place: *place, span: *span }, items.clone())),
                                _ => {}
                            }
                        }
                    }
                    // Each further voice takes its place in this block, after
                    // the place of the voice the block is in: a second
                    // `#voices` later in the bar starts a new voice, but its
                    // second voice is still the lower one.
                    let base = self.voice.slot.unwrap_or(0);
                    for (k, v) in music.iter().enumerate().skip(1) {
                        self.lines.push((Lane::Voice { at, near, look: self.look.clone(), scope: self.scope(), span: *span, divisi: None, slot: base + k }, (*v).clone()));
                    }
                    if let Some(first) = music.first() {
                        self.run(first);
                        self.voice_blocks.push((at, self.time));
                    }
                }
                Item::Ossia { spec, items, span } => {
                    // Its own voice from here, moved to its own staff later;
                    // this voice goes on as written.
                    let id = self.ossia_base + self.ossias.len();
                    self.ossias.push(OssiaSrc { start: self.time, end: self.time, spec: spec.clone(), clefs: vec![], span: *span });
                    let near = self.near_for_another();
                    self.lines.push((Lane::Ossia { at: self.time, near, look: self.look.clone(), scope: self.scope(), span: *span, id }, items.clone()));
                }
                Item::Divisi { spec, divisions, span } => {
                    // Each division after the first is a voice from here; the
                    // first goes on in this voice, as with `#voices`.
                    let (at, near) = (self.time, self.near_for_another());
                    let own = self.main_lane && self.divisi_depth == 0;
                    if !own {
                        self.cx.warn(*span, "a divisi inside another divisi or a further voice is drawn as voices").code(W0021).help("write the divisions of a section in one `#divisi` in its own music");
                    }
                    let id = self.divisi_base + self.divisi.len();
                    let base = self.voice.slot.unwrap_or(0);
                    for (k, v) in divisions.iter().enumerate().skip(1) {
                        self.lines.push((Lane::Voice { at, near, look: self.look.clone(), scope: self.scope(), span: *span, divisi: own.then_some((id, k)), slot: base + k }, v.clone()));
                    }
                    if own {
                        // Reserve the passage's number before reading the first
                        // division, so nested passages come after it.
                        self.divisi.push(DivisiSrc { start: at, end: at, divisions: divisions.len(), spec: spec.clone(), span: *span });
                    }
                    self.divisi_depth += 1;
                    self.run(&divisions[0]);
                    self.divisi_depth -= 1;
                    self.voice_blocks.push((at, self.time));
                    if own {
                        self.divisi[id - self.divisi_base].end = self.time;
                    }
                }
                Item::SlurStart { postfix: true, id, span } if !self.voice.events.is_empty() => {
                    self.open_slurs.push((id.clone(), self.voice.events.len() - 1, *span, tweak));
                }
                Item::SlurStart { id, span, .. } => self.pending_slurs.push((id.clone(), *span, tweak)),
                Item::SlurEnd { id, span: end_span } => {
                    // Close the most recent slur with the same name (unnamed slurs nest).
                    let found = self.open_slurs.iter().rposition(|s| &s.0 == id);
                    match (found, self.voice.events.len().checked_sub(1)) {
                        (Some(i), Some(e)) => {
                            let (_, s, sp, tw) = self.open_slurs.remove(i);
                            if s < e {
                                self.voice.slurs.push((s, e));
                                let ev = &mut self.voice.events[s];
                                if let Some(t) = tw {
                                    ev.adjust(Obj::Slur(ev.slur_spans.len()), &t);
                                }
                                ev.slur_spans.push(sp);
                            }
                        }
                        _ => {
                            let name = id.as_ref().map(|i| format!("@{i}")).unwrap_or_default();
                            {
                            let p = self.part_name.clone();
                            self.cx.warn(*end_span, format!("`){name}` without a matching `({name}` in {p}")).code(W0005);
                        }
                        }
                    }
                }
                Item::BeamStart { postfix: true } if !self.voice.events.is_empty() => {
                    self.voice.events.last_mut().unwrap().beam_start = true;
                }
                Item::BeamStart { .. } => (self.pending_beam, self.pending_beam_tweak) = (true, tweak),
                Item::BeamEnd => {
                    if let Some(e) = self.voice.events.last_mut() {
                        e.beam_end = true;
                    }
                }
                Item::Tie { span } => {
                    if let Some(e) = self.voice.events.last_mut() {
                        e.tie_span = *span;
                        if let Some(t) = &tweak {
                            e.adjust(Obj::Tie, t);
                        }
                        for h in &mut e.heads {
                            h.tie = true;
                        }
                    }
                }
                Item::ChordSymbol(s, sp) => self.symbol(s, *sp, tweak),
                Item::Symbol { kind, text, span } => {
                    if self.voice.symbols == *kind && (self.voice.chords.is_some() || self.system_symbols) {
                        self.symbol(text, *span, tweak);
                    } else if self.voice.chords.is_some() || self.system_symbols {
                        self.cx.error(*span, format!("`#{}` in {}", kind.single(), self.voice.symbols.a_line())).code(E0117).help(format!("it goes on a note, or in its own line, `{}`", kind.example()));
                    } else if let Some(e) = self.voice.events.last() {
                        let symbol = OnNote { kind: *kind, time: e.time, text: text.clone(), scope: self.scope(), span: *span, tweak };
                        self.on_notes.push(symbol);
                    } else {
                        self.cx.error(*span, format!("`#{}` has no note to go on", kind.single())).code(E0007).help(format!("write it after its note: `c4 {}`", kind.single_example()));
                    }
                }
                Item::Tuplet { num, den, unit, items, span } => {
                    if *num == 0 || *den == 0 {
                        self.cx.error(*span, "a tuplet's ratio cannot be zero").code(E0202);
                        continue;
                    }
                    let saved = self.factor;
                    self.factor = self.factor * Frac::new(*den as i64, *num as i64);
                    let first = self.voice.events.len();
                    self.run(items);
                    self.factor = saved;
                    if self.voice.events.len() > first {
                        self.group_tuplets(first, *num, *den, *unit, *span, tweak);
                    }
                }
                Item::Grace { items, slash } => {
                    let mut last = self.last_heads.clone();
                    let first = self.pending_graces.len();
                    for it in items {
                        if let (Item::Cmd { cmd, .. }, Some(g)) = (it, self.pending_graces[first..].last_mut()) {
                            g.adjust(cmd);
                        }
                        let (heads, d) = match it {
                            Item::Note { pitch, dur, .. } => (self.heads(std::slice::from_ref(pitch)), *dur),
                            Item::Chord { pitches, dur, .. } => (self.heads(pitches), *dur),
                            // `#grace[ c16 32 ]`: the grace note again.
                            Item::Repeat { dur, span, .. } => {
                                if last.is_empty() {
                                    self.cx.error(*span, "no note to repeat").code(E0119).label("a duration on its own repeats the last note");
                                    continue;
                                }
                                (last.iter().map(|h| Head { force: false, ask_cautionary: false, written_accidental: false, finger_src: vec![], acc: None, look: ast::HeadLook { tweak: None, ..h.look.clone() }, ..h.clone() }).collect(), *dur)
                            }
                            _ => continue,
                        };
                        last = heads.clone();
                        let log = d.map(|d| d.log).unwrap_or(4).max(3);
                        self.pending_graces.push(GraceNote { heads, log, slash: *slash, prebend: false, tweak: tweak.clone() });
                    }
                }
                Item::Cmd { cmd, span } => self.command(cmd.clone(), *span, tweak),
                // Attached to what comes next: the next spacer, or the line's end.
                Item::Unattached { cmd, span } => self.pending_cmds.push((cmd.clone(), *span, tweak)),
                Item::Only { parts, items, .. } => {
                    if *parts == self.cx.part_score {
                        self.run(items);
                    }
                }
                Item::Cue { cue, items, span } => {
                    let start = self.time;
                    self.run(items);
                    if cue.part == self.handle {
                        self.cx.error(cue.part_span, format!("a part cannot cue itself (`@{}`)", cue.part)).code(E0111);
                    } else if !self.cx.handles.contains(&cue.part) {
                        let near = closest(&cue.part, &self.cx.handles).map(str::to_string);
                        let all = self.cx.handles.join(", ");
                        let mut e = self.cx.error(cue.part_span, format!("no part is labelled `@{}`", cue.part)).code(E0108).label("unknown part");
                        if let Some(h) = near {
                            e = e.suggest(cue.part_span, format!("@{h}"), "a part with a similar label exists");
                        }
                        e.note(format!("the parts are: {all}"));
                    } else if self.time > start {
                        self.cues.push(CueReq { start, end: self.time, scope: self.scope(), spec: cue.clone(), span: *span, tweak });
                    } else {
                        self.cx.warn(*span, "an empty `#cue[…]` shows nothing").code(W0007).help("put the music it covers in the brackets, e.g. `#cue(@oboe)[R*2]`");
                    }
                }
            }
        }
    }

    /// Give the bar that starts now its own length.
    fn set_bar_length(&mut self, len: Frac, counted: bool, name: &str, span: Span) {
        if self.bar_bounds(self.time).0 != self.time {
            self.cx.warn(span, format!("`#{name}` has no effect here")).code(W0006).label("in the middle of a bar").help("write it at the start of the bar, after the `|`");
            return;
        }
        self.tk.lens.retain(|l| l.0 != self.time);
        self.tk.lens.push((self.time, len, counted));
    }

    fn command(&mut self, cmd: Command, span: Span, tweak: Tw) {
        let now = self.time;
        match cmd {
            Command::Look(look) => self.look = look,
            Command::RuleScope(_) | Command::RuleScopeEnd(_) => {
                match cmd {
                    Command::RuleScope(id) => self.scopes.push(id),
                    Command::RuleScopeEnd(n) => self.scopes.truncate(self.scopes.len().saturating_sub(n as usize)),
                    _ => {}
                }
                if self.global {
                    self.tl.scopes.push((self.time, self.scope()));
                }
            }
            Command::Key { tonic, mode } => {
                let k = Key { tonic: Pitch::new(tonic.step, tonic.absolute_alter(), 4), mode };
                self.tk.set_key(self.time, k);
                self.tk.written(self.time, true, span, tweak);
            }
            Command::KeyNone => {
                self.tk.set_key(self.time, Key::open());
                self.tk.written(self.time, true, span, tweak);
            }
            Command::Time(_) | Command::Partial(_) | Command::BarLength(..) if self.in_cadenza => {
                self.cx.warn(span, "a cadenza has no meter").code(W0006).label("left out").help("write it after the cadenza");
            }
            Command::Time(spec) => {
                self.tk.set_time(self.time, TimeSig::from_spec(&spec));
                self.tk.written(self.time, false, span, tweak);
            }
            Command::Clef(name) => {
                self.clefs_by_hand.retain(|(t, _)| *t != self.time);
                self.clefs_by_hand.push((self.time, name != "auto"));
                if let Some(c) = ClefKind::parse(&name) {
                    self.clefs.retain(|(t, _)| *t != self.time);
                    self.clefs.push((self.time, c));
                    self.clef_spans.retain(|(t, _)| *t != self.time);
                    self.clef_spans.push((self.time, span));
                    set_tweak(&mut self.staff_tweaks, now, Obj::Clef, tweak);
                }
            }
            Command::Tempo(t) => {
                self.tl.marks.push((self.time, Mark::Tempo(t), span));
                set_tweak(&mut self.tl.tweaks, now, Obj::Tempo, tweak);
            }
            Command::Partial(d) => {
                if self.time.is_zero() {
                    self.tl.partial = Some(dur_value(d.log, d.dots));
                } else {
                    self.set_bar_length(dur_value(d.log, d.dots), false, "partial", span);
                }
            }
            Command::BarLength(n, d) => self.set_bar_length(Frac::new(n as i64, d as i64), true, "bar-length", span),
            // Empty label = automatic; numbered once the bars are known.
            Command::Rehearsal { label, enclosure, scope } => {
                self.tl.marks.push((self.time, Mark::Rehearsal(label.clone().unwrap_or_default(), enclosure.clone(), scope), span));
                set_tweak(&mut self.tl.tweaks, now, Obj::Rehearsal, tweak);
            }
            Command::Segno => {
                self.tl.marks.push((self.time, Mark::Segno, span));
                set_tweak(&mut self.tl.tweaks, now, Obj::Segno, tweak);
            }
            Command::Coda => {
                self.tl.marks.push((self.time, Mark::Coda, span));
                set_tweak(&mut self.tl.tweaks, now, Obj::Coda, tweak);
            }
            Command::BarNumber => {
                let bar = self.bar_bounds(now).0;
                set_tweak(&mut self.tl.tweaks, bar, Obj::BarNumber, tweak);
            }
            Command::Break => self.tl.breaks.push((self.time, span)),
            Command::Volta(s) => {
                self.tl.voltas.push((self.time, s, self.scope(), span));
                set_tweak(&mut self.tl.tweaks, now, Obj::Volta, tweak);
            }
            Command::Ottava(n) => {
                (self.ottava, self.ottava_by_hand, self.ottava_span, self.ottava_scope) = (n, Some(true), span, self.scope());
                if tweak.is_some() {
                    self.next_cmds.push((cmd, span, tweak));
                }
            }
            Command::OttavaAuto => (self.ottava, self.ottava_by_hand, self.ottava_span, self.ottava_scope) = (0, Some(false), span, self.scope()),
            Command::AutoBeam(on) => self.auto_beam = on,
            Command::BeamGroups(g) => self.beat_groups = g,
            // Handled for the whole movement when the work is assembled.
            // `work` prints it, with its adjustment.
            Command::Attacca(_) => self.tweak_next = None,
            Command::Transpose(_) => {
                self.cx.warn(span, "`#transpose` has no effect here").code(W0006).help("put it at the top level of the file");
            }
            Command::Tab { show, rhythms } => {
                if !self.fretted() {
                    {
                    let p = self.part_name.clone();
                    self.cx.warn(span, "`#tab` applies to fretted instruments").code(W0006).label(format!("{p} is not one"));
                }
                }
                if show.is_some() {
                    self.tab_show = show;
                }
                if rhythms.is_some() {
                    self.tab_rhythms = rhythms;
                }
            }
            Command::Tuning { preset, strings, span: tspan } => {
                let Some((_, frets)) = self.strings_mut() else {
                    {
                        let p = self.part_name.clone();
                        self.cx.warn(span, "`#tuning` applies to fretted instruments and bowed strings").code(W0006).label(format!("{p} is not one"));
                    }
                    return;
                };
                let frets_n = frets.standard.as_ref().map(|t| t.frets).unwrap_or(24);
                let inst = self.instrument().map_or("", |i| i.id);
                let tuning = match (preset, strings) {
                    (_, Some(st)) => Tuning::parse(&st, frets_n).map_err(|e| format!("in `#tuning(strings: …)`: {e}")),
                    (Some(name), None) => crate::fretted::preset(inst, &name).ok_or_else(|| {
                        format!("no tuning called `{name}` for {}; the presets are: {}", self.part_name, crate::fretted::preset_names(inst).join(", "))
                    }),
                    _ => Err("expected a preset or strings".into()),
                };
                let tuning = tuning.and_then(|t| if t.extension.is_some() && inst != "double-bass" { Err(format!("only a double bass has an extension, and this is {}", self.part_name)) } else { Ok(t) });
                match tuning {
                    Ok(t) => {
                        let now = self.time;
                        let (_, frets) = self.strings_mut().unwrap();
                        frets.tunings.retain(|(tt, _)| *tt != now);
                        frets.tunings.push((now, t));
                        // In time order, whichever voice writes them.
                        frets.tunings.sort_by_key(|t| t.0);
                        frets.tuning_spans.retain(|(tt, _)| *tt != now);
                        frets.tuning_spans.push((now, span));
                        set_tweak(&mut self.staff_tweaks, now, Obj::Tuning, tweak);
                    }
                    Err(e) => {
                        self.cx.error(tspan, e).code(E0201);
                    }
                }
            }
            Command::Capo(n) => match (self.time, self.frets_mut()) {
                (now, Some(f)) => {
                    f.capos.retain(|(t, _)| *t != now);
                    f.capos.push((now, n));
                    // In time order, whichever voice writes them.
                    f.capos.sort_by_key(|c| c.0);
                    f.capo_spans.retain(|(t, _)| *t != now);
                    f.capo_spans.push((now, span));
                    set_tweak(&mut self.staff_tweaks, now, Obj::Capo, tweak);
                }
                (_, None) => {
                    let p = self.part_name.clone();
                    self.cx.warn(span, "`#capo` applies to fretted instruments").code(W0006).label(format!("{p} is not one"));
                }
            },
            Command::Pedals(_) | Command::Levers(_) | Command::TextHere(_) | Command::Drawbars(_) | Command::StopJamb(_) => self.next_cmds.push((cmd, span, tweak)),
            Command::ChangeInstrument { id, name, short, staff } => {
                self.take_up(&id, span);
                self.inst_changes.retain(|c| c.time != self.time);
                self.inst_changes.push(RawChange { time: self.time, id, name, short, staff, scope: self.scope(), span, tweak });
            }
            Command::Position(p) => {
                self.set_position(p);
            }
            Command::PositionMark { label, fret, scope } => {
                if fret.is_some() {
                    self.set_position(fret);
                }
                self.pending_texts.push(Markup { text: label, role: "position", placement: ast::Placement::Above, scope, span: ast::Written(span), tweak, ..Markup::default() });
            }
            Command::Extension(m) => self.pending_texts.push(Markup { span: ast::Written(span), tweak, ..m }),
            Command::LineStart { role, label, scope } => {
                let mut before = None;
                if role == "barre" {
                    if let Some(f) = self.frets() {
                        before = Some(f.position_at(self.time));
                        self.set_position(label.trim_start_matches('½').parse().ok());
                    } else {
                        let p = self.part_name.clone();
                        self.cx.warn(span, "`#barre` applies to fretted instruments").code(W0006).label(format!("{p} is not one"));
                    }
                }
                let first = self.voice.events.len();
                self.open_lines.push(OpenLine { role, label, scope, start: first, before, span, tweak });
            }
            Command::CountStart { every, from, parens, scope } => {
                self.open_counts.push(BarCount { start: self.time, end: self.time, every, from, parens, whole: None, scope, span, tweak });
            }
            Command::CountEnd => {
                if let Some(mut c) = self.open_counts.pop() {
                    c.end = self.time;
                    if c.end > c.start {
                        self.voice.counts.push(c);
                    }
                }
            }
            Command::LineOpen { id, spec, here: true } => self.pending_lines.push((id, spec, span, tweak)),
            Command::LineClose(id) => self.close_line(id, span),
            Command::LineEnd { role } => {
                if let Some(i) = self.open_lines.iter().rposition(|l| l.role == role) {
                    let OpenLine { role, label, scope, start, before, span: ls, tweak } = self.open_lines.remove(i);
                    let end = self.voice.events.len();
                    if end > start {
                        self.voice.text_lines.push(TextLine { start, end: end - 1, role, label, scope, span: ls, tweak });
                    }
                    if let Some(p) = before {
                        self.set_position(p);
                    }
                }
            }
            other => self.attach(other, span, tweak),
        }
    }
}

/// Say how `obj` at `t` is adjusted; what was said before is forgotten.
fn set_tweak(list: &mut Timed, t: Frac, obj: Obj, tweak: Tw) {
    list.retain(|x| (x.0, x.1) != (t, obj));
    if let Some(tw) = tweak {
        list.push((t, obj, *tw));
    }
}

/// Where a voice of a staff comes from.
#[derive(Clone)]
enum Lane {
    /// One of the staff's own voices.
    Main,
    /// A voice of `#voices[ … ][ … ]` after the first, from time `at`, its
    /// relative pitches continuing from `near`; or a division of a
    /// `#divisi` after the first (`divisi`: the passage and division).
    Voice { at: Frac, near: Near, look: ast::Look, scope: u32, span: Span, divisi: Option<(usize, usize)>, slot: usize },
    /// The music of an `#ossia` from time `at` (its number in the staff).
    Ossia { at: Frac, near: Near, look: ast::Look, scope: u32, span: Span, id: usize },
    /// A `#dynamics[ … ]` line from time `at`.
    Dynamics { at: Frac, place: ast::DynPlace, span: Span },
    /// A `#chords[ … ]`, `#numerals[ … ]` or `#figured-bass[ … ]` line from
    /// time `at`.
    Symbols { kind: SymbolKind, at: Frac, place: Option<bool>, span: Span },
}

/// A numeral or figures written on a note, `c4 #numeral[V7]`.
struct OnNote {
    kind: SymbolKind,
    time: Frac,
    text: String,
    scope: u32,
    span: Span,
    tweak: Tw,
}

/// The lines that symbols written on the notes of a staff make, one of each
/// kind.
fn lines_on_notes(mut symbols: Vec<OnNote>, style: &Style) -> Vec<Voice> {
    symbols.sort_by_key(|s| (s.kind, s.time));
    // Two voices may name the same chord at once.
    symbols.dedup_by(|b, a| (a.kind, a.time, &a.text) == (b.kind, b.time, &b.text));
    let mut out: Vec<Voice> = vec![];
    for s in symbols {
        if out.last().is_none_or(|v| v.symbols != s.kind) {
            out.push(Voice { chords: Some(style.symbols_above(s.kind)), symbols: s.kind, ..Voice::default() });
        }
        let Some(v) = out.last_mut() else { continue };
        let from = v.events.last().map_or(Frac::ZERO, |e| e.time);
        match v.events.last_mut() {
            Some(e) => e.dur = s.time - from,
            None if s.time > Frac::ZERO => v.events.push(Event::new(Frac::ZERO, s.time, 0, 0, EvKind::Skip, s.span)),
            None => {}
        }
        let mut e = Event::new(s.time, Frac::ZERO, 1, 0, EvKind::Skip, s.span);
        (e.chord_symbol, e.chord_span, e.chord_scope, e.scope) = (Some(s.text), s.span, s.scope, s.scope);
        if let Some(t) = &s.tweak {
            e.adjust(Obj::Symbol(s.kind), t);
        }
        v.events.push(e);
    }
    out
}

fn new_builder<'a, 'b>(cx: &'a mut Ctx<'b>, tl: &'a mut Timeline, tk: &'a mut TimeKeys, reference: Pitch, part_name: String) -> VoiceBuilder<'a, 'b> {
    VoiceBuilder {
        cx,
        tl,
        tk,
        time: Frac::ZERO,
        last: ast::Duration { log: 3, dots: 0 },
        near: Near::first(Frac::ZERO, reference),
        factor: Frac::int(1),
        voice: Voice::default(),
        pending_symbol: None,
        on_notes: vec![],
        system_symbols: false,
        pending_slurs: vec![],
        pending_beam: false,
        pending_beam_tweak: None,
        tweak_next: None,
        staff_tweaks: vec![],
        pending_graces: vec![],
        pending_cmds: vec![],
        next_cmds: vec![],
        open_slurs: vec![],
        open_hairpins: OpenSpans::default(),
        open_lines_by_name: OpenSpans::default(),
        pending_lines: vec![],
        lines: vec![],
        clefs: vec![],
        clef_spans: vec![],
        clefs_by_hand: vec![],
        bars: vec![],
        ottava: 0,
        ottava_by_hand: None,
        ottava_span: Span::default(),
        auto_beam: true,
        beat_groups: BeamGroups::default(),
        part_name,
        global: false,
        handle: String::new(),
        cues: vec![],
        frets: vec![],
        insts: vec![],
        staff_index: 0,
        leads: true,
        read_afresh: 0,
        tab_show: None,
        tab_rhythms: None,
        inst_changes: vec![],
        pending_texts: vec![],
        pending_bar_texts: vec![],
        last_bar: Frac::ZERO,
        open_lines: vec![],
        look: ast::Look::default(),
        scopes: vec![],
        ottava_scope: 0,
        open_counts: vec![],
        last_heads: vec![],
        repeat_kind: None,
        divisi: vec![],
        divisi_base: 0,
        divisi_depth: 0,
        main_lane: false,
        ossias: vec![],
        ossia_base: 0,
        voice_blocks: vec![],
        off_grid: vec![],
        in_cadenza: false,
    }
}

/// Whether a percussionist plays it: such a player attends to several
/// instruments at once.
fn is_percussion(i: &Instrument) -> bool {
    i.percussion || i.family == Family::Percussion
}

/// Whether two instruments are read from the same kind of staff, in a part
/// written on `staves` staves.
fn same_staff(a: &Instrument, b: &Instrument, staves: usize) -> bool {
    a.percussion == b.percussion && a.staff_lines == b.staff_lines && a.clefs.len().min(staves) == b.clefs.len().min(staves)
}

/// Whether music after a change between two instruments is read afresh: they
/// need different kinds of staff, so the first note does not follow the last.
pub(crate) fn reads_afresh(old: &Instrument, new: &Instrument) -> bool {
    old.percussion != new.percussion || old.clefs.len() != new.clefs.len()
}

/// Room for the tunings and capos of `inst`, if it is fretted or bowed.
fn add_frets(frets: &mut FretsById, inst: &Instrument) {
    if crate::fretted::family_of(inst.id).is_some() && !frets.iter().any(|f| f.0 == inst.id) {
        frets.push((inst.id, Frets { standard: crate::fretted::standard_tuning(inst.id), ..Default::default() }));
    }
}

/// How a fretted part is shown: `#tab(show: …, rhythms: …)` or the style.
#[derive(Clone)]
pub(crate) struct TabShown {
    pub show: String,
    pub rhythms: String,
}

impl TabShown {
    pub fn staff(&self, strings: u8, alone: bool, style: &Style) -> TabStaff {
        let rhythms = match self.rhythms.as_str() {
            "on" => true,
            "off" => false,
            _ => alone,
        };
        TabStaff { strings, rhythms, alone, line_spacing: style.tab.line_spacing }
    }
}

/// A tab staff under a notation staff leaves the words to it.
pub(crate) fn without_lyrics(st: &mut Staff) {
    st.verses = 0;
    for e in st.voices.iter_mut().flat_map(|v| &mut v.events) {
        e.lyrics.clear();
    }
}

/// Choose strings and frets for a staff's music, and warn of notes that have
/// none.
pub(crate) fn fret_staff(cx: &mut Ctx, staff: &mut Staff, fr: &Frets, style: &Style) {
    let prefs = FretPrefs { max_span: style.tab.max_span.min(12) as u8, prefer_open: style.tab.prefer_open_strings };
    let shape = &style.noteheads.shape;
    crate::harmonics::resolve(cx, staff, &|t| crate::harmonics::fretted_strings(fr, t).map(|s| (s, "instrument".to_string())), style);
    let mut voices: Vec<&mut Voice> = staff.voices.iter_mut().filter(|v| !v.cue).collect();
    let taken = assign_frets(&mut voices, fr, prefs, shape);
    for (vi, ei, hi) in taken {
        let e = &voices[vi].events[ei];
        let h = &e.heads[hi];
        let string = h.fret.map_or(0, |f| f.string);
        cx.warn(e.span, format!("{} cuts off a note held in another voice", h.pitch.name()))
            .code(W0008)
            .label(format!("both need string {string}"))
            .help("shorten the held note, or choose another string for one of them, e.g. `c4v3`");
    }
    for v in &voices {
        for e in v.events.iter().filter(|e| fr.tuning_at(e.time).is_some()) {
            let heads: &[Head] = if e.is_rhythmic_slash(shape) { &[] } else { &e.heads };
            for h in heads.iter().chain(e.graces.iter().flat_map(|g| g.heads.iter())) {
                if h.fret.is_none() && !h.dead {
                    let on = h.string.map(|s| format!(" on string {s}")).unwrap_or_default();
                    cx.warn(e.span, format!("{} cannot be played{on} with this tuning and capo", h.pitch.name())).code(W0008).label("the tab shows `?`").note("it must be playable together with the notes that sound with it");
                }
            }
        }
    }
}

/// Check a part's `#instrument-change(…)` changes, give each its names, and say
/// which of the player's staves it is played on.
fn instrument_changes(start: &'static Instrument, staves: usize, name: &str, short: &str, mut raw: Vec<RawChange>, style: &Style) -> Vec<InstrumentChange> {
    raw.sort_by_key(|c| c.time);
    raw.dedup_by(|a, b| a.time == b.time);
    let mut out: Vec<InstrumentChange> = vec![];
    // The instruments played so far and on which staves, the latest last.
    let mut played: Vec<(&'static Instrument, usize)> = vec![(start, 0)];
    let mut slots = 1;
    for RawChange { time, id, name: n, short: sh, staff, scope, span, tweak } in raw {
        let Some(new) = instruments::lookup(&id) else { continue };
        let (cur, slot) = *played.last().unwrap();
        let choice = staff.or_else(|| ast::StaffChange::parse(&style.instruments.staff)).unwrap_or(ast::StaffChange::Auto);
        let before = played.iter().rev().find(|p| std::ptr::eq(p.0, new)).map(|p| p.1);
        let in_hand = |s: usize| played.iter().rev().find(|p| p.1 == s).map(|p| p.0);
        let several = is_percussion(cur) && is_percussion(new);
        let slot = match choice {
            ast::StaffChange::Change => slot,
            ast::StaffChange::New => match before {
                Some(b) if b != slot || std::ptr::eq(cur, new) => b,
                _ => slots,
            },
            ast::StaffChange::Auto => match before {
                Some(b) => b,
                None if !several || same_staff(cur, new, staves) => slot,
                None => (0..slots).find(|&s| in_hand(s).is_some_and(|i| same_staff(i, new, staves))).unwrap_or(slots),
            },
        };
        slots = slots.max(slot + 1);
        let label = n.clone().unwrap_or_else(|| new.name.to_string());
        let label_short = sh.clone().unwrap_or_else(|| if new.short.is_empty() { label.clone() } else { new.short.to_string() });
        let (full, abbr) = if std::ptr::eq(new, start) && n.is_none() && sh.is_none() {
            // Back to the first instrument: the part's own names.
            (name.to_string(), short.to_string())
        } else {
            let full = n.unwrap_or_else(|| new.name.to_string());
            let abbr = sh.unwrap_or_else(|| if new.short.is_empty() { full.clone() } else { new.short.to_string() });
            (full, abbr)
        };
        played.push((new, slot));
        out.push(InstrumentChange { time, instrument: new, name: full, short: abbr, label, label_short, staff, slot, written: time, scope, span, tweak });
    }
    out
}

/// Give a part's staves the clefs of the instruments it changes to.
pub(crate) fn change_clefs(part: &Part, staves: &mut [Staff]) {
    let mut prev_inst = part.instrument;
    for c in &part.changes {
        for st in staves.iter_mut() {
            let si = st.index_in_part;
            let new = c.instrument.clefs[si.min(c.instrument.clefs.len() - 1)];
            let old = prev_inst.clefs[si.min(prev_inst.clefs.len() - 1)];
            let now = st.clefs.iter().filter(|(ct, _)| *ct <= c.time).last().map(|x| x.1);
            if new != old && now != Some(new) && !st.clefs.iter().any(|(ct, _)| *ct == c.time) {
                st.clefs.push((c.time, new));
                st.clefs.sort_by(|a, b| a.0.cmp(&b.0));
            }
        }
        prev_inst = c.instrument;
    }
}

/// Settle where a part's instrument changes take effect, and add the warnings: "To Piccolo" in the rest
/// before a change and the new instrument's name at its first note.
/// `hidden`: elements hidden by `#show element: none` (`instrument-change`,
/// `instrument-label`), which get no text and so no room.
fn place_instrument_changes(part: &mut Part, staves: &mut [Staff], style: &Style, hidden: &[String]) {
    let range = part.staves.clone();
    let first = range.start;
    let mut prev_time = Frac::ZERO;
    for k in 0..part.changes.len() {
        let t = part.changes[k].time;
        let bars = &staves[first].bars;
        let bar_start = bars[bar_index(bars, t)].start.max(prev_time);
        let played = staves[range.clone()].iter().flat_map(|st| st.voices.iter().filter(|v| !v.cue)).flat_map(|v| &v.events).any(|e| e.kind == EvKind::Note && e.time < t && e.end() > bar_start);
        if !played {
            part.changes[k].time = bar_start;
        }
        prev_time = part.changes[k].time;
    }
    let st = &style.instruments;
    let bars = staves[first].bars.clone();
    let Some(voice) = staves[first].voices.iter_mut().find(|v| !v.cue) else { return };
    let mut from = Frac::ZERO;
    let mut on: Vec<(usize, &'static Instrument)> = vec![(0, part.instrument)];
    for c in &part.changes {
        // Back to a staff that already shows the instrument: its name in the
        // margin says enough, and the player may go to and fro quickly.
        let last = *on.last().unwrap();
        let known = c.slot != last.0 && on.iter().rev().find(|o| o.0 == c.slot).is_some_and(|o| std::ptr::eq(o.1, c.instrument));
        on.push((c.slot, c.instrument));
        if known {
            from = c.time;
            continue;
        }
        let moves = c.slot != last.0;
        if !hidden.iter().any(|h| h == "instrument-change") {
            let last_note_end = voice.events.iter().filter(|e| e.kind == EvKind::Note && e.time < c.written && e.time >= from).map(|e| e.end()).max().unwrap_or(from);
            let name = crate::parser::escape_markup(if st.change_short { &c.label_short } else { &c.label });
            let text = if st.change_supplement.is_empty() { name } else { format!("{} {name}", st.change_supplement) };
            // On another staff, the rests after the change are the new staff's.
            let until = if moves { c.time } else { c.written };
            // Any rest between the last note and the change will do: a
            // whole-bar rest if there is one, as it has the most room, else
            // the first rest. The engraver widens its bar to fit the text.
            let is_rest = |e: &&mut Event| matches!(e.kind, EvKind::Rest | EvKind::MeasureRest) && e.time >= last_note_end && e.time < until;
            let fills_bar = |e: &Event| {
                let b = &bars[bar_index(&bars, e.time)];
                e.kind == EvKind::MeasureRest || (e.kind == EvKind::Rest && e.time == b.start && e.dur >= b.len)
            };
            let whole = voice.events.iter().position(|e| fills_bar(e) && e.time >= last_note_end && e.time < until);
            let target = match whole {
                Some(i) => voice.events.get_mut(i),
                None => voice.events.iter_mut().find(is_rest),
            };
            if let Some(e) = target {
                if !text.is_empty() {
                    e.texts.push(ast::Markup { text, markup: true, system: Some(false), placement: ast::Placement::Above, fit_bar: true, role: "instrument-change", scope: c.scope, tweak: c.tweak.clone(), span: ast::Written(c.span), ..Default::default() });
                }
            }
        }
        if !hidden.iter().any(|h| h == "instrument-label") {
            if let Some(e) = voice.events.iter_mut().find(|e| e.kind == EvKind::Note && e.time >= c.time) {
                if !c.label.is_empty() {
                    e.texts.insert(0, ast::Markup { text: c.label.clone(), system: Some(false), placement: ast::Placement::Above, role: "instrument-label", scope: c.scope, tweak: c.tweak.clone(), span: ast::Written(c.span), ..Default::default() });
                }
            }
        }
        from = c.time;
    }
}

/// The label in `options` closest to `name`, for "did you mean" hints.
pub(crate) fn closest<'s>(name: &str, options: &'s [String]) -> Option<&'s str> {
    let mut best: Option<(&str, usize)> = None;
    for o in options {
        let d = crate::commands::distance(o, name);
        if best.map_or(true, |b| d < b.1) {
            best = Some((o, d));
        }
    }
    best.filter(|b| b.1 <= 2.max(name.len() / 3)).map(|b| b.0)
}

/// Warn (`W0014`) where a bar spells one step both bare and with the
/// key's own accidental (`f` and `fs` in D major): the bare note was
/// probably meant as a natural, as before pitches followed the key.
fn old_style_spellings(cx: &mut Ctx, parts: &[Part], part_bars: &[Vec<Bar>]) {
    let spellings = std::mem::take(&mut cx.spellings);
    for (pi, part) in parts.iter().enumerate() {
        let bars = &part_bars[pi];
        let mine: Vec<_> = spellings.iter().filter(|s| s.0 == part.handle).collect();
        let found = mine.iter().find_map(|bare| {
            if bare.3.is_some() {
                return None;
            }
            let bar = bar_index(bars, bare.1);
            let marked = mine.iter().find(|m| m.2 == bare.2 && m.3 == Some(m.4) && bar_index(bars, m.1) == bar)?;
            Some((*bare, *marked))
        });
        let Some((bare, marked)) = found else { continue };
        let letter = crate::pitch::STEP_NAMES[bare.2 as usize];
        let sign = |a: i8| match a {
            2 => "𝄪",
            1 => "♯",
            -1 => "♭",
            -2 => "𝄫",
            _ => "♮",
        };
        let l = letter.to_ascii_lowercase();
        let pn = if part.name.is_empty() { part.instrument.name.to_string() } else { part.name.clone() };
        let shown = cx.sources.text_in(marked.5);
        cx.warn(bare.5, format!("`{l}` is {letter}{} in this key", sign(bare.4)))
            .code(W0014)
            .label(format!("{letter}{}, like the `{}` in this bar", sign(bare.4), shown))
            .secondary(marked.5, "written with the key's own accidental")
            .suggest(Span { start: bare.5.start + 1, end: bare.5.start + 1 }, "n", format!("write `{l}n` for {letter}♮"))
            .note(format!("in {pn}, a note without an accidental takes the key signature's"))
            .help("a file written when note names were absolute can be converted with `rastrum migrate`");
    }
}

/// Bars for one part's time/key changes, covering at least up to `end`.
fn compute_bars(tk: &TimeKeys, tl: &Timeline, style: &Style, end: Frac) -> Vec<Bar> {
    let mut bars: Vec<Bar> = vec![];
    let mut t = Frac::ZERO;
    // The number of the next bar that counts.
    let mut number = 1;
    let sign = style.free_meter.signature.as_str();
    loop {
        let mut sig = tk.time_at(t);
        if sig.is_free() {
            let shown = sign == "always" || sign != "never" && !t.is_zero();
            sig.symbol = Some(if shown { TimeSymbol::X } else { TimeSymbol::Free });
        }
        let free = sig.is_free();
        let cadenza = tl.cadenza_at(t).is_some();
        let pickup = !cadenza && (t.is_zero() && tl.partial.is_some() || tk.lens.iter().any(|l| l.0 == t && !l.2));
        let mut len = tk.bar_len_at(t, tl);
        // A time change strictly inside this bar truncates it.
        if let Some((ct, _)) = tk.times.iter().find(|(ct, _)| *ct > t && *ct < t + len) {
            len = *ct - t;
        }
        if tl.short_end && t < end && t + len > end {
            len = end - t;
        }
        let key = tk.key_at(t);
        let mut inner_keys: Vec<(Frac, Key)> = vec![];
        let mut k = key;
        for (kt, nk) in tk.keys.iter().filter(|(kt, _)| *kt > t && *kt < t + len) {
            if *nk != k {
                inner_keys.push((*kt, *nk));
                k = *nk;
            }
        }
        let prev = bars.last();
        bars.push(Bar {
            start: t,
            len,
            show_time: prev.map_or(true, |p| if free { !p.time.is_free() && sign != "never" } else { p.time != sig }),
            time: sig,
            key_change: prev.map_or(false, |p| p.end_key() != key),
            key,
            inner_keys,
            bar_end: BarType::Single,
            repeat_start: false,
            // A pickup takes the number of the bar before it: 0 at the start.
            number: if pickup { number - 1 } else { number },
            pickup,
            scale: if cadenza { Frac::int(1) } else { tk.scale_at(t) },
            free: free || cadenza,
            stops: tl.cadenzas.iter().filter(|c| c.start > t && c.start < t + len).map(|c| (c.start, c.len)).collect(),
        });
        if !pickup {
            number += 1;
        }
        t = t + len;
        if t >= end || bars.len() > 100_000 {
            break;
        }
    }
    bars
}

/// Whether the music has cadenzas or free meter.
fn uses_free_time(doc: &ast::Document) -> bool {
    fn any(items: &[Item]) -> bool {
        items.iter().any(|i| matches!(i, Item::Cadenza { .. } | Item::Cmd { cmd: Command::Time(TimeSpec::None), .. }) || i.blocks().into_iter().any(any))
    }
    any(&doc.globals) || any(&doc.global_music) || doc.parts.iter().flat_map(|p| &p.staves).flat_map(|s| &s.voices).any(|v| any(v))
}

/// Find where every part's cadenzas fall and how long they are, and where the
/// bars of free meter end, and put them in `tl`: a part's own music does not
/// say how long it waits for another. Returns the barlines each part writes.
///
/// A cadenza moves what comes after it in every part, so the parts are read
/// again until nothing moves; each reading settles at least the next cadenza.
/// `order` is the order to read the parts in, the one that sets the pulse first.
fn survey(sources: &Sources, doc: &ast::Document, order: &[usize], base: &TimeKeys, align: Option<Align>, tl: &mut Timeline) -> Vec<Vec<Frac>> {
    let mut scratch = vec![];
    let mut cx = Ctx { sources, diags: &mut scratch, part_score: false, handles: vec![], legacy_pitch: false, legacy_octaves: false, spellings: vec![] };
    let mut barlines: Vec<Vec<Frac>> = vec![vec![]; doc.parts.len()];
    let (mut cadenzas, mut free_bars, mut end): (Vec<Cadenza>, Vec<Frac>, Frac) = (vec![], vec![], Frac::ZERO);
    for _ in 0..200 {
        let mut now = Timeline { partial: tl.partial, cadenzas: cadenzas.clone(), free_bars: free_bars.clone(), end, surveying: true, ..Timeline::default() };
        let mut global = base.clone();
        if !doc.global_music.is_empty() {
            let mut vb = new_builder(&mut cx, &mut now, &mut global, Pitch::new(6, 0, 4), String::new());
            vb.global = true;
            vb.run(&doc.global_music);
        }
        global.shared = global.times.clone();
        let mut new_barlines = vec![vec![]; doc.parts.len()];
        let (mut new_free, mut new_end) = (vec![], Frac::ZERO);
        let mut reference: Option<Vec<(Frac, TimeSig)>> = None;
        for &pi in order {
            let pdef = &doc.parts[pi];
            let inst = instruments::lookup(&pdef.instrument);
            let mut tk = global.clone();
            if let (Some(mode), Some(r)) = (align, &reference) {
                tk.align = Some((mode, r.clone()));
            }
            // Earlier barlines of this part, for its rests in free meter.
            let known = barlines[pi].len();
            tk.barlines = barlines[pi].clone();
            for v in pdef.staves.iter().flat_map(|s| &s.voices) {
                let mut queue = std::collections::VecDeque::from([(None, v.clone())]);
                while let Some((at, items)) = queue.pop_front() {
                    let mut vb = new_builder(&mut cx, &mut now, &mut tk, Pitch::new(6, 0, 4), String::new());
                    if let Some(i) = inst {
                        vb.insts = vec![(Frac::ZERO, i)];
                        add_frets(&mut vb.frets, i);
                    }
                    vb.main_lane = at.is_none();
                    if let Some(at) = at.filter(|a| *a > Frac::ZERO) {
                        vb.push_event(Event::new(Frac::ZERO, at, 0, 0, EvKind::Skip, Span::default()));
                        vb.in_cadenza = vb.tl.in_cadenza(at);
                    }
                    vb.run(&items);
                    new_end = new_end.max(vb.time);
                    for (lane, items) in std::mem::take(&mut vb.lines) {
                        if let Lane::Voice { at, .. } = lane {
                            queue.push_back((Some(at), items));
                        }
                    }
                }
            }
            let mut mine = tk.barlines.split_off(known);
            mine.extend(&global.barlines);
            mine.sort();
            mine.dedup();
            // Barlines that end bars of a free meter every part shares.
            let before = |t: Frac| tk.times.iter().filter(|x| x.0 < t).next_back();
            new_free.extend(mine.iter().copied().filter(|t| before(*t).is_some_and(|x| x.1.is_free() && tk.shared.contains(x))));
            new_barlines[pi] = mine;
            reference.get_or_insert(tk.times);
        }
        new_free.sort();
        new_free.dedup();
        // Cadenzas at the same time last as long as the longest.
        let mut found = std::mem::take(&mut now.found);
        found.retain(|c| !c.len.is_zero());
        found.sort_by(|a, b| a.start.cmp(&b.start).then(b.len.cmp(&a.len)));
        found.dedup_by(|a, b| a.start == b.start);
        let same = found == cadenzas && new_free == free_bars && new_barlines == barlines && new_end == end;
        (cadenzas, free_bars, barlines, end) = (found, new_free, new_barlines, new_end);
        if same {
            break;
        }
    }
    (tl.cadenzas, tl.free_bars, tl.end) = (cadenzas, free_bars, end);
    barlines
}

/// The transposition a part is written in: its instrument's, or in a concert
/// score only its octave displacement.
pub(crate) fn used_transposition(inst: &Instrument, concert: bool) -> Interval {
    if concert {
        // Concert scores keep octave-transposing instruments at their written octave.
        match inst.transposition.octaves() {
            Some(_) => inst.transposition,
            None => Interval::UNISON,
        }
    } else {
        inst.transposition
    }
}

/// Score measures from the parts' bars: one per bar when every part shares its
/// barlines, otherwise one per stretch between barlines common to all parts.
///
/// `splits` are the barlines inside bars that go through every staff: the
/// measure is split there, and its second part goes on with the bar.
fn common_measures(part_bars: &[&[Bar]], end: Frac, tl: &Timeline, splits: &[(Frac, BarType)]) -> Vec<Measure> {
    if part_bars.is_empty() {
        return vec![Measure {
            start: Frac::ZERO,
            len: Frac::int(1),
            time: TimeSig::new(4, 4),
            show_time: true,
            key_change: false,
            bar_end: BarType::Final,
            repeat_start: false,
            break_after: false,
            split_end: false,
            split_start: false,
            number: 1,
            pickup: false,
            free: false,
            volta: None,
            volta_span: Span::default(),
            volta_scope: 0,
            number_scope: tl.number_scope_at(Frac::ZERO),
            aligned: true,
        }];
    }
    // Barline times present in every part.
    let mut common: Vec<Frac> = part_bars[0].iter().map(|b| b.start).collect();
    for pb in &part_bars[1..] {
        common.retain(|t| pb.iter().any(|b| b.start == *t));
    }
    let last_end = part_bars.iter().map(|pb| pb.last().unwrap().end()).max().unwrap_or(end);
    let top = part_bars[0];
    let mut measures: Vec<Measure> = vec![];
    for (i, &t) in common.iter().enumerate() {
        let next = common.get(i + 1).copied().unwrap_or(last_end);
        let tb = &top[bar_index(top, t)];
        let starts: Vec<&Bar> = part_bars.iter().map(|pb| &pb[bar_index(pb, t)]).collect();
        let aligned = part_bars.iter().all(|pb| {
            let b = &pb[bar_index(pb, t)];
            b.start == t && b.end() == next
        });
        // The barline at the end: the strongest kind any part writes there.
        let mut bar_end = BarType::Single;
        for pb in part_bars {
            if let Some(b) = pb.iter().find(|b| b.end() == next) {
                if b.bar_end != BarType::Single && bar_end == BarType::Single {
                    bar_end = b.bar_end;
                }
            }
        }
        measures.push(Measure {
            start: t,
            len: next - t,
            time: tb.time.clone(),
            show_time: starts.iter().any(|b| b.show_time),
            key_change: starts.iter().any(|b| b.key_change),
            bar_end,
            repeat_start: starts.iter().any(|b| b.repeat_start),
            break_after: false,
            split_end: false,
            split_start: false,
            number: tb.number,
            pickup: tb.pickup,
            free: tb.free,
            volta: None,
            volta_span: Span::default(),
            volta_scope: 0,
            number_scope: tl.number_scope_at(t),
            aligned,
        });
    }
    for &(t, kind) in splits {
        let i = measure_index(&measures, t);
        if t <= measures[i].start || t >= measures[i].start + measures[i].len {
            continue;
        }
        let second = split_measure(&mut measures, i, t);
        second.repeat_start = matches!(kind, BarType::RepeatStart | BarType::RepeatBoth);
        measures[i].bar_end = match kind {
            BarType::RepeatBoth => BarType::RepeatEnd,
            // The repeat sign itself is drawn before the second part; at the
            // end of a system the bar just breaks off.
            BarType::RepeatStart => BarType::Invisible,
            k => k,
        };
    }
    for (vt, label, scope, span) in &tl.voltas {
        let i = measure_index(&measures, *vt);
        measures[i].volta = Some(label.clone());
        measures[i].volta_span = *span;
        measures[i].volta_scope = *scope;
    }
    measures
}

/// System breaks: at a barline, the measure before it ends its system; inside
/// a bar, the measure is split there into two, the first ending its system
/// without a barline and the second going on with the bar on the next (Gould,
/// *Behind Bars*, p. 489–90). A bar cannot be split inside a tuplet or a bar
/// repeat: the break then goes to the barline after it.
///
/// `auto` are the breaks that divide bars too wide for a system (see
/// [`Options::split_bars`]): one that cannot be made is left out, silently.
fn apply_breaks(measures: &mut Vec<Measure>, breaks: &[(Frac, Span)], auto: &[Frac], staves: &[&Staff], cx: &mut Ctx) {
    let mut breaks: Vec<(Frac, Option<Span>)> = breaks.iter().map(|(t, s)| (*t, Some(*s))).collect();
    breaks.extend(auto.iter().map(|t| (*t, None)));
    breaks.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.is_some().cmp(&a.1.is_some())));
    breaks.dedup_by(|a, b| a.0 == b.0);
    for (t, span) in breaks {
        if measures.is_empty() || t.is_zero() {
            continue;
        }
        if let Some(i) = measures.iter().position(|m| m.start + m.len == t) {
            measures[i].break_after = true;
            continue;
        }
        let i = measure_index(measures, t);
        let m = &measures[i];
        let end = m.start + m.len;
        if t <= m.start || t >= end {
            continue;
        }
        // What keeps the bar whole: a tuplet or a bar repeat across `t`.
        let mut blocker = None;
        for st in staves {
            for v in &st.voices {
                for tu in &v.tuplets {
                    let (a, b) = (&v.events[tu.first], &v.events[tu.last]);
                    if a.time < t && t < b.end() {
                        blocker = Some(("a tuplet", tu.span));
                    }
                }
                for e in &v.events {
                    if matches!(e.kind, EvKind::BarRepeat { .. }) && e.time < t && t < e.end() {
                        blocker = Some(("a bar repeat", e.span));
                    }
                }
            }
        }
        if let Some((what, at)) = blocker {
            let Some(span) = span else { continue };
            cx.warn(span, format!("this system break is inside {what}, so it goes to the next barline"))
                .code(W0022)
                .secondary(at, format!("{what} that cannot be divided between systems"))
                .help("write `#break` at a barline, or between the tuplets");
            measures[i].break_after = true;
            continue;
        }
        // Gould: divide the bar between whole beats.
        if m.aligned && !m.pickup {
            let off = t - m.start;
            if let Some(span) = span.filter(|_| !m.time.beats().contains(&off)) {
                cx.warn(span, "this system break divides a beat")
                    .code(W0022)
                    .note("a bar split between systems should be divided between whole beats, so that the reader can count it")
                    .help("move `#break` to the start of a beat");
            }
        }
        split_measure(measures, i, t);
        let first = &mut measures[i];
        first.bar_end = BarType::Invisible;
        first.break_after = true;
        first.split_end = true;
    }
}

/// Split measure `i` at `t`, inside its bar. Returns the second part, which
/// goes on with the bar; the caller chooses the barline between them.
fn split_measure(measures: &mut Vec<Measure>, i: usize, t: Frac) -> &mut Measure {
    let mut second = measures[i].clone();
    second.start = t;
    second.len = measures[i].start + measures[i].len - t;
    second.show_time = false;
    second.key_change = false;
    second.repeat_start = false;
    second.volta = None;
    second.volta_span = Span::default();
    second.volta_scope = 0;
    second.split_start = true;
    second.aligned = false;
    let first = &mut measures[i];
    first.len = t - first.start;
    first.aligned = false;
    measures.insert(i + 1, second);
    &mut measures[i + 1]
}

pub fn measure_index(measures: &[Measure], t: Frac) -> usize {
    match measures.binary_search_by(|m| m.start.cmp(&t)) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    }
}

pub fn bar_index(bars: &[Bar], t: Frac) -> usize {
    match bars.binary_search_by(|m| m.start.cmp(&t)) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    }
}

pub(crate) fn title_case(s: &str) -> String {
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

/// A rest that fills its whole bar is a whole-bar rest, drawn and spaced as
/// `R` is: `r1` in 4/4, `r2.` in 6/8 or 3/4, or a longer rest that
/// `split_at_barlines` cut at the barline. A tuplet rest and a rest with grace
/// notes keep their written value, and so does a rest that fills a pickup bar
/// where those show their length (`pickup_values`, from `rests.pickup`).
fn measure_rests_from_bar_rests(v: &mut Voice, bars: &[Bar], pickup_values: bool) {
    for e in v.events.iter_mut() {
        if e.kind != EvKind::Rest || e.tuplet.is_some() || !e.graces.is_empty() {
            continue;
        }
        let b = &bars[bar_index(bars, e.time)];
        if !(b.pickup && pickup_values) && e.time == b.start && e.dur == b.len {
            e.kind = EvKind::MeasureRest;
        }
    }
}

/// Rests filling `from..to` of a bar in `time` (offsets in the bar) that show
/// its beats: the rest of a beat, then a rest per beat (two beats in one
/// where they make the first or second half of a bar of four), then the
/// rest of the last beat.
pub(crate) fn beat_rests(from: Frac, to: Frac, time: &TimeSig) -> Vec<(u8, u8, Frac)> {
    let mut bounds = vec![Frac::ZERO];
    bounds.extend(time.beats());
    let mut out = vec![];
    let mut t = from;
    while t < to {
        let next = bounds.iter().copied().find(|&b| b > t).unwrap_or(to).min(to);
        let on_beat = bounds.contains(&t);
        let mut end = next;
        // Two beats as one rest: the half of a bar of four even beats.
        if on_beat && next < to {
            let i = bounds.iter().position(|&b| b == t).unwrap_or(0);
            if time.even_beats() == Some(4) && (i == 0 || i == 2) && bounds.get(i + 2).is_some_and(|&b| b <= to) {
                end = bounds[i + 2];
            }
        }
        out.extend(decompose(end - t));
        t = end;
    }
    out
}

/// Split notes and rests that cross barlines, or the `cuts` where a bar is
/// divided between systems, into tied pieces. A whole-bar rest in a divided
/// bar becomes a rest in each piece. In a pickup bar it becomes the rests the
/// bar lasts, if `pickup_values` (`rests.pickup: duration`).
fn split_at_barlines(v: &mut Voice, bars: &[Bar], cuts: &[Frac], pickup_values: bool) {
    // The end of the stretch from `t`: the bar's end, or a cut before it.
    let seg_end = |t: Frac, bi: usize| -> Frac {
        let b_end = bars[bi].end();
        cuts.iter().copied().find(|&c| c > t && c < b_end).unwrap_or(b_end)
    };
    let old = std::mem::take(&mut v.events);
    let mut first_of = Vec::with_capacity(old.len());
    let mut last_of = Vec::with_capacity(old.len());
    let mut out: Vec<Event> = Vec::with_capacity(old.len());
    for e in old {
        first_of.push(out.len());
        let bi = bar_index(bars, e.time);
        let b_end = seg_end(e.time, bi);
        // Without a meter there are no beats to show.
        let metered = !bars[bi].free && bars[bi].stops.is_empty();
        let bar_rest = e.kind == EvKind::MeasureRest;
        let spell_out = bar_rest && bars[bi].pickup && pickup_values && metered;
        if (e.end() <= b_end && !spell_out) || e.tuplet.is_some() || e.kind.is_bar_repeat() || e.dur.is_zero() {
            out.push(e);
            last_of.push(out.len() - 1);
            continue;
        }
        let mut e = e;
        if bar_rest {
            if b_end >= bars[bi].end() && !spell_out {
                out.push(e);
                last_of.push(out.len() - 1);
                continue;
            }
            // Otherwise each piece is a bar rest.
            if metered {
                e.kind = EvKind::Rest;
            }
        }
        // Cut into segments at each barline.
        let mut t = e.time;
        let mut first = true;
        let end = e.end();
        while t < end {
            let bi = bar_index(bars, t);
            let seg_end = end.min(seg_end(t, bi));
            // Note values are written values: undo the bar's polymeter scale.
            let scale = bars[bi].scale;
            let pieces = if matches!(e.kind, EvKind::Skip | EvKind::MeasureRest) {
                vec![(e.log, e.dots, seg_end - t)]
            } else if bar_rest {
                // The pieces of a whole-bar rest show the beats.
                bars[bi].rests(t, seg_end)
            } else {
                decompose((seg_end - t) / scale).into_iter().map(|(l, d, v)| (l, d, v * scale)).collect()
            };
            // Shorter than any note value: go on all the same.
            let pieces = if pieces.is_empty() { vec![(e.log, e.dots, seg_end - t)] } else { pieces };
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
                    piece.dynamic_spans.clear();
                    // A text at a barline is held by the last piece.
                    piece.texts.retain_mut(|m| m.bar.as_mut().is_some_and(|b| {
                        b.after = b.after - (t - e.time);
                        !b.start
                    }));
                    piece.labels.clear();
                    piece.cue_end = false;
                    piece.graces.clear();
                    piece.sounding.clear();
                    piece.hands.clear();
                    piece.harp_pedals = None;
                    piece.levers = None;
                    piece.drawbars.clear();
                    piece.drawbar_spans.clear();
                    piece.stop_jambs.clear();
                    piece.arts.retain(|a| matches!(a, Articulation::Fermata));
                    piece.techniques.retain(|t| t.0.at_end());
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
                    piece.texts.retain(|m| m.bar.is_none_or(|b| b.start));
                    piece.arts.retain(|a| !matches!(a, Articulation::Fermata));
                    piece.techniques.retain(|t| !t.0.at_end());
                    piece.beam_end = false;
                }
                out.push(piece);
                first = false;
                t = t + val;
            }
        }
        last_of.push(out.len() - 1);
    }
    v.events = out;
    renumber(v, &first_of, &last_of);
}

/// After `v.events` changed: point everything that names an event by its
/// place at the first or the last of the events it became.
fn renumber(v: &mut Voice, first_of: &[usize], last_of: &[usize]) {
    for (s, e) in &mut v.slurs {
        *s = first_of[*s];
        *e = last_of[*e];
    }
    for h in &mut v.hairpins {
        h.start = first_of[h.start];
        h.end = last_of[h.end];
    }
    for l in &mut v.lines {
        l.start = first_of[l.start];
        l.end = last_of[l.end];
    }
    for l in &mut v.vlines {
        l.at = first_of[l.at];
    }
    for l in &mut v.text_lines {
        l.start = first_of[l.start];
        l.end = last_of[l.end];
    }
    for t in &mut v.tuplets {
        t.first = first_of[t.first];
        t.last = last_of[t.last];
    }
    for l in v.events.iter_mut().flat_map(|e| &mut e.lyrics).flatten() {
        if let Some(u) = l.extend_until {
            l.extend_until = Some(last_of[u]);
        }
    }
}

/// A tuplet of nothing but rests says no more than the rests it lasts, so it
/// becomes those (`tuplets.rests: collapse`): a bar rest where it fills a bar,
/// alone or with the tuplets of rests around it, else rests on the beats.
/// Inside another tuplet it becomes rests of that one.
///
/// A tuplet stays as written where that would lose something: something
/// written on or tied to a rest after the first, grace notes, or a length no
/// rests add up to. Returns where each tuplet that is gone was written, with
/// what stands in its place and whether the same `#tuplet` has notes too.
fn collapse_rest_tuplets(v: &mut Voice, bars: &[Bar]) -> Vec<(Span, String, bool)> {
    // Events that a slur, hairpin or line starts or ends on.
    let mut held: Vec<usize> = vec![];
    held.extend(v.slurs.iter().flat_map(|s| [s.0, s.1]));
    held.extend(v.hairpins.iter().flat_map(|h| [h.start, h.end]));
    held.extend(v.lines.iter().flat_map(|l| [l.start, l.end]));
    held.extend(v.vlines.iter().map(|l| l.at));
    held.extend(v.text_lines.iter().flat_map(|l| [l.start, l.end]));
    let bare = |i: usize| -> bool { v.events[i].is_bare() && !held.contains(&i) };
    let only_rests = |t: &Tuplet| {
        let (a, b) = (v.events[t.first].time, v.events[t.last].end());
        v.events[t.first..=t.last].iter().all(|e| e.kind == EvKind::Rest && e.graces.is_empty())
            && (t.first + 1..=t.last).all(bare)
            // The rests are not contiguous over another part's cadenza.
            && !bars.iter().any(|m| m.stops.iter().any(|s| s.0 >= a && s.0 < b))
    };
    let inside = |t: &Tuplet, o: &Tuplet| (o.first, o.last) != (t.first, t.last) && o.first <= t.first && t.last <= o.last;
    // The outermost tuplets of rests, in order, with the tuplet each is in.
    let empty: Vec<bool> = v.tuplets.iter().map(only_rests).collect();
    let mut gone: Vec<(usize, Option<usize>)> = vec![];
    for (i, t) in v.tuplets.iter().enumerate().filter(|(i, _)| empty[*i]) {
        // Of two over the same events, the outer one was added last.
        let outer = |(j, o): &(usize, &Tuplet)| inside(t, o) || (*j > i && (o.first, o.last) == (t.first, t.last));
        if !v.tuplets.iter().enumerate().any(|o| outer(&o) && empty[o.0]) {
            let around = v.tuplets.iter().enumerate().filter(outer).min_by_key(|(j, o)| (o.last - o.first, *j));
            gone.push((i, around.map(|o| o.0)));
        }
    }
    gone.sort_by_key(|g| v.tuplets[g.0].first);

    // Tuplets one after another are one rest.
    let mut runs: Vec<(Vec<usize>, Option<usize>)> = vec![];
    for (i, around) in gone {
        let first = v.tuplets[i].first;
        match runs.last_mut() {
            Some((run, o)) if *o == around && v.tuplets[*run.last().unwrap()].last + 1 == first && bare(first) => run.push(i),
            _ => runs.push((vec![i], around)),
        }
    }

    // What each run becomes: (first event, last event, the new ones).
    let mut found = vec![];
    let mut swaps: Vec<(usize, usize, Vec<Event>)> = vec![];
    for (run, around) in runs {
        let (a, b) = (v.tuplets[run[0]].first, v.tuplets[*run.last().unwrap()].last);
        let (from, to) = (v.events[a].time, v.events[b].end());
        let mut new: Vec<Event> = vec![];
        let mut words: Vec<String> = vec![];
        let mut put = |t: Frac, log: u8, dots: u8, dur: Frac, kind: EvKind| {
            let mut e = v.events[a].clone();
            if !new.is_empty() {
                e = Event { look: e.look, scope: e.scope, ottava: e.ottava, ottava_by_hand: e.ottava_by_hand, ottava_span: e.ottava_span, ottava_scope: e.ottava_scope, auto_beam: e.auto_beam, beat_groups: e.beat_groups, lyrics: e.lyrics, ..Event::new(t, dur, log, dots, kind, e.span) };
            }
            (e.time, e.dur, e.log, e.dots, e.kind, e.tuplet) = (t, dur, log, dots, kind, around);
            words.push(if kind == EvKind::MeasureRest { "R".into() } else { format!("r{}{}", if log == 0 { 0 } else { 1u32 << (log - 1) }, ".".repeat(dots as usize)) });
            new.push(e);
        };
        let mut t = from;
        while t < to {
            let bar = &bars[bar_index(bars, t)];
            let end = if bar.end() > t { bar.end().min(to) } else { to };
            if around.is_none() && !bar.free && t == bar.start && end == bar.end() {
                put(t, 1, 0, bar.len, EvKind::MeasureRest);
                t = end;
                continue;
            }
            let pieces = match around {
                // Values in the time of the tuplets around it.
                Some(_) => {
                    let (l, k) = (v.tuplets[run[0]].first, v.tuplets[run[0]].last);
                    let ratio = v.tuplets.iter().enumerate().filter(|(j, o)| !empty[*j] && o.first <= l && k <= o.last).fold(bar.scale, |r, (_, o)| r * Frac::new(o.den as i64, o.num as i64));
                    decompose((end - t) / ratio).into_iter().map(|(l, d, x)| (l, d, x * ratio)).collect()
                }
                None if bar.free => decompose((end - t) / bar.scale).into_iter().map(|(l, d, x)| (l, d, x * bar.scale)).collect(),
                None => bar.rests(t, end),
            };
            let mut at = t;
            for (log, dots, dur) in pieces {
                put(at, log, dots, dur, EvKind::Rest);
                at = at + dur;
            }
            if at != end {
                break;
            }
            t = end;
        }
        // No rests add up to it (a tuplet left short): as written.
        if t < to {
            continue;
        }
        let mut spans: Vec<Span> = run.iter().map(|&i| v.tuplets[i].span).collect();
        spans.dedup();
        found.extend(spans.into_iter().map(|s| (s, words.join(" "), v.tuplets.iter().zip(&empty).any(|(t, e)| !e && t.span == s))));
        swaps.push((a, b, new));
    }
    if swaps.is_empty() {
        return found;
    }

    // Leave out the tuplets, then put in the rests.
    let mut place = vec![None; v.tuplets.len()];
    let mut kept = vec![];
    for (i, t) in std::mem::take(&mut v.tuplets).into_iter().enumerate() {
        if !swaps.iter().any(|(a, b, _)| *a <= t.first && t.last <= *b) || !empty[i] {
            place[i] = Some(kept.len());
            kept.push(t);
        }
    }
    v.tuplets = kept;
    let old = std::mem::take(&mut v.events);
    let (mut first_of, mut last_of) = (vec![], vec![]);
    let mut swaps = swaps.into_iter().peekable();
    // The last event of the run being replaced, and its rests' places.
    let mut run: Option<(usize, usize, usize)> = None;
    for (i, e) in old.into_iter().enumerate() {
        if let Some((_, b, new)) = swaps.next_if(|s| s.0 == i) {
            run = Some((b, v.events.len(), v.events.len() + new.len() - 1));
            v.events.extend(new);
        }
        if let Some((_, first, last)) = run.filter(|r| i <= r.0) {
            first_of.push(first);
            last_of.push(last);
            continue;
        }
        first_of.push(v.events.len());
        last_of.push(v.events.len());
        v.events.push(e);
    }
    renumber(v, &first_of, &last_of);
    for e in &mut v.events {
        e.tuplet = e.tuplet.and_then(|t| place[t]);
    }
    found
}

/// Put a verse's syllables under the notes of `v`. Returns how many
/// syllables found a note.
fn assign_lyrics(v: &mut Voice, verse: usize, verses: usize, vdef: &ast::Verse) -> usize {
    let syls = &vdef.syllables;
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
    // Notes continued by a tie from the note before take no syllable either.
    let mut tied = vec![false; v.events.len()];
    for i in 1..v.events.len() {
        let p = &v.events[i - 1];
        tied[i] = p.kind == EvKind::Note && !p.heads.is_empty() && p.heads.iter().all(|h| h.tie);
    }
    let mut si = 0;
    let mut label = vdef.label.clone();
    // The first note after the end of the verse: no melisma of its last word.
    let mut over = v.events.len();
    for (i, e) in v.events.iter_mut().enumerate() {
        if e.kind != EvKind::Note || e.tie_in || tied[i] || in_melisma[i] {
            continue;
        }
        let Some(s) = syls.get(si) else {
            over = i;
            break;
        };
        si += 1;
        if s.skip {
            continue;
        }
        let label = label.take();
        e.lyrics[verse] = Some(Lyric { text: s.text.clone(), hyphen: s.hyphen, extend_until: None, label, scope: s.scope, span: s.span, tweak: s.tweak.clone() });
    }
    // Extenders: a syllable without hyphen followed by more notes before the next syllable.
    for i in 0..over {
        let Some(l) = &v.events[i].lyrics.get(verse).cloned().flatten() else { continue };
        if l.hyphen {
            continue;
        }
        let mut last_note = None;
        for j in (i + 1)..over {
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
    si
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn break_inside_a_bar_splits_the_measure() {
        let (s, d) = build_src("#meter(4/4)\n#part(violin)[ c1 | d2~ d4 break e4 | f1 ]\n#part(cello)[ R | R | c1 ]\n");
        assert!(d.is_empty(), "{d:?}");
        let m: Vec<(Frac, Frac, bool, bool, BarType, i32)> = s.measures.iter().map(|m| (m.start, m.len, m.split_end, m.split_start, m.bar_end, m.number)).collect();
        assert_eq!(m[1], (Frac::int(1), Frac::new(3, 4), true, false, BarType::Invisible, 2));
        assert_eq!(m[2], (Frac::new(7, 4), Frac::new(1, 4), false, true, BarType::Single, 2));
        assert!(s.measures[1].break_after);
        // The whole-bar rest becomes rests on the beats: a half, a quarter, a quarter.
        let rests: Vec<(Frac, Frac)> = s.staves[1].voices[0].events.iter().filter(|e| e.bar == 1).map(|e| (e.time, e.dur)).collect();
        assert_eq!(rests, vec![(Frac::int(1), Frac::new(1, 2)), (Frac::new(3, 2), Frac::new(1, 4)), (Frac::new(7, 4), Frac::new(1, 4))]);
        assert!(s.staves[1].voices[0].events.iter().filter(|e| e.bar == 1).all(|e| e.kind == EvKind::Rest));
    }

    #[test]
    fn break_inside_a_bar_ties_notes_over_it() {
        let (s, _) = build_src("#meter(4/4)\n#part(violin)[ c2 break d2 | e2 f4 #break g4 ]\n");
        assert!(s.measures.iter().any(|m| m.split_start && m.start == Frac::new(1, 2)));
        let (s, _) = build_src("#meter(4/4)\n#part(violin)[ c4 d2 #break e4 ]\n");
        // Written after the half note, at beat 3: the d2 is not crossed.
        assert_eq!(s.staves[0].voices[0].events.len(), 3);
        let (s, _) = build_src("#meter(4/4)\n#part(violin)[ c4 d2 e4 ]\n#global[ s4. #break s8 s2 ]\n");
        let ev: Vec<(Frac, bool)> = s.staves[0].voices[0].events.iter().map(|e| (e.time, e.tie_in)).collect();
        assert_eq!(ev, vec![(Frac::ZERO, false), (Frac::new(1, 4), false), (Frac::new(3, 8), true), (Frac::new(3, 4), false)]);
    }

    #[test]
    fn break_inside_a_tuplet_goes_to_the_barline() {
        let (s, d) = build_src("#meter(4/4)\n#part(violin)[ #tuplet(3)[ c4 #break d e ] f2 | g1 ]\n");
        assert!(d.iter().any(|d| d.code == W0022));
        assert!(s.measures.iter().all(|m| !m.split_end));
        assert!(s.measures[0].break_after);
        let (_, d) = build_src("#meter(4/4)\n#part(violin)[ c4 d8 #break e8 f2 ]\n");
        assert!(d.iter().any(|d| d.code == W0022 && d.message.contains("divides a beat")));
    }

    /// The tuplets of the first voice: the time of the first note, the end of
    /// the last, and the number of events.
    fn tuplets(src: &str) -> Vec<(Frac, Frac, usize)> {
        let (s, d) = build_src(src);
        assert!(d.is_empty(), "{d:?}");
        let v = &s.staves[0].voices[0];
        for (i, e) in v.events.iter().enumerate() {
            assert!(e.tuplet.is_none_or(|t| (v.tuplets[t].first..=v.tuplets[t].last).contains(&i)));
        }
        v.tuplets.iter().map(|t| (v.events[t.first].time, v.events[t.last].end(), t.last - t.first + 1)).collect()
    }

    /// `n` tuplets of `len` one after another from `from`, of `events` each.
    fn run_of(from: Frac, len: Frac, n: i64, events: usize) -> Vec<(Frac, Frac, usize)> {
        (0..n).map(|k| (from + len * Frac::int(k), from + len * Frac::int(k + 1), events)).collect()
    }

    #[test]
    fn a_tuplet_command_makes_a_tuplet_per_group() {
        let q = Frac::new(1, 4);
        // Issue 161: three eighth triplets in each bar of 3/4.
        let got = tuplets("#meter(3/4)\n#part(violin)[ #tuplet(3)[c8 8 8 8 8 8 8 8 8 | 8 8 8 8 8 8 8 8 8 ] ]\n");
        assert_eq!(got, run_of(Frac::ZERO, q, 6, 3));
        // Other ratios, and duplets in compound time.
        assert_eq!(tuplets("#meter(2/4)\n#part(violin)[ #tuplet(5:4)[ c16 d e f g a g f e d ] ]\n"), run_of(Frac::ZERO, q, 2, 5));
        assert_eq!(tuplets("#meter(6/8)\n#part(violin)[ #tuplet(2)[ c8 d e f ] ]\n"), run_of(Frac::ZERO, Frac::new(3, 8), 2, 2));
        // Rests count as notes do.
        assert_eq!(tuplets("#meter(2/4)\n#part(violin)[ #tuplet(3)[ c8 r e r8 g r ] ]\n"), run_of(Frac::ZERO, q, 2, 3));
    }

    #[test]
    fn mixed_values_in_a_tuplet() {
        let (z, q, h) = (Frac::ZERO, Frac::new(1, 4), Frac::new(1, 2));
        let one = |src: &str| tuplets(&format!("#meter(4/4)\n#part(violin)[ {src} ]\n"));
        assert_eq!(one("#tuplet(3)[ c4 d8 e4 f8 ] g2"), run_of(z, q, 2, 2));
        // Subdivided triplets stay whole.
        assert_eq!(one("#tuplet(3)[ c8 d16 e f8 ] g4 a2"), run_of(z, q, 1, 4));
        assert_eq!(one("#tuplet(3)[ c8. d16 e8 ] g4 a2"), run_of(z, q, 1, 3));
        // Quarters, then eighths; and a note across the beat keeps its group together.
        assert_eq!(one("#tuplet(3)[ c4 d e f8 g a b a g ]"), [run_of(z, h, 1, 3), run_of(h, q, 2, 3)].concat());
        assert_eq!(one("#tuplet(3)[ c4 d e8 f ] g2"), run_of(z, h, 1, 4));
        // The unit, if written.
        assert_eq!(one("#tuplet(3)[ c16 d e f g a ] b4 c2"), run_of(z, Frac::new(1, 8), 2, 3));
        assert_eq!(one("#tuplet(3, unit: 8)[ c16 d e f g a ] b4 c2"), run_of(z, q, 1, 6));
        // Music that does not fill a tuplet is one as it stands.
        assert_eq!(one("#tuplet(3)[ c4 d8 ] g4 c2"), run_of(z, q, 1, 2));
    }

    #[test]
    fn tuplets_leave_out_whole_bars_and_hold_other_tuplets() {
        let (z, q) = (Frac::ZERO, Frac::new(1, 4));
        let bars = tuplets("#meter(2/4)\n#part(violin)[ #tuplet(3)[ c8 d e f g a | R | b8 a g f e d ] ]\n");
        assert_eq!(bars, [run_of(z, q, 2, 3), run_of(Frac::int(1), q, 2, 3)].concat());
        // Inner tuplets come first; two outer triplets, each with one inside.
        let nested = tuplets("#meter(2/4)\n#part(violin)[ #tuplet(3)[ c8 d #tuplet(3)[ e16 f g ] a8 b #tuplet(3)[ c16 b a ] ] ]\n");
        assert_eq!(nested.iter().filter(|t| t.2 == 3).count(), 2);
        assert_eq!(nested.iter().filter(|t| t.2 == 5).copied().collect::<Vec<_>>(), run_of(z, q, 2, 5));
    }

    #[test]
    fn tuplets_with_cadenzas_and_free_meter() {
        let (z, q) = (Frac::ZERO, Frac::new(1, 4));
        // In free meter and in a cadenza, there are no beats to divide.
        assert_eq!(tuplets("#meter(none)\n#part(violin)[ #tuplet(3)[ c8 d e f g a b a g ] c4 | d1 ]\n"), run_of(z, q, 3, 3));
        assert_eq!(tuplets("#meter(2/4)\n#part(violin)[ c2 | #cadenza[ #tuplet(3)[ c8 d e f g a b a g ] ] | c2 ]\n"), run_of(Frac::new(1, 2), q, 3, 3));
        // Another part's cadenza at the barline or in the bar: the tuplets wait
        // for it, and a note held through it is no longer than it is written.
        let both = |cad: &str| tuplets(&format!("#meter(2/4)\n#part(flute)[ #tuplet(3)[ c8 d e f g a | c'4 g8 e4 d8 ] ]\n#part(violin)[ {cad} ]\n"));
        assert_eq!(both("c2 | #cadenza[ c4 d e ] | c2"), [run_of(z, q, 2, 3), run_of(Frac::new(5, 4), q, 2, 2)].concat());
        let held = both("c2 | c8 #cadenza[ c4 d ] c4.");
        assert_eq!(held.iter().map(|t| t.2).collect::<Vec<_>>(), [3, 3, 2, 2]);
        assert_eq!(held[2], (Frac::new(1, 2), Frac::new(5, 4), 2));
    }

    fn build_src(src: &str) -> (crate::model::Built, Vec<Diagnostic>) {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let s = build(&sources, &doc, &Options::default(), &Style::default(), &mut diags);
        (s, diags)
    }

    #[test]
    fn voices_share_the_strings() {
        let voices = |music: &str| {
            let (doc, mut diags, sources) = crate::parser::parse(&format!("#meter(4/4)\n#part(guitar)[ #voices{music} ]"));
            let opts = crate::Options::default();
            let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
            let s = build(&sources, &doc, &opts, &style, &mut diags);
            let at = |v: usize| s.staves[0].voices[v].events.iter().filter(|e| e.kind == EvKind::Note).map(|e| e.heads[0].fret.map(|f| (f.string, f.fret))).collect::<Vec<_>>();
            (at(0), at(1), diags.iter().map(|d| d.code).collect::<Vec<_>>())
        };
        // Struck together, and under a held note.
        let (a, b, d) = voices("[ e'1 ][ e4 d c b ]");
        assert!(d.is_empty(), "{d:?}");
        assert!(b.iter().all(|n| n.unwrap().0 != a[0].unwrap().0), "{a:?} {b:?}");
        // Over a tie too.
        let (a, b, _) = voices("[ e'2~ e2 ][ r4 e d c ]");
        assert_eq!(a[0], a[1]);
        assert!(b.iter().all(|n| n.unwrap().0 != a[0].unwrap().0), "{a:?} {b:?}");
        // The same note in both voices is one note on one string.
        let (a, b, _) = voices("[ c4 d e f ][ c1 ]");
        assert_eq!(a[0], b[0]);
        // A written string is kept, and the other voice makes room.
        let (a, b, _) = voices("[ e2 r ][ 8v1 2 r ]");
        assert_eq!(b[0], Some((1, 8)));
        assert_ne!(a[0].unwrap().0, 1);
        // Two notes that need the lowest string: the later cuts off the first.
        let (a, b, d) = voices("[ r2 f,2 ][ e,,1 ]");
        assert_eq!((a, b, d), (vec![Some((6, 1))], vec![Some((6, 0))], vec!["W0008"]));
    }

    /// The frets, how far the strings are bent, and the warnings of a guitar part.
    fn frets(music: &str) -> (Vec<Vec<(u8, u8, u8)>>, Vec<&'static str>) {
        let (s, d) = build_src(&format!("#part(guitar)[ {music} ]"));
        let events = s.staves[0].voices[0].events.iter().filter(|e| e.kind == EvKind::Note);
        let of = |e: &Event| e.heads.iter().filter_map(|h| h.fret.map(|f| (f.string, f.fret, h.bent))).collect();
        (events.map(of).collect(), d.iter().map(|d| d.code).collect())
    }

    #[test]
    fn bent_notes_keep_their_fret() {
        let (f, d) = frets("8v2 4 #bend 10v2 ~ 10v2 #bend 8v2");
        assert_eq!(d, Vec::<&str>::new());
        assert_eq!(f, [[(2, 8, 0)], [(2, 8, 2)], [(2, 8, 2)], [(2, 8, 0)]]);
        // Written as notation, the second note goes on the string of the first.
        let (f, _) = frets("g'4 #bend a r2");
        assert_eq!((f[0][0].0, f[0][0].1, f[1][0].2), (f[1][0].0, f[1][0].1, 2));
        // A pre-bend sounds its note from a lower fret.
        assert_eq!(frets("10v2 4 #prebend(1) #bend 8v2 r2").0, [[(2, 8, 2)], [(2, 8, 0)]]);
    }

    #[test]
    fn a_slide_stays_on_its_string() {
        let (f, _) = frets("d'4 #slide g r2");
        assert_eq!(f[0][0].0, f[1][0].0);
    }

    #[test]
    fn techniques_without_their_note_warn() {
        for bad in ["c4 #slide r r2", "c2 c4 c #bend", "10v2 4 #bend 8v2 r2", "r4 #vibrato c c2"] {
            assert_eq!(frets(bad).1, ["W0024"], "{bad}");
        }
        for good in ["c4 #slide d r2", "c4 #slide(out: down) r r2", "c4 #bend(1/2, release: true) r r2", "c4 #let-ring r r2"] {
            assert!(frets(good).1.is_empty(), "{good}");
        }
    }

    #[test]
    fn a_note_over_a_barline_keeps_its_technique_where_it_applies() {
        let (s, _) = build_src("#meter(4/4)\n#part(violin)[ c2. d2 #slide e2. | c2. d2 #slide(in: below) e2. ]");
        let v = &s.staves[0].voices[0].events;
        let at: Vec<Frac> = v.iter().filter(|e| !e.techniques.is_empty()).map(|e| e.time).collect();
        // The slide leaves the last piece of the first d, and enters the first of the second.
        assert_eq!(at, [Frac::int(1), Frac::new(11, 4)]);
    }

    #[test]
    fn artificial_harmonics_add_the_touched_note() {
        let (s, _) = build_src("#part(violin)[ a'1 #harmonic(artificial) ]\n#part(guitar)[ 5v3 1 #harmonic(artificial) ]");
        let heads = |st: usize| s.staves[st].voices[0].events[0].heads.iter().map(|h| h.pitch.semitones()).collect::<Vec<_>>();
        assert_eq!(heads(0)[1] - heads(0)[0], 5);
        assert_eq!(heads(1)[1] - heads(1)[0], 12);
    }

    fn texts(s: &Score, st: usize) -> Vec<(Frac, String)> {
        s.staves[st].voices[0].events.iter().flat_map(|e| e.texts.iter().map(move |t| (e.time, t.text.clone()))).collect()
    }

    fn pedals_at(s: &Score) -> Vec<(Frac, [Option<i8>; 7], bool)> {
        let mut out: Vec<(Frac, [Option<i8>; 7], bool)> = s.staves.iter().flat_map(|st| st.voices.iter().flat_map(|v| v.events.iter().filter_map(|e| e.harp_pedals.as_ref().map(|p| (e.time, p.pedals, p.generated))))).collect();
        out.sort_by_key(|p| p.0);
        out
    }

    fn engrave_diags(src: &str) -> Vec<Diagnostic> {
        match crate::engrave(src, &crate::Options::default()) {
            Ok(o) => o.diagnostics,
            Err(d) => d,
        }
    }

    fn codes(d: &[Diagnostic]) -> Vec<&'static str> {
        d.iter().map(|d| d.code).collect()
    }

    #[test]
    fn bowing_shorthands() {
        use crate::ast::Articulation::*;
        let (s, d) = build_src("#part(violin)[ c4-d d*-u e>-d-f <c e g>4-u | g8-d( a) b2 #retake c4-d^\"pont.\" ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let arts: Vec<_> = s.staves[0].voices[0].events.iter().map(|e| e.arts.clone()).collect();
        assert_eq!(arts, vec![vec![DownBow], vec![Staccato, UpBow], vec![Accent, DownBow], vec![UpBow], vec![DownBow], vec![], vec![Retake], vec![DownBow]]);
        assert_eq!(texts(&s, 0).len(), 1);
        // Any other word after `-` is still an error that names the bowings.
        let (_, d) = build_src("#part(violin)[ c4-x ]");
        assert!(d.iter().any(|d| d.is_error() && d.full_text().contains("`c4-d` / `c4-u`")), "{d:?}");
    }

    /// Sounding pitch names of the first staff's first voice.
    fn sounding(src: &str) -> Vec<String> {
        let (s, d) = build_src(src);
        assert!(!d.iter().any(|d| d.is_error()), "{d:?}");
        s.staves[0].voices[0].events.iter().flat_map(|e| e.heads.iter().map(|h| h.pitch.name())).collect()
    }

    #[test]
    fn note_names_follow_the_key() {
        // A letter on its own takes the key's alteration; a written one replaces it.
        assert_eq!(sounding("#key(d, major) #part(violin)[ f4 fn ff fs | c cn css d ]"), ["fs4", "f4", "ff4", "fs4", "cs4", "c4", "css4", "d4"]);
        assert_eq!(sounding("#key(bf, major) #part(violin)[ b4 bn e en ]"), ["bf4", "b4", "ef5", "e5"]);
        // Each note stands alone: nothing carries through the bar.
        assert_eq!(sounding("#key(g, major) #part(violin)[ fn4 f fn f ]"), ["f4", "fs4", "f4", "fs4"]);
        // Modes, `#key(none)` and C major.
        assert_eq!(sounding("#key(d, dorian) #part(violin)[ b4 f #key(none) b f ]"), ["b4", "f4", "b4", "f4"]);
        assert_eq!(sounding("#key(e, minor) #part(violin)[ f4 g ]"), ["fs4", "g4"]);
    }

    #[test]
    fn key_shorthand_takes_the_mode_from_the_letter_case() {
        // Uppercase is major, lowercase minor.
        assert_eq!(sounding("#key(D) #part(violin)[ f4 g c ]"), ["fs4", "g4", "cs5"]);
        assert_eq!(sounding("#key(d) #part(violin)[ f4 g b ]"), ["f4", "g4", "bf4"]);
        assert_eq!(sounding("#key(Bf) #part(violin)[ b4 e a ]"), ["bf4", "ef5", "a5"]);
        assert_eq!(sounding("#key(bf) #part(violin)[ b4 e g ]"), ["bf4", "ef5", "gf5"]);
        assert_eq!(sounding("#key(Fs) #part(violin)[ f4 e ]"), ["fs4", "es4"]);
        assert_eq!(sounding("#key(fs) #part(violin)[ f4 e g ]"), ["fs4", "e4", "gs4"]);
        assert_eq!(sounding("#key(tonic: A) #part(violin)[ g4 ]"), ["gs4"]);
        // A written mode wins over the case.
        assert_eq!(sounding("#key(d lydian) #part(violin)[ g4 ]"), ["gs4"]);
        assert_eq!(sounding("#key(D, minor) #part(violin)[ b4 ]"), ["bf4"]);
        assert_eq!(sounding("#key(d, major) #part(violin)[ f4 ]"), ["fs4"]);
        // Only A to G: `#key(H)` is an error.
        let (_, d) = build_src("#key(H) #part(violin)[ c4 ]");
        assert!(d.iter().any(|d| d.is_error()));
    }

    #[test]
    fn key_changes_apply_where_written() {
        // In a part, at the top level and from `#global`.
        assert_eq!(sounding("#part(violin)[ f4 g a b | #key(f, major) b a g f ]"), ["f4", "g4", "a4", "b4", "bf4", "a4", "g4", "f4"]);
        assert_eq!(sounding("#global[ s1 #key(a, major) ]\n#part(violin)[ c4 d e f | c d e f ]"), ["c5", "d5", "e5", "f5", "cs5", "d5", "e5", "fs5"]);
        // Variables follow the key where they are inserted.
        assert_eq!(sounding("#let x = [ f4 c ]\n#part(violin)[ #x r2 | #key(d, major) #x r2 ]"), ["f4", "c4", "fs4", "cs4"]);
    }

    #[test]
    fn key_changes_in_the_middle_of_a_bar() {
        // The key changes where it is written, not at the next barline.
        assert_eq!(sounding("#part(violin)[ f4 c #key(d, major) f c | f c f c ]"), ["f4", "c4", "fs4", "cs4", "fs4", "cs4", "fs4", "cs4"]);
        let (s, _) = build_src("#part(violin)[ f4 c #key(d, major) f c | f c f c ]");
        let st = &s.staves[0];
        assert_eq!(s.parts.len(), 1);
        assert_eq!(st.bars[0].inner_keys.len(), 1);
        assert_eq!(st.inner_keys.len(), 1);
        assert_eq!(st.inner_keys[0].0, Frac::new(1, 2));
        assert_eq!((st.inner_keys[0].1.fifths(), st.inner_keys[0].2.fifths()), (2, 0));
        assert_eq!(st.key_at(Frac::new(1, 4)).fifths(), 0);
        assert_eq!(st.key_at(Frac::new(1, 2)).fifths(), 2);
        assert_eq!(st.end_key(0).fifths(), 2);
        // The next bar continues in the new key: no change at its barline.
        assert!(!st.bars[1].key_change);
        assert!(!s.measures[1].key_change);
        // A transposing instrument: concert D major is written E major from there.
        let (s, _) = build_src("#part(clarinet)[ c4 f #key(d, major) f c ]");
        let st = &s.staves[0];
        assert_eq!((st.keys[0].fifths(), st.inner_keys[0].1.fifths()), (2, 4));
        let w: Vec<_> = st.voices[0].events.iter().map(|e| e.heads[0].written.name()).collect();
        assert_eq!(w, ["d5", "g5", "gs5", "ds5"]);
    }

    #[test]
    fn capo_changes_in_the_middle_of_a_bar() {
        let written = |s: &Score| -> Vec<String> { s.staves[0].voices.iter().flat_map(|v| &v.events).flat_map(|e| &e.heads).map(|h| h.written.name()).collect() };
        // Concert D major with a capo on 2 is written C major, then D major
        // from the note after the capo comes off.
        let src = "#key(d, major) #part(guitar)[ #capo(fret: 2) d4 f #capo(fret: 0) d f | d f d f ]";
        let (s, d) = build_src(src);
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(sounding(src)[..4], ["d4", "fs4", "d4", "fs4"]);
        assert_eq!(written(&s), ["c4", "e4", "d4", "fs4", "d4", "fs4", "d4", "fs4"]);
        let st = &s.staves[0];
        assert_eq!(st.inner_keys.iter().map(|k| (k.0, k.1.fifths(), k.2.fifths())).collect::<Vec<_>>(), [(Frac::new(1, 2), 2, 0)]);
        // The next bar goes on in the new key: no change at its barline.
        assert!(!st.bars[1].key_change && !s.measures[1].key_change);
        // With a key change in the same bar, before the capo and at it.
        let (s, _) = build_src("#key(d, major) #part(guitar)[ #capo(fret: 2) d4 #key(e, major) e #capo(fret: 4) e #key(a, major) #capo(fret: 0) a, ]");
        assert_eq!(written(&s), ["c4", "d4", "c4", "a3"]);
        assert_eq!(s.staves[0].inner_keys.iter().map(|k| k.1.fifths()).collect::<Vec<_>>(), [2, 0, 3]);
        // A capo written in the second voice moves both voices.
        let (s, _) = build_src("#key(d, major) #part(guitar)[ #voices[ d'2 d ][ d,2 #capo(fret: 2) d ] ]");
        assert_eq!(s.staves[0].inner_keys.len(), 1);
        // Notation at sounding pitch does not move.
        let mut style = Style::default();
        style.capo.notation = "sounding".into();
        let (doc, mut diags, sources) = crate::parser::parse("#key(d, major) #part(guitar)[ d4 f #capo(fret: 2) d f ]");
        let s = build(&sources, &doc, &Options::default(), &style, &mut diags);
        assert!(s.staves[0].inner_keys.is_empty());
        assert_eq!(written(&s), ["d4", "fs4", "d4", "fs4"]);
        // An octave moves the notes and leaves the key signature alone.
        let (s, _) = build_src("#key(d, major) #part(guitar)[ d4 f #capo(fret: 12) d' f ]");
        assert!(s.staves[0].inner_keys.is_empty());
        assert_eq!(written(&s), ["d4", "fs4", "d4", "fs4"]);
        // Chord symbols name the sounding chords throughout.
        let (s, _) = build_src("#key(d, major) #part(guitar)[ #chords[ D2 D ] d4 f #capo(fret: 2) d f ]");
        assert!(s.staves[0].chord_transposition.iter().all(|c| c.1.is_unison()));
    }

    #[test]
    fn transposing_instruments_follow_the_concert_key() {
        // Concert D major: the clarinet's `f` sounds F♯ and is written G♯ in E major.
        let (s, _) = build_src("#key(d, major) #part(clarinet)[ f4 fn ]");
        let h: Vec<_> = s.staves[0].voices[0].events.iter().map(|e| (e.heads[0].pitch.name(), e.heads[0].written.name())).collect();
        assert_eq!(h, [("fs4".to_string(), "gs4".to_string()), ("f4".to_string(), "g4".to_string())]);
        // Command arguments stay absolute.
        assert_eq!(sounding("#key(fs, minor) #part(violin)[ f4 g c ]"), ["fs4", "gs4", "cs5"]);
    }

    #[test]
    fn bare_note_beside_the_keys_accidental_warns() {
        let d = engrave_diags("#key(d, major) #part(violin)[ d4 fs e f | d1 ]");
        assert_eq!(codes(&d), [W0014], "{d:?}");
        assert!(d[0].suggestions[0].replacement == "n");
        // In another bar, or with a natural written, it is fine.
        assert!(engrave_diags("#key(d, major) #part(violin)[ d4 fs e d | f1 ]").is_empty());
        assert!(engrave_diags("#key(d, major) #part(violin)[ d4 fs e fn | f1 ]").is_empty());
        assert!(engrave_diags("#part(violin)[ d4 fs e f | d1 ]").is_empty());
    }

    #[test]
    fn migrate_suggests_key_relative_spellings() {
        let src = "#key(d, major) #part(violin)[ d4 f fs fn | cs!4 bf c cn | #key(c, major) bn b fs f ]";
        let opts = Options { legacy_pitch: true, ..Default::default() };
        let diags = match crate::engrave(src, &opts) {
            Ok(o) => o.diagnostics,
            Err(d) => d,
        };
        let mut out = src.to_string();
        let mut sugg: Vec<_> = diags.iter().filter(|d| d.code == W0015).map(|d| d.suggestions[0].clone()).collect();
        sugg.sort_by(|a, b| b.start.cmp(&a.start));
        for s in sugg {
            out.replace_range(s.start..s.end, &s.replacement);
        }
        assert_eq!(out, "#key(d, major) #part(violin)[ d4 fn f fn! | c!4 bf cn cn! | #key(c, major) b! b fs f ]");
        // The rewritten source sounds as the old one did, read the old way.
        let old = |src: &str| {
            let (doc, mut diags, sources) = crate::parser::parse(src);
            let s = build(&sources, &doc, &opts, &Style::default(), &mut diags);
            s.staves[0].voices[0].events.iter().map(|e| (e.heads[0].pitch, e.heads[0].force)).collect::<Vec<_>>()
        };
        let new = |src: &str| {
            let (s, _) = build_src(src);
            s.staves[0].voices[0].events.iter().map(|e| (e.heads[0].pitch, e.heads[0].force)).collect::<Vec<_>>()
        };
        assert_eq!(old(src), new(&out));
    }

    /// The pitches of every note, by staff and voice.
    fn octaves(src: &str, opts: &Options) -> Vec<Vec<i32>> {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let s = build(&sources, &doc, opts, &Style::default(), &mut diags);
        assert!(!diags.iter().any(|d| d.is_error()), "{src}: {diags:?}");
        s.staves.iter().flat_map(|s| &s.voices).map(|v| v.events.iter().filter_map(|e| e.heads.first()).map(|h| h.pitch.diatonic()).collect()).collect()
    }

    #[test]
    fn the_first_note_is_read_from_the_clef_the_staff_starts_with() {
        let first = |src: &str| octaves(src, &Options::default()).iter().filter_map(|v| v.first().copied()).collect::<Vec<_>>();
        // c is 28 on middle C, 21 and 35 an octave from it.
        for (src, want) in [
            ("#part(cello)[ c1 ]", vec![21]),
            ("#part(cello)[ #clef(treble) c1 ]", vec![35]),
            ("#part(cello)[ #clef(tenor) c1 ]", vec![28]),
            ("#part(violin)[ #clef(bass) c1 | #clef(treble) c1 ]", vec![21]),
            // Wherever it is among the settings, and from a variable.
            ("#part(cello)[ #meter(4/4) #key(g, major) #clef(treble) #tempo(4=60) c1 ]", vec![35]),
            ("#let start = [ #clef(treble) ]\n#part(cello)[ #start c1 ]", vec![35]),
            // The staff's own clef, and a clef later on, change nothing.
            ("#part(cello)[ #clef(auto) c1 ]", vec![21]),
            ("#part(cello)[ r1 | #clef(treble) c1 ]", vec![21]),
            ("#part(cello)[ c2 #clef(treble) c2 ]", vec![21]),
            // It gives no pitch.
            ("#part(violin)[ #clef(percussion) c1 ]", vec![35]),
            // Each staff has its own, and its voices share it.
            ("#part(piano)[ #staff[ #clef(bass) c1 ] #staff[ #clef(treble) c1 ] ]", vec![21, 35]),
            ("#part(piano)[ #staff[ #clef(bass) #voices[ c1 ][ e1 ] ] #staff[ c1 ] ]", vec![21, 23, 21]),
            ("#part(piano)[ #staff[ #voices[ #clef(bass) c1 ][ e1 ] ] #staff[ c1 ] ]", vec![21, 23, 21]),
            // At sounding pitch: a guitar sounds an octave lower.
            ("#part(guitar)[ c1 ]", vec![28, 28]),
            ("#part(bass-clarinet)[ #clef(bass) c1 ]", vec![14]),
            // A staff added to an instrument with one.
            ("#part(double-bass)[ #staff[ c1 ] #staff[ c1 ] ]", vec![14, 14]),
        ] {
            assert_eq!(first(src), want, "{src}");
        }
        // After a change to an instrument that is read afresh, as at the start.
        let after = |src: &str| octaves(src, &Options::default()).iter().filter_map(|v| v.last().copied()).collect::<Vec<_>>();
        assert_eq!(after("#part(drumset)[ sn1 | r1 | #instrument-change(vibraphone) #clef(bass) c1 ]"), [35, 21], "the snare's place, then c");
    }

    #[test]
    fn migrate_keeps_the_octave_of_a_first_note() {
        let old = Options { legacy_octaves: true, ..Default::default() };
        let drop = |src: &str| -> Vec<(usize, usize, String)> {
            let out = crate::engrave(src, &old).unwrap();
            let mut s: Vec<_> = out.diagnostics.iter().filter(|d| d.code == W0029).map(|d| &d.suggestions[0]).map(|s| (s.start, s.end, s.replacement.clone())).collect();
            s.sort();
            s.dedup();
            s
        };
        for (src, want) in [
            ("#part(cello)[ #clef(tenor) cs'4v1 d | c1 ]", "#part(cello)[ #clef(tenor) cs4v1 d | c1 ]"),
            ("#part(cello)[ #clef(treble) c4 d ]", "#part(cello)[ #clef(treble) c,,4 d ]"),
            ("#part(violin)[ #clef(bass) <c!,, e g>4 d ]", "#part(violin)[ #clef(bass) <c! e g>4 d ]"),
            ("#part(piano)[ #staff[ #clef(bass) #voices[ f#1 ][ e1 ] ] #staff[ c1 ] ]", "#part(piano)[ #staff[ #clef(bass) #voices[ f#'1 ][ e''1 ] ] #staff[ c1 ] ]"),
            ("#part(double-bass)[ #staff[ c1 ] #staff[ c1 ] ]", "#part(double-bass)[ #staff[ c1 ] #staff[ c'1 ] ]"),
            ("#part(cello)[ #clef(bass) c4 d | #clef(treble) c1 ]", "#part(cello)[ #clef(bass) c4 d | #clef(treble) c1 ]"),
        ] {
            let mut now = src.to_string();
            for (s, e, r) in drop(src).into_iter().rev() {
                now.replace_range(s..e, &r);
            }
            assert_eq!(now, want);
            assert_eq!(octaves(&now, &Options::default()), octaves(src, &old), "{now}");
        }
    }

    #[test]
    fn harp_opening_worked_out_from_key_and_notes() {
        // E♭ major, with an A♮ in the music: the A pedal is natural.
        let (s, d) = build_src("#key(ef, major)\n#part(harp)[ #staff[ g4 an b c ] #staff[ e,1 ] ]");
        assert!(codes(&d).is_empty(), "{d:?}");
        let p = pedals_at(&s);
        assert_eq!(p.len(), 1);
        // C D E F G A B
        assert_eq!(p[0].1, [Some(0), Some(0), Some(-1), Some(0), Some(0), Some(0), Some(-1)]);
        assert!(p[0].2, "an opening nobody wrote is generated");
    }

    #[test]
    fn harp_notes_checked_against_pedals() {
        let (_, d) = build_src("#part(harp)[ #staff[ #pedals(\"d cs b | e f g a\") c4 c c c | #pedals(\"cn\") c1 ] #staff[ c,1 | c1 ] ]");
        // One warning for the C♮s while the C pedal is sharp, none after the change.
        assert_eq!(codes(&d), vec![W0011], "{d:?}");
        // Enharmonic spelling: B♯ is played by the B string, sharp.
        let (_, d) = build_src("#part(harp)[ #staff[ #pedals(\"d c bs | e f g a\") bs4 c ] #staff[ r1 ] ]");
        assert!(codes(&d).is_empty(), "{d:?}");
        // Checking off.
        let d = engrave_diags("#set pedals(check: off)\n#part(harp)[ #staff[ #pedals(\"d cs b | e f g a\") c1 ] #staff[ r1 ] ]");
        assert!(codes(&d).is_empty(), "{d:?}");
    }

    #[test]
    fn harp_pedal_changes() {
        // Two pedals of the left foot at once.
        let (_, d) = build_src("#part(harp)[ #staff[ #pedals(\"d c b | e f g a\") c1 | #pedals(\"cs ds\") cs1 ] #staff[ r1 | r1 ] ]");
        assert_eq!(codes(&d), vec![W0012], "{d:?}");
        // Automatic changes go in the last rest before the note.
        let src = "#set pedals(auto-changes: true)\n#part(harp)[ #staff[ #pedals(\"d c b | e f g a\") c2 r4 r4 | cs1 ] #staff[ r1 | r1 ] ]";
        assert!(codes(&engrave_diags(src)).is_empty());
        let (doc, mut d, sources) = crate::parser::parse(src);
        let mut style = Style::default();
        style.pedals.auto_changes = true;
        let s = build(&sources, &doc, &Options::default(), &style, &mut d);
        let p = pedals_at(&s);
        let change = p.iter().find(|p| p.1[0] == Some(1)).expect("a change to C♯");
        assert_eq!(change.0, Frac::new(3, 4));
        assert!(change.2);
    }

    #[test]
    fn harp_reminder_after_tacet() {
        let (s, _) = build_src("#part(harp)[ #staff[ #pedals(\"d c b | e f g a\") c1 | R1*8 | c1 ] #staff[ r1 | R1*8 | r1 ] ]");
        let p = pedals_at(&s);
        assert_eq!(p.len(), 2, "{p:?}");
        assert_eq!(p[1].0, Frac::int(9));
        assert!(p[1].1.iter().all(Option::is_some));
    }

    #[test]
    fn pedals_and_drawbars_elsewhere() {
        let (s, d) = build_src("#part(flute)[ #pedals(\"cs\") c1 ]");
        assert_eq!(codes(&d), vec![W0006]);
        assert!(pedals_at(&s).is_empty());
        let (_, d) = build_src("#part(organ)[ #staff[ #drawbars(\"888000000\") c1 ] #staff[ r1 ] #staff[ r1 ] ]");
        assert_eq!(codes(&d), vec![W0006]);
        let (s, d) = build_src("#part(drawbar-organ)[ #staff[ #drawbars(\"88 8000 000\") c1 ] #staff[ r1 ] ]");
        assert!(codes(&d).is_empty(), "{d:?}");
        assert_eq!(s.staves[0].voices[0].events[0].drawbars[0].digits, vec![8, 8, 8, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn organ_texts_go_on_the_next_note() {
        let (s, d) = build_src("#part(organ)[ #staff[ c4 #manual(gt) d #stops(add: \"Trumpet 8'\", off: \"Mixture\") e f ] #staff[ r1 ] #staff[ r1 ] ]");
        assert!(codes(&d).is_empty(), "{d:?}");
        let t = texts(&s, 0);
        assert_eq!(t[0], (Frac::new(1, 4), "#\"Gt.\"".to_string()));
        assert_eq!(t[1], (Frac::new(1, 2), "\\+ #\"Trumpet 8′\" − #\"Mixture\"".to_string()));
        let (s, _) = build_src("#part(organ)[ #staff[ #manual(sw) #registration(sw: \"Oboe 8'\", ped: [_Bourdon_ 16'], couplers: (\"Sw/Ped\")) c1 ] #staff[ r1 ] #staff[ r1 ] ]");
        let t: Vec<String> = texts(&s, 0).into_iter().map(|t| t.1).collect();
        // The manual nearest the staff, then the registration, one block.
        assert_eq!(t, vec!["#\"Sw.\"", "#box[*Sw.* #\"Oboe 8′\"\n#linebreak()\n*Ped.* _Bourdon_ 16′\n#linebreak()\n#\"Sw./Ped.\"\n]"]);
    }

    #[test]
    fn stop_jambs_list_every_knob() {
        let (s, d) = build_src("#part(organ)[ #staff[ #stop-jamb(gt: \"+Principal 8', Mixture IV\", ped: (\"+ Subbass 16'\"), couplers: \"+Sw/Gt\") c1 ] #staff[ r1 ] #staff[ r1 ] ]");
        assert!(codes(&d).is_empty(), "{d:?}");
        let j = &s.staves[0].voices[0].events[0].stop_jambs[0].0;
        let knobs = |l: &[ast::StopKnob]| l.iter().map(|k| (k.label.clone(), k.drawn)).collect::<Vec<_>>();
        let k = |l: &str, d: bool| (l.to_string(), d);
        assert_eq!(j.divisions.iter().map(|x| x.0).collect::<Vec<_>>(), ["gt", "ped"]);
        assert_eq!(knobs(&j.divisions[0].1), [k("Principal 8′", true), k("Mixture IV", false)]);
        assert_eq!(knobs(&j.divisions[1].1), [k("Subbass 16′", true)]);
        assert_eq!(knobs(&j.couplers), [k("Sw./Gt.", true)]);
        let (_, d) = build_src("#part(organ)[ #staff[ #stop-jamb(placement: system) c1 ] #staff[ r1 ] #staff[ r1 ] ]");
        assert_eq!(codes(&d), vec![E0206]);
    }

    #[test]
    fn instrument_option_and_changes() {
        let (s, d) = build_src("#key(c, major)\n#part(reed1, name: \"Reed 1\", instrument: clarinet)[ c'1 | r2 #instrument-change(clarinet-a) r2 | c1 | r1 | #instrument-change(clarinet) c1 ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let p = &s.parts[0];
        assert_eq!((p.instrument.id, p.name.as_str()), ("clarinet", "Reed 1"));
        // Only rests before it in its bar: the change takes effect at the bar line.
        assert_eq!(p.changes[0].time, Frac::int(1));
        assert_eq!(p.instrument_at(Frac::int(2)).id, "clarinet-a");
        assert_eq!(p.names_at(Frac::int(2)).0, "Clarinet in A");
        // Back to the first instrument: the part's own names.
        assert_eq!(p.names_at(Frac::int(4)).0, "Reed 1");
        // Written keys: D major on the B♭ clarinet, E♭ major on the A clarinet.
        let st = &s.staves[0];
        assert_eq!((st.keys[0].fifths(), st.keys[2].fifths(), st.keys[4].fifths()), (2, -3, 2));
        assert!(st.bars[1].key_change && st.bars[4].key_change);
        let ev = &st.voices[0].events;
        assert_eq!(ev.iter().find(|e| e.time == Frac::int(2)).unwrap().heads[0].written.name(), "ef6");
        // The warning in the rest before, the name at the first note.
        let t = texts(&s, 0);
        assert!(t.contains(&(Frac::int(1), "To Clarinet in A".into())), "{t:?}");
        assert!(t.contains(&(Frac::int(2), "Clarinet in A".into())), "{t:?}");
        assert!(t.contains(&(Frac::int(3), "To Clarinet in B♭".into())) || t.iter().any(|(t, x)| *t == Frac::int(3) && x.starts_with("To ")), "{t:?}");
    }

    #[test]
    fn instrument_change_text_and_clef() {
        let src = "#set instrument-change(supplement: [Muta in], short: true)\n#show instrument-label: none\n#part(flute2, instrument: flute)[ c''1 | r1 | #instrument-change(alto-flute, short: \"A. Fl.\") c1 ]";
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let style = crate::resolve_style(&doc, &sources, &Options::default(), &mut diags);
        let s = build(&sources, &doc, &Options::default(), &style, &mut diags);
        assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
        assert_eq!(texts(&s, 0), vec![(Frac::int(1), "Muta in A. Fl.".to_string())]);
        assert_eq!(s.staves[0].voices[0].events.iter().flat_map(|e| &e.texts).map(|m| m.role).collect::<Vec<_>>(), vec!["instrument-change"]);
        assert_eq!(s.parts[0].names_at(Frac::int(2)).1, "A. Fl.");
        // Viola ↔ violin changes clef at the change.
        let (s, d) = build_src("#part(violin)[ c'1 | r1 | #instrument-change(viola) c,1 ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        assert_eq!(s.staves[0].clefs.last().map(|c| (c.0, c.1)), Some((Frac::int(2), ClefKind::Alto)));
        // The warning prefers a whole-bar rest to the first rest, and fits its bar.
        let (s, d) = build_src("#part(flute)[ c''2 r2 | r1 | #instrument-change(piccolo) c1 ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let e = s.staves[0].voices[0].events.iter().find(|e| !e.texts.is_empty()).unwrap();
        assert_eq!((e.kind, e.time), (EvKind::MeasureRest, Frac::int(1)));
        assert!(e.texts[0].fit_bar);
        // `#show instrument-change: none` leaves the warning out, here only in
        // the full score.
        let src = "#show score: it => { show instrument-change: none; it }\n#part(flute)[ c''1 | r1 | #instrument-change(piccolo) c1 ]";
        let out = crate::engrave(src, &Options::default()).unwrap();
        let roles: Vec<&str> = out.systems.iter().flat_map(|s| &s.texts).map(|t| t.role).collect();
        assert!(!roles.contains(&"instrument-change") && roles.contains(&"instrument-label"), "{roles:?}");
        let out = crate::engrave(src, &Options { part: Some("flute".into()), ..Default::default() }).unwrap();
        assert!(out.systems.iter().flat_map(|s| &s.texts).any(|t| t.role == "instrument-change" && t.text == "To Piccolo"));
    }

    #[test]
    fn instrument_changes_that_are_errors() {
        // Music on a staff the new instrument does not have.
        let (_, d) = build_src("#part(piano)[ #staff[ c'1 | #instrument-change(flute) c1 ] #staff[ c1 | c1 ] ]");
        assert!(d.iter().any(|d| d.is_error() && d.full_text().contains("Flute has one staff")), "{d:?}");
        // Drums or pitches: the other voices must know which.
        let (_, d) = build_src("#part(p, instrument: piano)[ #staff[ c'1 | c1 ] #staff[ c1 | #instrument-change(triangle) s1 ] ]");
        assert!(d.iter().any(|d| d.is_error() && d.full_text().contains("first voice")), "{d:?}");
        let (_, d) = build_src("#part(flute)[ c''1 | #instrument-change(picolo) c1 ]");
        assert!(d.iter().any(|d| d.full_text().contains("did you mean `piccolo`")), "{d:?}");
        // The old set rule and the bare name are read as the command, with a fix.
        for old in ["#instrument", "#set instrument"] {
            let src = format!("#part(p, instrument: piano)[ c''1 | {old}(triangle) x1 ]");
            let (_, d) = build_src(&src);
            let errors: Vec<_> = d.iter().filter(|d| d.is_error()).collect();
            assert_eq!(errors.len(), 1, "{old}: {d:?}");
            assert_eq!(errors[0].code, E0114);
            let s = &errors[0].suggestions[0];
            assert_eq!((&src[s.start..s.end], s.replacement.as_str()), (old, "#instrument-change"));
        }
        // A label that is not an instrument asks for `instrument:`.
        let (_, d) = build_src("#part(reed1)[ c1 ]");
        assert!(d.iter().any(|d| d.full_text().contains("instrument: clarinet")), "{d:?}");
    }

    #[test]
    fn chords_lines() {
        let (s, d) = build_src(r#"#chords[ "C" s2 "G7" s2 | "C" s1 ]
#part(violin)[ c1 | #chords(place: below)[ s2 "F" s2 ] d1 ]"#);
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        assert_eq!(s.chords, vec![(Frac::ZERO, "C".to_string()), (Frac::new(1, 2), "G7".to_string()), (Frac::int(1), "C".to_string())]);
        let st = &s.staves[0];
        // The staff's line is a voice of its own, after the music.
        assert_eq!(st.voices.len(), 2);
        assert_eq!(st.voices[0].chords, None);
        let line = &st.voices[1];
        assert_eq!(line.chords, Some(false));
        let ev = line.events.iter().find(|e| e.chord_symbol.is_some()).unwrap();
        assert_eq!((ev.time, ev.chord_symbol.as_deref()), (Frac::new(3, 2), Some("F")));
    }

    #[test]
    fn numerals_and_figures_keep_time() {
        let (s, d) = build_src("#numerals[ I 2 V7 2 | I 1 ]\n#part(cello)[ c2 #figures[6] c #numeral[V] | #figured-bass[ 2 <7>2 ] c1 ]");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(s.chords.iter().map(|(t, c)| (*t, c.as_str())).collect::<Vec<_>>(), [(Frac::ZERO, "I"), (Frac::new(1, 2), "V7"), (Frac::int(1), "I")]);
        assert!(s.chord_kinds.iter().all(|k| *k == SymbolKind::Numerals));
        let mut own: Vec<_> = s.staves[0].voices.iter().map(|v| (v.symbols, v)).flat_map(|(k, v)| v.events.iter().filter_map(move |e| Some((e.time, k, e.chord_symbol.clone()?)))).collect();
        own.sort_by_key(|o| o.0);
        assert_eq!(own, [(Frac::ZERO, SymbolKind::Figures, "6".into()), (Frac::new(1, 2), SymbolKind::Numerals, "V".into()), (Frac::new(3, 2), SymbolKind::Figures, "7".into())]);
        // They hold no notes, so they are no part of the music's bars; one
        // with no time of its own says so.
        let (_, d) = build_src("#part(cello)[ #numerals[ I V 1 ] c1 ]");
        assert!(d.iter().any(|d| d.code == "W0006"), "{d:?}");
    }

    #[test]
    fn attached_and_unattached_marks_on_spacers() {
        // `-`, `^`, `_` attach a mark to the start of its spacer; on its own
        // a mark goes where it is written, after the spacer before it.
        let (s, d) = build_src(r#"#global[ s1-"a" s1 "b" S*2^"c" 1 "d" ]
#chords[ C *2 F 1 | G7 ]
#part(violin)[ #staff[ #dynamics[ p 1 | 2 < 2 | f S | *2-mf ] c1 | c1 | c1 | c1 | c1 | c1 | c1 ] ]"#);
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let marks: Vec<(Frac, &str)> = s.marks.iter().filter_map(|(t, m)| match m { Mark::Text(m) => Some((*t, m.text.as_str())), _ => None }).collect();
        assert_eq!(marks, vec![(Frac::ZERO, "a"), (Frac::int(2), "b"), (Frac::int(2), "c"), (Frac::int(5), "d")]);
        // A symbol after the last spacer still goes where the line ends.
        let ch: Vec<(Frac, &str)> = s.chords.iter().map(|(t, c)| (*t, c.as_str())).collect();
        assert_eq!(ch, vec![(Frac::ZERO, "C"), (Frac::int(2), "F"), (Frac::int(3), "G7")]);
        let line = s.staves[0].voices.iter().find(|v| v.events.iter().any(|e| !e.dynamics.is_empty())).unwrap();
        let dynamics: Vec<(Frac, &str)> = line.events.iter().flat_map(|e| e.dynamics.iter().map(move |d| (e.time, d.as_str()))).collect();
        assert_eq!(dynamics, vec![(Frac::ZERO, "p"), (Frac::int(2), "f"), (Frac::int(3), "mf")]);
        // The crescendo starts at beat 3 of bar 2 and ends at the forte.
        let h = &line.hairpins[0];
        assert_eq!((line.events[h.start].time, line.events[h.end].time), (Frac::new(3, 2), Frac::int(2)));
        // `!f>` ends one hairpin on the forte and starts the next there.
        let (s, d) = build_src("#part(violin)[ #dynamics[ p< 2 !f> 2 | !p 1 ] c1 | c1 ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let line = s.staves[0].voices.iter().find(|v| !v.hairpins.is_empty()).unwrap();
        let spans: Vec<(Frac, Frac)> = line.hairpins.iter().map(|h| (line.events[h.start].time, line.events[h.end].time)).collect();
        assert_eq!(spans, vec![(Frac::ZERO, Frac::new(1, 2)), (Frac::new(1, 2), Frac::int(1))]);
    }

    #[test]
    fn staff_and_system_text() {
        let (s, d) = build_src(r#"#global[ s1^"Fine" ]
#part(violin)[ c4^"dolce" d #markup(system: true)[rit.] e f ]"#);
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let ev = &s.staves[0].voices[0].events;
        assert_eq!(ev[0].texts[0].text, "dolce");
        assert!(ev[1].texts.is_empty());
        let marks: Vec<(Frac, &str)> = s.marks.iter().filter_map(|(t, m)| match m { Mark::Text(m) => Some((*t, m.text.as_str())), _ => None }).collect();
        assert_eq!(marks, vec![(Frac::ZERO, "Fine"), (Frac::new(1, 4), "rit.")]);
    }

    #[test]
    fn bar_filling_rests_are_measure_rests() {
        // `build_src` with the source's settings.
        let build_src = |src: &str| {
            let (doc, mut diags, sources) = crate::parser::parse(src);
            let opts = Options::default();
            let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
            let s = build(&sources, &doc, &opts, &style, &mut diags);
            (s, diags)
        };
        let kinds = |src: &str| -> Vec<EvKind> {
            let (s, d) = build_src(src);
            assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
            s.staves[0].voices[0].events.iter().map(|e| e.kind).collect()
        };
        use EvKind::{MeasureRest as M, Note as N, Rest as Rr};
        // `r1` in 4/4 and `r2.` in 6/8 or 3/4 read as `R`.
        assert_eq!(kinds("#part(flute)[ c1 | r1 | R ]"), vec![N, M, M]);
        assert_eq!(kinds("#meter(6/8) #part(flute)[ c2. | r2. | r4. r ]"), vec![N, M, Rr, Rr]);
        assert_eq!(kinds("#meter(3/4) #part(flute)[ r2. | r2 r4 ]"), vec![M, Rr, Rr]);
        // A rest across barlines is cut there; each bar it fills is a bar rest.
        assert_eq!(kinds("#meter(2/4) #part(flute)[ r1 | c2 ]"), vec![M, M, N]);
        // A rest that fills a pickup bar keeps its written value.
        assert_eq!(kinds("#partial(4) #part(flute)[ r4 | c1 ]"), vec![Rr, N]);
        // `R` there is the rests the pickup lasts, on the last beats of the bar.
        let durs = |src: &str| -> Vec<(EvKind, Frac)> { build_src(src).0.staves[0].voices[0].events.iter().map(|e| (e.kind, e.dur)).collect() };
        let f = Frac::new;
        assert_eq!(durs("#partial(4) #part(flute)[ R | c1 ]"), vec![(Rr, f(1, 4)), (N, f(1, 1))]);
        assert_eq!(durs("#partial(4.) #part(flute)[ R | R ]"), vec![(Rr, f(1, 8)), (Rr, f(1, 4)), (M, f(1, 1))]);
        assert_eq!(durs("#meter(6/8) #partial(4.) #part(flute)[ R | R ]"), vec![(Rr, f(3, 8)), (M, f(3, 4))]);
        assert_eq!(durs("#part(flute)[ c1 || #partial(2.) R | c1 ]")[1..3], [(Rr, f(1, 4)), (Rr, f(1, 2))]);
        // Or a full-bar rest, whichever way it is written.
        for set in ["whole", "hidden"] {
            for rest in ["R", "r4"] {
                assert_eq!(kinds(&format!("#set rests(pickup: {set}) #partial(4) #part(flute)[ {rest} | c1 ]")), vec![M, N], "{set} {rest}");
            }
        }
        // Second voices too, and the bar rest then avoids the other voice.
        let (s, _) = build_src("#part(flute)[ #voices[ c''2 d | e1 ][ r1 | c1 ] ]");
        assert_eq!(s.staves[0].voices[1].events[0].kind, M);
        // A bar of only such rests is folded into a multi-bar rest like `R*n`.
        let (s, _) = build_src("#part(flute)[ c1 | r1 | r1 | c1 ]");
        assert!(s.staves[0].voices[0].events[1..3].iter().all(|e| e.kind == M));
    }

    #[test]
    fn tuplets_of_rests_are_plain_rests() {
        // `build_src` with the source's settings.
        let build_src = |src: &str| {
            let (doc, mut diags, sources) = crate::parser::parse(src);
            let opts = Options::default();
            let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
            let s = build(&sources, &doc, &opts, &style, &mut diags);
            (s, diags)
        };
        use EvKind::{MeasureRest as M, Note as N, Rest as Rr};
        let f = Frac::new;
        // The events, how many tuplets there are, and the codes of the warnings.
        let read = |src: &str| {
            let (s, d) = build_src(src);
            assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
            let v = &s.staves[0].voices[0];
            for (i, t) in v.tuplets.iter().enumerate() {
                assert!(v.events[t.first..=t.last].iter().any(|e| e.tuplet == Some(i)) || v.tuplets.len() > 1);
            }
            (v.events.iter().map(|e| (e.kind, e.time, e.dur)).collect::<Vec<_>>(), v.tuplets.len(), d.iter().map(|d| d.code).collect::<Vec<_>>())
        };
        let one = |music: &str| read(&format!("#part(flute)[ {music} ]"));
        let z = Frac::ZERO;
        // Filling a bar, alone or several together.
        assert_eq!(one("#tuplet(3)[ r2 r r ] | c1"), (vec![(M, z, f(1, 1)), (N, f(1, 1), f(1, 1))], 0, vec![W0025]));
        assert_eq!(one("#tuplet(3)[ r4 r r r r r ] | c1").0[0], (M, z, f(1, 1)));
        assert_eq!(one("#tuplet(3)[ r4 r r ] #tuplet(3)[ r4 r r ] | c1"), (vec![(M, z, f(1, 1)), (N, f(1, 1), f(1, 1))], 0, vec![W0025, W0025]));
        assert_eq!(one("#tuplet(3)[ r1 r r ] | c1").0[..2], [(M, z, f(1, 1)), (M, f(1, 1), f(1, 1))]);
        // Less than a bar: rests on the beats.
        assert_eq!(one("#tuplet(3)[ r8 r r ] c2.").0[0], (Rr, z, f(1, 4)));
        assert_eq!(one("c4 #tuplet(3)[ r4 r r ] d").0[1..3], [(Rr, f(1, 4), f(1, 4)), (Rr, f(1, 2), f(1, 4))]);
        // Only the tuplets without notes; the others keep their notes.
        let (ev, n, d) = one("#tuplet(3)[ c8 d e r r r r8 d e ] f4");
        assert_eq!((ev.len(), ev[3], n, d), (8, (Rr, f(1, 4), f(1, 4)), 2, vec![W0025]));
        // Inside another tuplet: a rest of that one. A tuplet of such tuplets goes too.
        let (ev, n, _) = one("#tuplet(3)[ c8 #tuplet(3)[ r16 r r ] d8 ] e2.");
        assert_eq!((ev[1], n), ((Rr, f(1, 12), f(1, 12)), 1));
        assert_eq!(one("#tuplet(3)[ r8 #tuplet(3)[ r16 r r ] r8 ] e2.").0[0], (Rr, z, f(1, 4)));
        // Kept where something would be lost, or no rests add up to it.
        assert_eq!(one("#tuplet(3)[ r8 r-p r ] c2.").1, 1);
        assert_eq!(one("#tuplet(3)[ r8 r ] c2.").1, 1);
        // Slurs, hairpins and lyrics after it stay on their notes.
        let (s, _) = build_src("#part(flute)[ #tuplet(3)[ r8 r r ] c4( d-< e)-f ]");
        let v = &s.staves[0].voices[0];
        assert_eq!((v.slurs[0], v.hairpins[0].start, v.hairpins[0].end), ((1, 3), 2, 3));
        // As written, without a warning.
        assert_eq!(read("#set tuplets(rests: written) #part(flute)[ #tuplet(3)[ r2 r r ] ]").1, 1);
        assert!(read("#set tuplets(rests: written) #part(flute)[ #tuplet(3)[ r2 r r ] ]").2.is_empty());
        // Once for a guitar's notation and tab.
        assert_eq!(read("#part(guitar)[ #tuplet(3)[ r2 r r ] ]").2, [W0025]);
    }

    #[test]
    fn bar_repeats_take_whole_bars() {
        let kinds = |src: &str| -> (Vec<(EvKind, Frac)>, Vec<&'static str>) {
            let (s, d) = build_src(src);
            (s.staves[0].voices[0].events.iter().map(|e| (e.kind, e.time)).collect(), d.iter().map(|d| d.code).collect())
        };
        let br = |bars, index, run| EvKind::BarRepeat { bars, index, run };
        let (ev, d) = kinds("#part(violin)[ c1 | bar-repeat | bar-repeat | #bar-repeat(times: 2) ]");
        assert!(d.is_empty(), "{d:?}");
        let runs: Vec<EvKind> = ev[1..].iter().map(|e| e.0).collect();
        assert_eq!(runs, vec![br(1, 0, 1), br(1, 0, 2), br(1, 0, 3), br(1, 0, 4)]);
        assert_eq!(ev[4].1, Frac::int(4));
        // Any number of bars: five bars of a five-bar repeat, in 3/4.
        let (ev, d) = kinds("#meter(3/4) #part(violin)[ c2. | d | e | f | g | #bar-repeat(5) | a ]");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(ev[5..10].iter().map(|e| e.0).collect::<Vec<_>>(), (0..5).map(|i| br(5, i, 1)).collect::<Vec<_>>());
        assert_eq!(ev[10].1, Frac::new(30, 4));
        // Out of place: mid-bar, or with too few bars before it.
        assert!(kinds("#part(violin)[ c2 #bar-repeat ]").1.contains(&W0017));
        assert!(kinds("#part(violin)[ c1 | #bar-repeat(2) ]").1.contains(&W0017));
    }

    #[test]
    fn counts_cover_their_bars() {
        let (s, d) = build_src("#part(violin)[ c1 | #count(2, from: 2)[ d1 | bar-repeat | bar-repeat ] | e1 ]");
        assert!(d.is_empty(), "{d:?}");
        let c = &s.staves[0].voices[0].counts;
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].start, c[0].end, c[0].every, c[0].from), (Frac::int(1), Frac::int(4), Some(2), 2));
    }

    #[test]
    fn rhythm_slashes_fall_on_beats() {
        let slashes = |src: &str| -> Vec<Frac> {
            let (s, d) = build_src(src);
            assert!(d.is_empty(), "{d:?}");
            s.staves[0].voices[0].events.iter().filter(|e| e.kind == EvKind::Slash).map(|e| e.dur).collect()
        };
        let q = Frac::new(1, 4);
        let dq = Frac::new(3, 8);
        let e = Frac::new(1, 8);
        assert_eq!(slashes("#part(guitar)[ / / / / ]"), vec![q; 4]);
        assert_eq!(slashes("#part(guitar)[ #slashes(2) ]"), vec![q; 8]);
        assert_eq!(slashes("#meter(6/8) #part(guitar)[ #slashes ]"), vec![dq; 2]);
        assert_eq!(slashes("#meter(2+2+3/8) #part(guitar)[ #slashes ]"), vec![q, q, dq]);
        assert_eq!(slashes("#meter(cut) #part(guitar)[ #slashes ]"), vec![Frac::new(1, 2); 2]);
        // From the middle of a beat to its end; an explicit length.
        assert_eq!(slashes("#part(guitar)[ c8 / / /2 ]"), vec![e, q, Frac::new(1, 2)]);
        // Notes keep their own carried duration.
        let (s, _) = build_src("#part(guitar)[ c8 /2 d e /8 ]");
        let durs: Vec<Frac> = s.staves[0].voices[0].events.iter().map(|e| e.dur).collect();
        assert_eq!(durs, vec![e, Frac::new(1, 2), e, e, e]);
    }

    #[test]
    fn relative_pitch() {
        let (s, _) = build_src("#part(violin)[ c4 e g c' b, ]");
        let ev = &s.staves[0].voices[0].events;
        let names: Vec<_> = ev.iter().map(|e| e.heads[0].pitch.name()).collect();
        assert_eq!(names, vec!["c5", "e5", "g5", "c7", "b5"]);
    }

    #[test]
    fn bare_duration_repeats_the_last_note() {
        let (s, d) = build_src("#part(violin)[ a2 4 8. b16 | <c e g>2 4 r8 8 ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let ev = &s.staves[0].voices[0].events;
        let names = |e: &Event| e.heads.iter().map(|h| h.pitch.name()).collect::<Vec<_>>().join(" ");
        let got: Vec<_> = ev.iter().map(|e| (names(e), e.dur)).collect();
        let (q, e8, de, s16, h) = (Frac::new(1, 4), Frac::new(1, 8), Frac::new(3, 16), Frac::new(1, 16), Frac::new(1, 2));
        assert_eq!(
            got,
            vec![
                ("a4".into(), h),
                ("a4".into(), q),
                ("a4".into(), de),
                ("b4".into(), s16),
                ("c5 e5 g5".into(), h),
                ("c5 e5 g5".into(), q),
                (String::new(), e8),
                // After a rest, the rest.
                (String::new(), e8),
            ]
        );
        let kinds = |src: &str| {
            let (s, d) = build_src(src);
            assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
            s.staves[0].voices[0].events.iter().map(|e| (e.kind, e.dur)).collect::<Vec<_>>()
        };
        assert_eq!(kinds("#part(violin)[ a4 r8 8 2 ]"), vec![(EvKind::Note, q), (EvKind::Rest, e8), (EvKind::Rest, e8), (EvKind::Rest, h)]);
        assert_eq!(kinds("#part(violin)[ R 4 a2. ]")[1], (EvKind::Rest, q));
        assert_eq!(kinds("#part(violin)[ s2 4 a4 ]")[1], (EvKind::Skip, q));
        assert_eq!(kinds("#part(violin)[ /2 4 a4 ]")[1], (EvKind::Slash, q));
        // The next pitch is relative to the repeated note.
        let (s, _) = build_src("#part(violin)[ c''4 8 d ]");
        let ev = &s.staves[0].voices[0].events;
        assert_eq!(ev[2].heads[0].pitch.name(), "d7");
        assert_eq!(ev[2].dur, Frac::new(1, 8));
    }

    #[test]
    fn bare_duration_ties_and_accidentals() {
        let (s, _) = build_src("#part(violin)[ fs4~ 4 8 8 4 | 4 r2. ]");
        let ev = &s.staves[0].voices[0].events;
        assert!(ev[0].heads[0].tie && !ev[1].heads[0].tie);
        // The sharp is printed once in the bar, and again in the next.
        let acc: Vec<_> = ev.iter().filter(|e| !e.heads.is_empty()).map(|e| e.heads[0].accidental).collect();
        assert_eq!(acc, vec![Some(1), None, None, None, None, Some(1)]);
        // A forced accidental is not repeated.
        let (s, _) = build_src("#part(violin)[ f!4 8 ]");
        let ev = &s.staves[0].voices[0].events;
        assert!(ev[0].heads[0].force && !ev[1].heads[0].force);
    }

    #[test]
    fn chord_note_ties() {
        // `~` on one pitch of a chord ties that note alone, after a
        // fingering or notehead too; a repeat takes the pitches, not the ties.
        let (s, d) = build_src("#part(piano)[ <c b' es d'~>4 d''16 <c e-3~ #notehead(x)[g]~>4 8 ]");
        assert!(d.iter().all(|d| d.severity != crate::Severity::Error), "{d:?}");
        let ev = &s.staves[0].voices[0].events;
        let ties = |i: usize| ev[i].heads.iter().map(|h| h.tie).collect::<Vec<_>>();
        assert_eq!(ties(0), [false, false, false, true]);
        assert_eq!(ties(2), [false, true, true]);
        assert_eq!(ties(3), [false, false, false]);
        assert_ne!(ev[0].tie_span, Span::default());
        // `#tie(…)` does the same, and keeps its options to its note.
        let (s, d) = build_src("#part(piano)[ <c e #tie(dashed) g>4 8 r <c e #tie(dashed) g>4 #tie(dotted, color: red) <c e g> ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let ev = &s.staves[0].voices[0].events;
        let ties = |i: usize| ev[i].heads.iter().map(|h| (h.tie, ev[i].tie_tweak(h).and_then(|t| t.opt("style").map(str::to_string)))).collect::<Vec<_>>();
        assert_eq!(ties(0), [(false, None), (true, Some("dashed".into())), (false, None)]);
        assert_eq!(ties(1), [(false, None), (false, None), (false, None)]);
        assert_eq!(ties(3), [(true, Some("dotted".into())), (true, Some("dashed".into())), (true, Some("dotted".into()))]);
    }

    #[test]
    fn full_bar_spacers() {
        let (s, d) = build_src("#meter(3/4) #part(violin)[ a4 4 4 | S*2 | S 2. ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let ev: Vec<_> = s.staves[0].voices[0].events.iter().map(|e| (e.kind, e.time, e.dur)).collect();
        let bar = Frac::new(3, 4);
        assert_eq!(&ev[3..], &[(EvKind::Skip, bar, bar), (EvKind::Skip, bar * Frac::int(2), bar), (EvKind::Skip, bar * Frac::int(3), bar), (EvKind::Skip, bar * Frac::int(4), bar)]);
    }

    #[test]
    fn bare_duration_with_nothing_to_repeat() {
        let (_, d) = build_src("#part(violin)[ 4 a8 b ]");
        assert!(d.iter().any(|d| d.code == E0119), "{d:?}");
    }

    #[test]
    fn measures_and_ties() {
        let (s, _) = build_src("#meter(3/4) \n #part(flute)[ c2 d2 e2 ]");
        assert_eq!(s.measures.len(), 2);
        let ev = &s.staves[0].voices[0].events;
        // d2 crosses the barline: split into quarter + quarter tied.
        assert_eq!(ev.len(), 4);
        assert!(ev[1].heads[0].tie);
        assert!(ev[2].tie_in);
    }

    #[test]
    fn transposition_and_accidentals() {
        let (s, _) = build_src("#key(f, major)\n#part(clarinet)[ f4 b a gs | g ]");
        let st = &s.staves[0];
        assert_eq!(st.keys[0].fifths(), 1); // concert F → written G major
        let ev = &st.voices[0].events;
        assert_eq!(ev[0].heads[0].written.name(), "g4");
        assert_eq!(ev[0].heads[0].accidental, None);
        assert_eq!(ev[3].heads[0].written.name(), "as4");
        assert_eq!(ev[3].heads[0].accidental, Some(1));
    }

    #[test]
    fn lyrics_melisma() {
        let (s, _) = build_src("#part(soprano)[ c4 (d e) f | #lyrics[ Glo- ri- a ] ]");
        let ev = &s.staves[0].voices[0].events;
        assert_eq!(ev[0].lyrics[0].as_ref().unwrap().text, "Glo");
        assert_eq!(ev[1].lyrics[0].as_ref().unwrap().text, "ri");
        assert!(ev[2].lyrics[0].is_none());
        assert_eq!(ev[3].lyrics[0].as_ref().unwrap().text, "a");
    }

    #[test]
    fn named_overlapping_spans() {
        let (s, d) = build_src("#part(violin)[ (@a c4 (@b d )@a e )@b f-<@x g-<@y a-!@x b-!@y ]");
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
    fn lines_overlap_by_name_like_hairpins() {
        let (s, d) = build_src("#part(violin)[ c4 #line(wavy)@a d #line@b e #endline@a f | g #endline@b a b c ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let v = &s.staves[0].voices[0];
        let mut l: Vec<_> = v.lines.iter().map(|l| (l.start, l.end, l.spec.style.clone())).collect();
        l.sort();
        assert_eq!(l, vec![(0, 2, Some("wavy".into())), (1, 4, None)]);
        // Starting an unnamed line ends the open one; bare words work.
        let (s, d) = build_src("#part(violin)[ c4 line d e #line(dashed) f | g endline a b c ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let mut l: Vec<_> = s.staves[0].voices[0].lines.iter().map(|l| (l.start, l.end)).collect();
        l.sort();
        assert_eq!(l, vec![(0, 2), (2, 4)]);
    }

    #[test]
    fn lines_over_bracketed_music() {
        let (s, d) = build_src("#part(violin)[ c4 #line(dashed, end: arrow, text: \"rit.\")[ d e #line(dotted)[ f | g ] ] a b c ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let v = &s.staves[0].voices[0];
        let mut l: Vec<_> = v.lines.iter().map(|l| (l.start, l.end)).collect();
        l.sort();
        assert_eq!(l, vec![(1, 4), (3, 4)]);
        let outer = v.lines.iter().find(|l| l.start == 1).unwrap();
        assert_eq!(outer.spec.end_cap.as_deref(), Some("arrow"));
        assert_eq!(outer.spec.text.as_ref().map(|t| t.text.as_str()), Some("rit."));
    }

    #[test]
    fn lines_follow_notes_split_at_barlines() {
        // A note tied over the barline is two events; the line ends on the second.
        let (s, _) = build_src("#part(violin)[ c2 #line[ d1 ] r2 ]");
        let v = &s.staves[0].voices[0];
        assert_eq!(v.events.len(), 4);
        assert_eq!((v.lines[0].start, v.lines[0].end), (1, 2));
    }

    #[test]
    fn unmatched_lines_warn() {
        let (_, d) = build_src("#part(violin)[ c4 d #endline@x e f ]");
        assert!(d.iter().any(|d| d.message.contains("ends no line")), "{d:?}");
        let (s, d) = build_src("#part(violin)[ c4 #line d e f ]");
        assert!(d.iter().any(|d| d.message.contains("never ended")), "{d:?}");
        assert_eq!((s.staves[0].voices[0].lines[0].start, s.staves[0].voices[0].lines[0].end), (0, 3));
        let (_, d) = build_src("#part(violin)[ c4 #line(squiggly) d ]");
        assert!(d.iter().any(|d| d.is_error() && d.message.contains("not a line style")), "{d:?}");
    }

    #[test]
    fn vertical_lines_on_chords() {
        let (s, d) = build_src("#part(piano)[ <c e g>2 #vline(start: hook, end: hook) <d f a> #vline(wavy, side: right) ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        let v = &s.staves[0].voices[0];
        assert_eq!(v.vlines.len(), 2);
        assert_eq!(v.vlines[1].spec.right, Some(true));
    }

    #[test]
    fn unnamed_slurs_nest_and_postfix() {
        let (s, _) = build_src("#part(violin)[ c4( (d e) f) g( a) ]");
        let mut slurs = s.staves[0].voices[0].slurs.clone();
        slurs.sort();
        assert_eq!(slurs, vec![(0, 3), (1, 2), (4, 5)]);
    }

    #[test]
    fn tied_notes_take_no_syllable() {
        let (s, d) = build_src("#part(soprano)[ c2~ c4 d | e1 | #lyrics[ held, then done ] ]");
        let ev = &s.staves[0].voices[0].events;
        let texts: Vec<Option<&str>> = ev.iter().map(|e| e.lyrics[0].as_ref().map(|l| l.text.as_str())).collect();
        assert_eq!(texts, vec![Some("held,"), None, Some("then"), Some("done")]);
        // `held,` is extended over its tied note.
        assert_eq!(ev[0].lyrics[0].as_ref().unwrap().extend_until, Some(1));
        assert!(d.iter().all(|d| d.code != W0018), "{d:?}");
        // A verse that is over leaves the notes after it alone.
        let (s, _) = build_src("#part(soprano)[ c4 d e f | g a b c | #lyrics[ Ah, _ yes ] ]");
        let ends: Vec<Option<usize>> = s.staves[0].voices[0].events.iter().filter_map(|e| e.lyrics.first()?.as_ref()).map(|l| l.extend_until).collect();
        assert_eq!(ends, [Some(1), None]);
    }

    #[test]
    fn extra_syllables_warn() {
        let (_, d) = build_src("#part(soprano)[ c4( d e) f | #lyrics[ Glo- ri- a ] ]");
        let w: Vec<_> = d.iter().filter(|d| d.code == W0018).collect();
        assert_eq!(w.len(), 1, "{d:?}");
        assert!(w[0].message.contains("1 more syllable than notes"), "{}", w[0].message);
    }

    #[test]
    fn verse_label_goes_on_the_first_syllable() {
        let (s, d) = build_src("#part(soprano)[ c4 d e f | #lyrics(verse: \"2.\")[ _ la la la ] ]");
        assert!(d.is_empty(), "{d:?}");
        let ev = &s.staves[0].voices[0].events;
        assert!(ev[0].lyrics[0].is_none());
        assert_eq!(ev[1].lyrics[0].as_ref().unwrap().label.as_deref(), Some("2."));
        assert_eq!(ev[2].lyrics[0].as_ref().unwrap().label, None);
    }

    #[test]
    fn lyrics_ignore_bar_checks() {
        let (s, _) = build_src("#part(soprano)[ c4 d e f | g1 | #lyrics[ a b c d | e ] ]");
        assert_eq!(s.staves[0].voices[0].events[4].lyrics[0].as_ref().unwrap().text, "e");
    }

    #[test]
    fn time_in_part_is_local() {
        // Same bar length, different meters: barlines align.
        let (s, d) = build_src("#meter(3/4)\n#part(flute)[ c4 d e | f g a ]\n#part(violin)[ #meter(6/8) c8 d e f g a | b c d e f g ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        assert_eq!(s.measures.len(), 2);
        assert!(s.measures.iter().all(|m| m.aligned));
        assert_eq!(s.staves[1].bars[0].time, TimeSig::new(6, 8));
        assert_eq!(s.staves[0].bars[0].time, TimeSig::new(3, 4));
    }

    #[test]
    fn polymeter_measures_span_common_barlines() {
        // 3/4 against 4/4: barlines coincide every 3 bars of 4/4 (12 beats).
        let (s, d) = build_src("#part(flute)[ #meter(3/4) c4 d e | f g a | b c d | e f g | ]\n#part(violin)[ c4 d e f | g a b c | d e f g | ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        assert_eq!(s.measures.len(), 1);
        assert!(!s.measures[0].aligned);
        assert_eq!(s.staves[0].bars.len(), 4);
        assert_eq!(s.staves[1].bars.len(), 3);
    }

    fn build_styled(src: &str, align: &str) -> (crate::model::Built, Vec<Diagnostic>) {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let (style, _) = Style::resolve(&[&serde_json::json!({ "polymeter.align": align })]);
        let s = build(&sources, &doc, &Options::default(), &style, &mut diags);
        (s, diags)
    }

    #[test]
    fn even_beats() {
        let b = |n, d| TimeSig::new(n, d).even_beats();
        assert_eq!((b(3, 4), b(9, 8), b(4, 4), b(12, 8), b(6, 8), b(2, 2), b(3, 8)), (Some(3), Some(3), Some(4), Some(4), Some(2), Some(2), Some(1)));
        assert_eq!((b(5, 8), b(7, 8)), (None, None));
        let add = |g: Vec<u32>| TimeSig { num: g.iter().sum(), den: 8, groups: g, symbol: None }.even_beats();
        assert_eq!((add(vec![3, 2, 2]), add(vec![2, 2, 2])), (None, Some(3)));
    }

    #[test]
    fn polymeter_aligns_equal_beats() {
        // 3/4 against 9/8: three beats each, so the bars line up.
        let src = "#part(flute)[ #meter(3/4) c4 d e | f2. | ]\n#part(clarinet)[ #meter(9/8) c8 d e f e d c d e | c4. g a | ]";
        let (s, d) = build_src(src);
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        assert_eq!(s.measures.len(), 2);
        assert!(s.measures.iter().all(|m| m.aligned));
        let cl = &s.staves[1];
        assert_eq!(cl.bars[0].scale, Frac::new(2, 3));
        // A written dotted quarter lasts a beat (a quarter) of score time.
        let e = &cl.voices[0].events[9];
        assert_eq!((e.log, e.dots, e.dur, e.time), (3, 1, Frac::new(1, 4), Frac::new(3, 4)));
        // 4/4 against 12/8, with a tie across the barline keeping its written values.
        let (s, _) = build_src("#part(violin)[ c1 | c1 | ]\n#part(cello)[ #meter(12/8) c2. c2. ~ | c2. c2. | ]");
        assert_eq!(s.measures.len(), 2);
        assert!(s.staves[1].voices[0].events.iter().all(|e| e.log == 2 && e.dots == 1));
        // `none` keeps note values: 9/8 bars are longer than 3/4 bars.
        let (s, _) = build_styled(src, "none");
        assert_eq!(s.staves[1].bars[0].len, Frac::new(9, 8));
        assert_eq!(s.measures.len(), 1);
    }

    #[test]
    fn polymeter_beats_need_same_count_unless_bars() {
        let src = "#part(flute)[ #meter(3/4) c4 d e | f2. | ]\n#part(cello)[ c4 d e f | g1 | ]";
        let (s, _) = build_src(src);
        assert_eq!(s.staves[1].bars[0].len, Frac::int(1));
        let (s, _) = build_styled(src, "bars");
        assert_eq!(s.staves[1].bars[0].len, Frac::new(3, 4));
        assert!(s.measures.iter().all(|m| m.aligned));
        // The top part is never scaled.
        assert_eq!(s.staves[0].bars[0].scale, Frac::int(1));
    }

    #[test]
    fn global_block_and_skip_multiplier() {
        let (s, d) = build_src("#global[ s1*2 #meter(3/4) mark ]\n#part(flute)[ c1 | d | e2. | ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        assert_eq!(s.measures[2].time, TimeSig::new(3, 4));
        assert!(matches!(&s.marks[0].1, Mark::Rehearsal(l, _, _) if l == "A"));
    }

    /// Start, length, number and closing barline of each measure, over 8.
    fn measures_in_eighths(s: &Score) -> Vec<(i64, i64, i32, BarType)> {
        let e = |f: Frac| (f * Frac::int(8)).floor_div(Frac::int(1));
        s.measures.iter().map(|m| (e(m.start), e(m.len), m.number, m.bar_end)).collect()
    }

    #[test]
    fn repeat_barline_inside_a_bar() {
        use BarType::*;
        // Issue 159: the bar goes on after the repeat, and is counted once.
        let (s, d) = build_src("#partial(8) #part(flute)[ c8 | 8 8 8 8 8 8 8 :|: 8 | 8 8 8 8 8 8 8 8 | c2.. :| ] #part(cello)[ r8 | c1 | R | R ]");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(measures_in_eighths(&s), [(0, 1, 0, Single), (1, 7, 1, RepeatEnd), (8, 1, 1, Single), (9, 8, 2, Single), (17, 7, 3, RepeatEnd)]);
        assert!(s.measures[2].repeat_start && s.measures[2].split_start);
        // The cello's whole note is tied over the repeat, and its last bar rest is cut short.
        let cello: Vec<i64> = s.staves[1].voices[0].events.iter().map(|e| (e.dur * Frac::int(8)).floor_div(Frac::int(1))).collect();
        assert_eq!(cello, [1, 7, 1, 8, 7]);
        // `|` is still a check.
        assert_eq!(codes(&build_src("#part(flute)[ c4 d | e f g a ]").1), ["W0003"]);
        // A short last bar that makes up nothing is probably a mistake.
        assert_eq!(codes(&build_src("#part(flute)[ c4 d e f | c2. |. ]").1), ["W0003"]);
        assert_eq!(codes(&build_src("#part(flute)[ #partial(4) c4 | c4 d e f | c2. |. ]").1), Vec::<&str>::new());
        assert_eq!(codes(&build_src("#global[ S | #bar-length(3/4) S | ] #part(flute)[ c4 d e f | c2. |. ]").1), Vec::<&str>::new());
    }

    #[test]
    fn dashed_barline_inside_a_bar_belongs_to_its_part() {
        let (s, d) = build_src("#meter(5/4) #part(flute)[ c4 d e |! f g ] #part(cello)[ R ]");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(s.measures.len(), 1);
        assert_eq!(s.staves[0].inner_bars, [(Frac::new(3, 4), BarType::Dashed)]);
        assert!(s.staves[1].inner_bars.is_empty());
    }

    #[test]
    fn bars_with_their_own_length() {
        use BarType::*;
        let (s, d) = build_src("#part(flute)[ c4 d e f | #bar-length(5/4) g4 a b c d | #bar-length(2.) e4 f g || #partial(4) a | b1 ]");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(measures_in_eighths(&s), [(0, 8, 1, Single), (8, 10, 2, Single), (18, 6, 3, Double), (24, 2, 3, Single), (26, 8, 4, Final)]);
        assert!(s.measures[1..].iter().all(|m| !m.show_time));
        assert_eq!(codes(&build_src("#part(flute)[ c4 #bar-length(5/4) d e f ]").1), ["W0006"]);
    }

    #[test]
    fn free_meter_lasts_from_barline_to_barline() {
        // The bars of a shared free meter come from any part's barlines.
        let (s, d) = build_src("#part(cello)[ R | R | R | R ] #part(flute)[ c1 | c4 d e f g a b | c d e | c1 ] #global[ s1 #meter(none) s4*10 #meter(4/4) ]");
        assert!(d.is_empty(), "{d:?}");
        let m: Vec<(i64, i64)> = measures_in_eighths(&s).iter().map(|m| (m.0, m.1)).collect();
        assert_eq!(m, [(0, 8), (8, 14), (22, 6), (28, 8)]);
        let show: Vec<bool> = s.measures.iter().map(|m| m.show_time).collect();
        assert_eq!(show, [true, true, false, true], "the meter is restated after free meter");
        assert_eq!(s.staves[0].bars[1].time.symbol, Some(TimeSymbol::X));
        // At the start there is no time signature to cancel.
        let (s, _) = build_src("#meter(none) #part(flute)[ c4 d e f g | a b ]");
        assert_eq!(s.staves[0].bars[0].time.symbol, Some(TimeSymbol::Free));
        assert_eq!(s.measures.len(), 2);
    }

    #[test]
    fn other_parts_wait_for_a_cadenza() {
        let src = "#global[ s1*2 #key(D) ] #part(flute)[ c1 | d1 | e1 ] #part(violin)[ c1 | #cadenza[ c4 d e f | g a b |! c d ] | d1 | #cadenza[ c2 ] | e1 ] #part(cello)[ c1*2 | #cadenza[ c1 ] ]";
        let src = src.replace("c1*2 | #cadenza[ c1 ]", "c1 | d1 | e1");
        let (s, d) = build_src(&src);
        assert!(d.is_empty(), "{d:?}");
        let m: Vec<(i64, i64)> = measures_in_eighths(&s).iter().map(|m| (m.0, m.1)).collect();
        assert_eq!(m, [(0, 8), (8, 18), (26, 8), (34, 4), (38, 8)]);
        assert!(s.measures[1].free && s.measures[3].free && !s.measures[2].free);
        for si in [0, 2] {
            let v = &s.staves[si].voices[0].events;
            assert_eq!(v.iter().map(|e| e.kind == EvKind::MeasureRest).collect::<Vec<_>>(), [false, true, false, true, false]);
            assert!(v[1].arts.contains(&Articulation::Fermata));
        }
        // Score-wide changes after it move with the music.
        assert!(s.measures[4].key_change && !s.measures[2].key_change);
        // Barlines in the cadenza are the soloist's own.
        assert_eq!(s.staves[1].inner_bars.iter().map(|b| b.1).collect::<Vec<_>>(), [BarType::Single, BarType::Dashed]);
        assert!(s.staves[0].inner_bars.is_empty());
    }

    #[test]
    fn cadenza_inside_a_bar_stops_the_meter() {
        let (s, d) = build_src("#part(violin)[ c2 #cadenza[ c4 d e ] g2 | c1 ] #part(cello)[ c2 r | R ] #part(viola)[ c1 | c1 ]");
        assert!(d.is_empty(), "{d:?}");
        let m: Vec<(i64, i64)> = measures_in_eighths(&s).iter().map(|m| (m.0, m.1)).collect();
        assert_eq!(m, [(0, 14), (14, 8)]);
        // A note that lasts over it is held, and keeps its written value.
        let held = &s.staves[2].voices[0].events[0];
        assert_eq!((held.log, held.dur), (1, Frac::new(7, 4)));
        // A cadenza has no meter of its own.
        assert_eq!(codes(&build_src("#part(violin)[ #cadenza[ #meter(3/4) c4 ] ]").1), ["W0006"]);
        // Two at once last as long as the longer.
        let (s, d) = build_src("#part(violin)[ #cadenza[ c4 d e ] | c1 ] #part(viola)[ #cadenza[ c2 fermata ] | c1 ]");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(s.measures[0].len, Frac::new(3, 4));
    }

    #[test]
    fn accidentals_without_a_meter_last_for_the_note() {
        let shown = |src: &str| -> Vec<Option<i8>> { build_src(src).0.staves[0].voices[0].events.iter().map(|e| e.heads[0].accidental).collect() };
        // Repeated straight away it is not restated; later it is.
        assert_eq!(shown("#meter(none) #part(flute)[ fs4 fs g fs g ]"), [Some(1), None, None, Some(1), None]);
        assert_eq!(shown("#part(flute)[ #cadenza[ fs4 f g ] ]"), [Some(1), Some(0), None]);
        assert_eq!(shown("#part(flute)[ fs4 g fs g ]"), [Some(1), None, None, None]);
        let mut style = Style::default();
        style.free_meter.accidentals = "bar".into();
        let (doc, mut diags, sources) = crate::parser::parse("#meter(none) #part(flute)[ fs4 g fs ]");
        let s = build(&sources, &doc, &Options::default(), &style, &mut diags);
        assert_eq!(s.staves[0].voices[0].events[2].heads[0].accidental, None);
        // A repeat barline inside a bar ends an accidental, as a barline does.
        assert_eq!(shown("#part(flute)[ fs4 g :|: fs g ]"), [Some(1), None, Some(1), None]);
    }

    #[test]
    fn barline_kinds_reach_score_measures() {
        let (s, d) = build_src("#meter(3/4)\n#part(piano)[ #staff[ c4 d e | f2. :| ] #staff[ c2. | c2. | ] ]\n#part(flute)[ c2. | d2. ]");
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        assert_eq!(s.measures[1].bar_end, BarType::RepeatEnd);
        let (s, _) = build_src("#part(flute)[ c1 | d1 ]");
        assert_eq!(s.measures[1].bar_end, BarType::Final);
    }
}

/// Feet of the harp pedals by step (C = 0 … B = 6): the left foot works
/// D, C and B, the right foot E, F, G and A.
pub const HARP_LEFT_FOOT: [u8; 3] = [1, 0, 6];
pub const HARP_RIGHT_FOOT: [u8; 4] = [2, 3, 4, 5];

/// The letter of a pedal, by step.
pub fn step_letter(step: u8) -> char {
    ['C', 'D', 'E', 'F', 'G', 'A', 'B'][step as usize % 7]
}

/// Harp pedals of one part: work out `#pedals(auto)` and the opening
/// setting, check every note against the pedals, add the changes the music
/// needs (`pedals.auto-changes`) and the reminders after a tacet.
fn harp_pedals(cx: &mut Ctx, part: &Part, staves: &mut [Staff], style: &Style) {
    let range = part.staves.clone();
    // Drawbars belong to drawbar organs.
    for si in range.clone() {
        for v in &mut staves[si].voices {
            for e in &mut v.events {
                if !e.drawbars.is_empty() && part.instrument_at(e.time).id != "drawbar-organ" {
                    e.drawbars.clear();
                    let name = if part.name.is_empty() { part.instrument.name.to_string() } else { part.name.clone() };
                    cx.warn(e.span, "`#drawbars` applies to drawbar organs").code(W0006).label(format!("{name} is not one")).help("use `#part(drawbar-organ)` for a Hammond-style organ");
                }
            }
        }
    }
    let is_harp = |t: Frac| part.instrument_at(t).id == "harp";
    let ever_harp = part.instrument.id == "harp" || part.changes.iter().any(|c| c.instrument.id == "harp");
    // (staff, voice, event) of every event that is the part's own music.
    let mut own: Vec<(usize, usize, usize)> = vec![];
    for si in range.clone() {
        if staves[si].tab.is_some() {
            continue;
        }
        for (vi, v) in staves[si].voices.iter().enumerate() {
            if v.cue {
                continue;
            }
            for ei in 0..v.events.len() {
                own.push((si, vi, ei));
            }
        }
    }
    let ev = |staves: &[Staff], (si, vi, ei): (usize, usize, usize)| -> Event { staves[si].voices[vi].events[ei].clone() };
    if !ever_harp {
        for &k in &own {
            let e = &mut staves[k.0].voices[k.1].events[k.2];
            if let Some(p) = e.harp_pedals.take() {
                let name = if part.name.is_empty() { part.instrument.name.to_string() } else { part.name.clone() };
                let w = cx.warn(p.span, "`#pedals` applies to harps").code(W0006).label(format!("{name} is not one"));
                if part.instrument.id == crate::levers::LEVER_HARP {
                    let _ = w.help("a lever harp has no pedals: `#levers(…)` sets its levers");
                }
            }
        }
        return;
    }
    let mut by_time = own.clone();
    by_time.sort_by(|a, b| {
        let (ea, eb) = (&staves[a.0].voices[a.1].events[a.2], &staves[b.0].voices[b.1].events[b.2]);
        ea.time.cmp(&eb.time).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1))
    });
    let notes: Vec<(usize, usize, usize)> = by_time
        .iter()
        .copied()
        .filter(|&k| {
            let e = &staves[k.0].voices[k.1].events[k.2];
            e.kind == EvKind::Note && !e.heads.is_empty() && is_harp(e.time)
        })
        .collect();
    let Some(&first_note) = notes.first() else { return };
    let first_time = staves[first_note.0].voices[first_note.1].events[first_note.2].time;
    let key_at = |staves: &[Staff], si: usize, t: Frac| -> Key {
        let bars = &staves[si].bars;
        bars.iter().rev().find(|b| b.start <= t).or(bars.first()).map(|b| b.key).unwrap_or_else(Key::open)
    };

    // The opening setting: written at or before the first note, or worked out.
    let has_opening = by_time.iter().any(|&k| {
        let e = &staves[k.0].voices[k.1].events[k.2];
        e.time <= first_time && e.harp_pedals.as_ref().is_some_and(|p| p.full() || p.auto)
    });
    if !has_opening {
        // On the earliest event of the part, in its top staff where there is one.
        let k = by_time.iter().copied().filter(|k| k.0 == range.start).min_by_key(|k| staves[k.0].voices[k.1].events[k.2].time).unwrap_or(by_time[0]);
        let e = &mut staves[k.0].voices[k.1].events[k.2];
        let mut p = e.harp_pedals.take().unwrap_or_default();
        p.auto = true;
        p.generated = true;
        p.scope = e.scope;
        e.harp_pedals = Some(p);
    }

    // Marks in time order.
    let marks: Vec<(usize, usize, usize)> = by_time.iter().copied().filter(|&k| staves[k.0].voices[k.1].events[k.2].harp_pedals.is_some()).collect();
    // Work out `auto` settings from the notes up to the next mark.
    let mut state: [Option<i8>; 7] = [None; 7];
    for (mi, &k) in marks.iter().enumerate() {
        let e = ev(staves, k);
        let mut p = e.harp_pedals.clone().unwrap();
        if p.auto {
            let next = marks.get(mi + 1).map(|&n| staves[n.0].voices[n.1].events[n.2].time);
            let key = key_at(staves, k.0, e.time);
            for step in 0..7u8 {
                if p.pedals[step as usize].is_some() {
                    continue;
                }
                let used = notes.iter().map(|&n| &staves[n.0].voices[n.1].events[n.2]).filter(|n| n.time >= e.time && next.map_or(true, |t| n.time < t)).flat_map(|n| n.heads.iter()).find(|h| h.pitch.step == step).map(|h| h.pitch.alter);
                p.pedals[step as usize] = Some(used.or(state[step as usize]).unwrap_or_else(|| key.alter_for(step)).clamp(-1, 1));
            }
            p.auto = false;
        }
        for i in 0..7 {
            if let Some(a) = p.pedals[i] {
                state[i] = Some(a);
            }
        }
        staves[k.0].voices[k.1].events[k.2].harp_pedals = Some(p);
    }

    // Walk the notes with the pedals as they stand.
    let st = &style.pedals;
    let mut state: [Option<i8>; 7] = [None; 7];
    let mut last_use: [Frac; 7] = [Frac::ZERO; 7];
    // The alteration each pedal was last warned about, until it changes.
    let mut warned: [Option<i8>; 7] = [None; 7];
    let mut mark_i = 0;
    let mut prev_end: Option<Frac> = None;
    let bars: Vec<(Frac, Frac)> = staves[range.start].bars.iter().map(|b| (b.start, b.start + b.len)).collect();
    for &nk in &notes {
        let n = ev(staves, nk);
        // Apply the marks up to this note, checking the written changes.
        while mark_i < marks.len() {
            let mk = marks[mark_i];
            let me = &staves[mk.0].voices[mk.1].events[mk.2];
            if me.time > n.time {
                break;
            }
            let p = me.harp_pedals.clone().unwrap();
            if !p.generated && !p.full() && st.check != "off" {
                let moved: Vec<u8> = (0..7u8).filter(|&s| p.pedals[s as usize].is_some_and(|a| state[s as usize] != Some(a))).collect();
                for (foot, steps) in [("left", &HARP_LEFT_FOOT[..]), ("right", &HARP_RIGHT_FOOT[..])] {
                    let on: Vec<u8> = moved.iter().copied().filter(|s| steps.contains(s)).collect();
                    if on.len() > 1 {
                        let names: Vec<String> = on.iter().map(|s| step_letter(*s).to_string()).collect();
                        cx.warn(p.span, format!("the {foot} foot changes {} at once", names.join(" and "))).code(W0012).note("a harpist moves one pedal per foot at a time; spread the changes out where the music allows");
                    }
                }
            }
            for i in 0..7 {
                if let Some(a) = p.pedals[i] {
                    state[i] = Some(a);
                    warned[i] = None;
                }
            }
            mark_i += 1;
        }
        // A reminder of the whole setting after a long rest.
        if let Some(pe) = prev_end {
            let rest_bars = bars.iter().filter(|(s, e)| *s >= pe && *e <= n.time).count() as u32;
            if st.repeat_after_tacet > 0 && rest_bars >= st.repeat_after_tacet && state.iter().all(Option::is_some) {
                let e = &mut staves[nk.0].voices[nk.1].events[nk.2];
                let mut p = e.harp_pedals.take().unwrap_or_else(|| HarpPedals { generated: true, scope: e.scope, ..Default::default() });
                p.pedals = state;
                p.show = p.show.or(Some("diagram".into()));
                e.harp_pedals = Some(p);
            }
        }
        for h in n.heads.iter().chain(n.graces.iter().flat_map(|g| g.heads.iter())) {
            let step = h.pitch.step as usize;
            let alter = h.pitch.alter;
            if state[step] == Some(alter) || n.tie_in {
                last_use[step] = last_use[step].max(n.end());
                continue;
            }
            let pedal = step_letter(h.pitch.step);
            let acc = |a: i8| match a {
                -1 => "♭",
                1 => "♯",
                0 => "♮",
                _ => "",
            };
            if !(-1..=1).contains(&alter) {
                if st.check != "off" {
                    cx.warn(n.span, format!("{}{} cannot be played on the harp", step_letter(h.pitch.step), if alter > 0 { "𝄪" } else { "𝄫" })).code(W0011).note("a harp pedal is only flat, natural or sharp; spell the note on the next string");
                }
                continue;
            }
            if st.auto_changes {
                // The latest rest after the last note that needed the old setting.
                let from = last_use[step];
                let rest = by_time.iter().copied().filter(|&k| {
                    let e = &staves[k.0].voices[k.1].events[k.2];
                    matches!(e.kind, EvKind::Rest | EvKind::MeasureRest) && e.time >= from && e.time < n.time && k.0 >= range.start
                }).max_by_key(|k| staves[k.0].voices[k.1].events[k.2].time);
                if rest.is_none() && from > n.time {
                    cx.warn(n.span, format!("no time to change the {pedal} pedal to {pedal}{} before this note", acc(alter))).code(W0012).note("another note needs the old setting until this one");
                }
                let at = rest.unwrap_or(nk);
                let e = &mut staves[at.0].voices[at.1].events[at.2];
                let mut p = e.harp_pedals.take().unwrap_or_else(|| HarpPedals { generated: true, scope: e.scope, span: n.span, ..Default::default() });
                p.pedals[step] = Some(alter);
                e.harp_pedals = Some(p);
                state[step] = Some(alter);
                last_use[step] = n.end();
                continue;
            }
            if st.check != "off" && warned[step] != Some(alter) {
                warned[step] = Some(alter);
                let now = state[step].map(acc).unwrap_or("");
                let written = format!("{pedal}{}", acc(alter));
                let other = |s: u8, a: i8| crate::pitch::Pitch::new(s, a, h.pitch.octave);
                // The same sound on a neighbouring string, as the pedals stand.
                let enh = [(h.pitch.step + 6) % 7, (h.pitch.step + 1) % 7].into_iter().find_map(|s| {
                    let a = state[s as usize]?;
                    let p = other(s, a);
                    (p.semitones().rem_euclid(12) == h.pitch.semitones().rem_euclid(12)).then(|| format!("{}{}", step_letter(s), acc(a)))
                });
                let mut w = cx.warn(n.span, format!("{written} needs the {pedal} pedal {}", match alter { -1 => "flat", 1 => "sharp", _ => "natural" }))
                    .code(W0011)
                    .label(format!("the {pedal} pedal is {pedal}{now} here"))
                    .help(format!("change it before this note: `#pedals(\"{}{}\")`", pedal.to_ascii_lowercase(), match alter { -1 => "b", 1 => "#", _ => "n" }));
                if let Some(e) = enh {
                    w = w.note(format!("or write {e}, which the pedals already play"));
                }
                let _ = w;
            }
        }
        prev_end = Some(prev_end.map_or(n.end(), |p| p.max(n.end())));
    }
}
