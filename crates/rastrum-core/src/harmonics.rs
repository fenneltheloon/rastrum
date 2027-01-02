//! Harmonics: where a string is touched, what sounds, and how it is written.
//!
//! A string touched at `m/n` of its length (in lowest terms) sounds its `n`th
//! partial. Touched at two such places at once it can only sound a partial
//! with a node at both, so the least common multiple of the two: a double-node
//! harmonic, which steadies high partials on the lower half of the string.
//!
//! `#harmonic[…]` gives the note that sounds. [`resolve`] looks for it among
//! the harmonics of the open strings, then for a stopped note to touch the
//! string above, within the reach of the hand, and warns when there is
//! neither. Notation follows Gould (*Behind Bars*, "Harmonics"): a circle over
//! a natural harmonic at its sounding pitch, a hollow diamond where the string
//! is touched above a stopped note, and the sounding pitch after it in
//! brackets where the fingering is not a common one.

use crate::ast::{Articulation, HarmonicKind, HarmonicNote, HarmonicSpec, Span, Technique};
use crate::codes::*;
use crate::fretted::{Fretting, Tuning};
use crate::instruments::{Instrument, Notehead};
use crate::model::{Ctx, EvKind, Event, Frets, Head, Staff, TextLine};
use crate::pitch::{Frac, Interval, Pitch};
use crate::style::Style;
use crate::tweak::Obj;

/// The highest partial one touch is trusted to bring out (Gould: the first
/// ten or twelve), and two.
const HIGHEST: u8 = 12;
pub(crate) const HIGHEST_DOUBLE: u8 = 24;

/// Partials as intervals above the fundamental, from the 2nd to the 12th,
/// each spelled as the harmonic series is.
const PARTIALS: [(i32, i32); 11] = [(7, 12), (11, 19), (14, 24), (16, 28), (18, 31), (20, 34), (21, 36), (22, 38), (23, 40), (24, 42), (25, 43)];

/// The interval from a string's fundamental up to its `n`th partial.
pub(crate) fn partial_interval(n: u8) -> Interval {
    if let Some(&(steps, semis)) = (n as usize).checked_sub(2).and_then(|i| PARTIALS.get(i)) {
        return Interval::new(steps, semis);
    }
    if n % 2 == 0 && n > 0 {
        return partial_interval(n / 2).add(Interval::new(7, 12));
    }
    touch_interval((12.0 * (n.max(1) as f64).log2()).round() as u8)
}

/// The interval `semis` up, as the place of a finger is spelled.
pub(crate) fn touch_interval(semis: u8) -> Interval {
    const STEPS: [i32; 12] = [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6];
    Interval::new(STEPS[semis as usize % 12] + 7 * (semis as i32 / 12), semis as i32)
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// The partial that sounds where a string is touched `semis` above the note it
/// is stopped at. `None` where no partial up to the 12th has a node close
/// enough. A strong low partial wins over a high one that is a little nearer.
pub(crate) fn partial_at(semis: u8) -> Option<u8> {
    const OFF: f64 = 0.35;
    let mut best: Option<(f64, u8)> = None;
    for n in 2..=HIGHEST {
        for m in (1..n).filter(|&m| gcd(m as u32, n as u32) == 1) {
            let place = -12.0 * (1.0 - m as f64 / n as f64).log2();
            let off = (place - semis as f64).abs();
            let cost = off + 0.07 * n as f64;
            if off <= OFF && best.is_none_or(|b| cost < b.0) {
                best = Some((cost, n));
            }
        }
    }
    best.map(|b| b.1)
}

/// The partial that sounds when a string is touched at all of `touch`.
pub(crate) fn partial_of(touch: &[u8]) -> Option<u8> {
    let mut lcm = 1u32;
    for &t in touch {
        let n = partial_at(t)? as u32;
        lcm = lcm / gcd(lcm, n) * n;
    }
    u8::try_from(lcm).ok().filter(|&n| (2..=HIGHEST_DOUBLE).contains(&n))
}

/// The lowest place to touch a string for its `n`th partial, if a semitone
/// says it well enough.
pub(crate) fn touch_for(n: u8) -> Option<u8> {
    (2..=43).find(|&t| partial_at(t) == Some(n))
}

/// How a note's harmonic is played, on each of its noteheads.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Harmonic {
    /// The open string, or the note it is stopped at.
    pub base: Pitch,
    /// Where it is touched, in semitones above `base`, the lowest place first.
    pub touch: Vec<u8>,
    pub sounding: Pitch,
    /// The note as written in the source.
    pub given: Pitch,
    /// On an open string.
    pub natural: bool,
    /// The notehead shows `base` or the sounding note, not a touched place.
    pub main: bool,
    /// Added by Rastrum to show where the string is touched.
    pub extra: bool,
    /// Farther than most hands reach with ease.
    pub wide: bool,
}

impl Harmonic {
    pub(crate) fn touched(&self, i: usize) -> Option<Pitch> {
        self.touch.get(i).map(|&t| self.base.transpose(touch_interval(t)))
    }
    /// How it is played, in words.
    pub(crate) fn describe(&self) -> String {
        let at: Vec<String> = (0..self.touch.len()).filter_map(|i| self.touched(i)).map(nice).collect();
        let on = if self.natural { format!("on the open {} string", nice(self.base)) } else { format!("on {}", nice(self.base)) };
        let touched = if at.is_empty() { String::new() } else { format!(", touched at {}", at.join(" and ")) };
        let wide = if self.wide { " (a wide stretch)" } else { "" };
        format!("{on}{touched}{wide}, sounds {}", nice(self.sounding))
    }
    /// The note whose fret the left hand is at.
    pub(crate) fn finger(&self) -> Pitch {
        if self.natural { self.touched(0).unwrap_or(self.sounding) } else { self.base }
    }
}

/// The strings a player has in hand.
pub(crate) enum Strings {
    /// Not known: harmonics are drawn as written.
    Unknown,
    /// Each string has one note, plucked and touched by the same hand.
    Harp,
    Known { open: Vec<(u8, Pitch)>, hand: Hand },
}

/// What a hand can do on a string.
#[derive(Clone, Copy)]
pub(crate) struct Hand {
    /// One hand stops the string and the other touches it.
    fretted: bool,
    /// The sounding length of an open string, in mm.
    length: f64,
    /// The stretch between the finger (or thumb) that stops a string and the
    /// one that touches it, in mm: what most players reach with ease, and
    /// what is feasible.
    easy: f64,
    reach: f64,
    /// The highest place it can be stopped, in semitones.
    highest: i32,
}

impl Hand {
    /// Whether the string can be stopped `at` semitones up and touched `touch`
    /// above that.
    fn reaches(&self, at: i32, touch: &[u8]) -> bool {
        self.fretted || self.stretch(at, touch) <= self.reach
    }

    /// How far the fingers are apart then, in mm.
    fn stretch(&self, at: i32, touch: &[u8]) -> f64 {
        let t = touch.iter().copied().max().unwrap_or(0) as f64;
        self.length * 2f64.powf(-at as f64 / 12.0) * (1.0 - 2f64.powf(-t / 12.0))
    }

    /// The hand that `techniques.hand-reach` asks for.
    fn with_reach(self, set: &str) -> Hand {
        match set {
            "comfortable" => Hand { reach: self.easy, ..self },
            _ => match crate::style::parse_length_mm(set) {
                Some(mm) => Hand { easy: self.easy.min(mm), reach: mm, ..self },
                None => self,
            },
        }
    }
}

/// The strings of an instrument that is not fretted, tuned as in `tuning`; a
/// double bass's extension may be set to a note.
pub(crate) fn strings_of(inst: &Instrument, tuning: Option<&Tuning>, set: Option<Pitch>) -> Strings {
    // What is feasible differs from hand to hand. These follow what books and
    // players say, turned into lengths on a string of the usual length:
    // - Violin: a fourth and a fifth have "no restrictions"; a sixth "is not
    //   always secure", and some hands cannot reach an octave low on the string
    //   (Leach, "String Harmonics"). Players call the fifth a stretch.
    // - Viola: the same hands on a longer string; a fourth is usual anywhere.
    // - Cello, thumb to third finger: a fourth anywhere; fifths work in the low
    //   register too (Messina; Welbanks), octaves only high up.
    // - Double bass: a fourth from the first thumb position, near the seventh
    //   semitone (Vienna Symphonic Library), and often a major third instead
    //   (Hultgren).
    let (length, easy, reach) = match inst.id {
        "harp" | crate::levers::LEVER_HARP => return Strings::Harp,
        "violin" => (328.0, 90.0, 125.0),
        "viola" => (375.0, 90.0, 125.0),
        "cello" => (690.0, 165.0, 220.0),
        "double-bass" => (1050.0, 135.0, 180.0),
        _ => return Strings::Unknown,
    };
    let Some(tuning) = tuning else { return Strings::Unknown };
    let mut open: Vec<(u8, Pitch)> = tuning.strings.iter().zip(1..).map(|(s, n)| (n, s.open)).collect();
    // The extension sounds as an open string at the note it is set to, or at
    // its lowest (Gould, p. 393).
    let extended = tuning.extension.map_or(tuning.len() as u8, |e| e.0);
    if let Some(p) = set.or(tuning.extension.map(|e| e.1)) {
        open.push((extended, p));
    }
    Strings::Known { open, hand: Hand { fretted: false, length, easy, reach, highest: 29 } }
}

/// The strings of a fretted instrument at `t`, open at the capo.
pub(crate) fn fretted_strings(fr: &Frets, t: Frac) -> Option<Strings> {
    let tuning = fr.tuning_at(t)?;
    let capo = fr.capo_at(t);
    let open = (1..=tuning.len() as u8)
        .filter_map(|n| {
            let open = tuning.strings[n as usize - 1].open;
            let up = tuning.semitones(Fretting { string: n, fret: 0 }, capo)? - open.semitones();
            Some((n, open.transpose(crate::model::capo_interval(up.max(0) as u8))))
        })
        .collect();
    Some(Strings::Known { open, hand: Hand { fretted: true, length: 0.0, easy: 0.0, reach: 0.0, highest: tuning.frets as i32 - capo as i32 } })
}

/// A way to play one note, and how much a player would rather not.
#[derive(Clone)]
struct Way {
    base: Pitch,
    touch: Vec<u8>,
    partial: u8,
    /// The string, for a natural harmonic.
    string: Option<u8>,
    cost: f64,
}

struct Problem {
    msg: String,
    label: &'static str,
    help: String,
}

fn nice(p: Pitch) -> String {
    format!("{}{}", crate::fretted::pitch_class_name(p), p.octave)
}

/// The notes to try for a stopped harmonic, best first: the partial and what
/// it costs. A fourth is the usual one on bowed strings, the octave on frets.
fn stopped_partials(hand: Hand) -> &'static [(u8, f64)] {
    if hand.fretted {
        &[(2, 4.0), (3, 5.0), (4, 5.5), (5, 7.0)]
    } else if hand.length > 1000.0 {
        // A minor third is not one to ask of a double bass.
        &[(4, 4.0), (3, 5.0), (5, 7.0)]
    } else {
        &[(4, 4.0), (3, 5.0), (5, 7.0), (6, 8.0)]
    }
}

/// Whether some string can be stopped at `base` and touched above it.
fn stoppable(open: &[(u8, Pitch)], hand: Hand, string: Option<u8>, base: Pitch, touch: &[u8]) -> Result<(), Problem> {
    let at: Vec<i32> = open.iter().filter(|s| string.is_none_or(|n| n == s.0)).map(|s| base.semitones() - s.1.semitones()).collect();
    if !at.iter().any(|&k| (0..=hand.highest).contains(&k)) {
        let on = string.map_or("no string".to_string(), |s| format!("string {s} cannot"));
        return Err(Problem {
            msg: format!("{on} {} stopped at {}", if string.is_some() { "be" } else { "can be" }, nice(base)),
            label: "this harmonic cannot be played",
            help: "write the note that sounds, `#harmonic[…]`, and Rastrum looks for a fingering".into(),
        });
    }
    if at.iter().any(|&k| (0..=hand.highest).contains(&k) && hand.reaches(k, touch)) {
        return Ok(());
    }
    let to = base.transpose(touch_interval(touch.iter().copied().max().unwrap_or(0)));
    Err(Problem {
        msg: format!("the hand cannot reach from {} to {} on one string", nice(base), nice(to)),
        label: "too wide a stretch",
        help: "touch the string nearer the stopped note (`touch: 4` is a major third above it), or stop a higher note on a lower string; `#set techniques(hand-reach: 150mm)` gives the reach of your own hand".into(),
    })
}

/// Whether `base` can be stopped and touched only with a wide stretch.
fn is_wide(open: &[(u8, Pitch)], hand: Hand, string: Option<u8>, base: Pitch, touch: &[u8]) -> bool {
    let mut at = open.iter().filter(|s| string.is_none_or(|n| n == s.0)).map(|s| base.semitones() - s.1.semitones());
    !hand.fretted && !at.any(|k| (0..=hand.highest).contains(&k) && hand.stretch(k, touch) <= hand.easy)
}

/// Every way to make `sounding` sound, the easiest first.
fn ways(open: &[(u8, Pitch)], hand: Hand, string: Option<u8>, sounding: Pitch, spec: &HarmonicSpec) -> Vec<Way> {
    let mut out = vec![];
    let wanted = |n: u8| spec.partial.is_none_or(|p| p == n);
    if matches!(spec.kind, HarmonicKind::Auto | HarmonicKind::Natural) {
        for &(s, p) in open.iter().filter(|s| string.is_none_or(|n| n == s.0)) {
            for n in (2..=HIGHEST).filter(|&n| wanted(n)) {
                if sounding.semitones() - p.semitones() != partial_interval(n).semis {
                    continue;
                }
                let touch: Vec<u8> = touch_for(n).into_iter().collect();
                if hand.fretted && touch.is_empty() {
                    continue;
                }
                // The 7th and 11th are far out of tune, and the highest are hard to find.
                let cost = match n {
                    2..=6 => n as f64 * 0.4,
                    8 => 3.2,
                    7 => 8.0,
                    11 => 10.0,
                    _ => 6.0 + n as f64 * 0.05,
                };
                out.push(Way { base: p, touch, partial: n, string: Some(s), cost });
            }
        }
    }
    if matches!(spec.kind, HarmonicKind::Auto | HarmonicKind::Artificial) {
        for &(n, cost) in stopped_partials(hand).iter().filter(|x| wanted(x.0)) {
            let base = sounding.transpose(partial_interval(n).neg());
            let Some(t) = touch_for(n) else { continue };
            let open_too = open.iter().any(|s| s.1.semitones() == base.semitones());
            if !open_too && stoppable(open, hand, string, base, &[t]).is_ok() {
                // A wide stretch is the last resort.
                let cost = cost + if is_wide(open, hand, string, base, &[t]) { 3.5 } else { 0.0 };
                out.push(Way { base, touch: vec![t], partial: n, string: None, cost });
            }
        }
    }
    out.sort_by(|a, b| a.cost.total_cmp(&b.cost));
    out
}

/// The places of the usual nodes, for a message.
fn places() -> String {
    let all: Vec<String> = (2..=12).filter(|&t| partial_at(t).is_some()).map(|t| t.to_string()).collect();
    format!("a string sounds a harmonic when it is touched {}, 16, 19 or 24 semitones above the open string or the stopped note", all.join(", "))
}

fn no_node(touch: &[u8]) -> Problem {
    match touch {
        [t] => Problem { msg: format!("a string touched {t} semitone{} up sounds no harmonic", if *t == 1 { "" } else { "s" }), label: "there is no node here", help: places() },
        _ => Problem {
            msg: format!("a string touched {} semitones up sounds no harmonic", touch.iter().map(u8::to_string).collect::<Vec<_>>().join(" and ")),
            label: "no partial has a node at each of these",
            help: format!("two places sound the lowest partial they share, up to the {HIGHEST_DOUBLE}th: `touch: 5+7` sounds the 12th. {}", places()),
        },
    }
}

/// How `h` is played; the way it was asked for, with what is wrong with it.
fn play(h: &Head, spec: &HarmonicSpec, strings: &Strings, name: &str, taken: &[u8]) -> (Option<Way>, Option<Problem>) {
    use HarmonicKind::*;
    use HarmonicNote::*;
    let p = h.pitch;
    let (open, hand): (&[(u8, Pitch)], _) = match strings {
        Strings::Known { open, hand } => (open, Some(*hand)),
        _ => (&[], None),
    };
    let harp = matches!(strings, Strings::Harp);
    if harp || hand.is_none() && spec.kind == Harp {
        // The written note is the string (Gould, "Harp").
        let n = spec.partial.or_else(|| partial_of(&spec.touch)).unwrap_or(2);
        let base = if spec.note == Some(Sounding) { p.transpose(partial_interval(n).neg()) } else { p };
        let way = Way { base, touch: touch_for(n).into_iter().collect(), partial: n, string: None, cost: 0.0 };
        let odd = harp && (!matches!(n, 2 | 3 | 5) || matches!(spec.kind, Pinch | Artificial));
        let problem = odd.then(|| Problem {
            msg: if matches!(spec.kind, Pinch | Artificial) { "harp strings are not stopped".into() } else { format!("the {n}th partial does not speak on a harp") },
            label: "not a harmonic of the harp",
            help: "write `#harmonic[…]` round the string for the octave, or `partial: 3` or `5` for the twelfth or seventeenth".into(),
        });
        return (Some(way), problem);
    }
    let natural_at = |base: Pitch| open.iter().find(|s| s.1.semitones() == base.semitones() && h.string.is_none_or(|n| n == s.0)).copied();
    // A fret in tab is a place on the string; a pitch is what sounds, unless
    // the note is one that is stopped.
    let note = spec.note.unwrap_or(match spec.kind {
        Auto | Natural if h.from_tab && spec.touch.is_empty() && spec.partial.is_none() => Touched,
        Auto | Natural if spec.touch.is_empty() && !h.from_tab => Sounding,
        _ => Stopped,
    });
    let default_touch = if hand.is_some_and(|h| h.fretted) { 12 } else { 5 };
    let touch = if !spec.touch.is_empty() {
        spec.touch.clone()
    } else {
        spec.partial.and_then(touch_for).map_or(vec![default_touch], |t| vec![t])
    };
    if matches!(spec.kind, Auto | Natural) && note == Touched && spec.touch.is_empty() {
        // The string whose node it is.
        let at = |s: &&(u8, Pitch)| h.string.is_none_or(|n| n == s.0) && !taken.contains(&s.0);
        let found = open.iter().filter(at).filter_map(|&(s, o)| {
            let t = u8::try_from(p.semitones() - o.semitones()).ok()?;
            let n = partial_at(t).filter(|&n| spec.partial.is_none_or(|x| x == n))?;
            Some(Way { base: o, touch: vec![t], partial: n, string: Some(s), cost: n as f64 })
        });
        let best = found.min_by(|a, b| a.cost.total_cmp(&b.cost));
        let problem = (best.is_none() && !open.is_empty()).then(|| match h.string.and_then(|n| open.iter().find(|s| s.0 == n)) {
            Some(s) if p.semitones() > s.1.semitones() => no_node(&[(p.semitones() - s.1.semitones()) as u8]),
            _ => Problem { msg: format!("no open string of the {name} has a node at {}", nice(p)), label: "touched here, no string sounds a harmonic", help: places() },
        });
        return (best, problem);
    }
    if note == Sounding {
        let Some(hand) = hand else {
            if matches!(spec.kind, Auto | Natural) {
                return (None, None);
            }
            let n = partial_of(&touch).unwrap_or(4);
            return (Some(Way { base: p.transpose(partial_interval(n).neg()), touch, partial: n, string: None, cost: 0.0 }), None);
        };
        if !matches!(spec.kind, Pinch | Touch | Harp) && spec.touch.is_empty() {
            let found = ways(open, hand, h.string, p, spec);
            let free = found.iter().find(|w| w.string.is_none_or(|s| !taken.contains(&s)));
            if let Some(w) = free {
                return (Some(w.clone()), None);
            }
            let other = ways(open, hand, None, p, &HarmonicSpec::default());
            let help = match other.first() {
                Some(w) if w.string.is_none() => format!("it can be stopped at {} and touched at {}: `#harmonic[…]` without a kind writes that", nice(w.base), nice(w.base.transpose(touch_interval(w.touch[0])))),
                Some(w) => format!("the {} string has it, as partial {}", crate::fretted::pitch_class_name(w.base), w.partial),
                None => {
                    let by = |p: Option<Pitch>, n: i32| p.map(|p| p.transpose(touch_interval(n as u8))).map(nice).unwrap_or_default();
                    let (low, high) = (open.iter().map(|s| s.1).min_by_key(|p| p.semitones()), open.iter().map(|s| s.1).max_by_key(|p| p.semitones()));
                    let gap = partial_interval(if hand.fretted { 2 } else { 3 }).semis + 1;
                    if low.is_some_and(|l| p.semitones() < l.semitones() + gap) {
                        format!("its lowest harmonic is {}, and below {} only the octaves and twelfths of the open strings sound", by(low, 12), by(low, gap))
                    } else {
                        let top = stopped_partials(hand).iter().map(|x| partial_interval(x.0).semis).max().unwrap_or(24);
                        format!("its harmonics go up to about {}; try another octave", by(high, hand.highest + top))
                    }
                }
            };
            let what = match (spec.kind, h.string) {
                (Natural, None) => format!("no open string of the {name} sounds {} as a harmonic", nice(p)),
                (_, Some(s)) => format!("string {s} of the {name} cannot sound {} as a harmonic", nice(p)),
                _ => format!("the {name} cannot play {} as a harmonic", nice(p)),
            };
            return (None, Some(Problem { msg: what, label: "drawn as written", help }));
        }
    }
    // From here the place it is touched is known.
    let partial = partial_of(&touch);
    let down = match note {
        Stopped => Interval::UNISON,
        Touched => touch_interval(touch[0]).neg(),
        Sounding => partial_interval(partial.unwrap_or(4)).neg(),
    };
    let base = p.transpose(down);
    let n = partial.unwrap_or(1);
    let string = if matches!(spec.kind, Auto | Natural) { natural_at(base) } else { None };
    let way = Way { base, touch: touch.clone(), partial: n, string: string.map(|s| s.0), cost: 0.0 };
    if spec.kind != Pinch && partial.is_none() {
        return (Some(way), Some(no_node(&touch)));
    }
    let Some(hand) = hand else { return (Some(way), None) };
    if spec.kind == Natural && string.is_none() {
        let names: Vec<String> = open.iter().rev().map(|s| nice(s.1)).collect();
        let problem = Problem { msg: format!("{} is not an open string of the {name}", nice(base)), label: "a natural harmonic is on an open string", help: format!("with `touch:`, write the open string: {}", names.join(", ")) };
        return (Some(way), Some(problem));
    }
    if matches!(spec.kind, Pinch | Harp) && !hand.fretted {
        let problem = Problem { msg: format!("a {} harmonic is played on a plucked string", if spec.kind == Pinch { "pinch" } else { "harp" }), label: "on a bowed instrument", help: "`#harmonic(artificial)[…]` stops the string and touches it a fourth higher".into() };
        return (Some(way), Some(problem));
    }
    let problem = string.is_none().then(|| stoppable(open, hand, h.string, base, if spec.kind == Pinch { &[] } else { &touch }).err()).flatten();
    (Some(way), problem)
}

/// Work out every harmonic of a staff that has not been yet: how it is
/// played, what is written for it, and what is wrong with it.
pub(crate) fn resolve(cx: &mut Ctx, staff: &mut Staff, strings_at: &dyn Fn(Frac) -> Option<(Strings, String)>, style: &Style) {
    for v in staff.voices.iter_mut().filter(|v| !v.cue) {
        // Notes tied to a harmonic go on as one (Gould: "both notes take ties").
        for ei in 1..v.events.len() {
            let (a, b) = v.events.split_at_mut(ei);
            let (prev, e) = (&a[ei - 1], &mut b[0]);
            let tied = prev.heads.iter().any(|p| p.tie && e.heads.iter().any(|h| h.pitch.semitones() == p.pitch.semitones()));
            if !tied || e.kind != EvKind::Note || spec_of(e).is_some() {
                continue;
            }
            if let Some((i, spec, span)) = spec_of(prev) {
                let own = prev.tweak(Obj::Technique(i)).cloned();
                if let Some(t) = own {
                    e.adjust(Obj::Technique(e.techniques.len()), &t);
                }
                e.techniques.push((Technique::Harmonic(HarmonicSpec { tied: true, ..spec }), span));
            }
        }
        let mut lines: Vec<TextLine> = vec![];
        let mut last: Option<Vec<Harmonic>> = None;
        for ei in 0..v.events.len() {
            let e = &v.events[ei];
            if e.kind != EvKind::Note {
                continue;
            }
            let Some((i, spec, span)) = spec_of(e) else {
                last = None;
                continue;
            };
            let Some((mut strings, name)) = strings_at(e.time) else { continue };
            if let Strings::Known { hand, .. } = &mut strings {
                *hand = hand.with_reach(&style.techniques.hand_reach);
            }
            event(cx, &mut v.events[ei], i, &spec, &strings, &name, style, &mut last);
            let role = match spec.kind {
                HarmonicKind::Pinch => "pinch",
                HarmonicKind::Touch => "touch",
                HarmonicKind::Harp => "harp",
                _ => continue,
            };
            if !matches!(&strings, Strings::Known { hand, .. } if hand.fretted) && role != "pinch" {
                continue;
            }
            // One line over the notes of `#harmonic(pinch)[ … ]`.
            match lines.last_mut() {
                Some(l) if l.span == span && (l.end + 1..ei).all(|k| v.events[k].kind != EvKind::Note) => l.end = ei,
                _ => lines.push(TextLine { start: ei, end: ei, role: "harmonic", label: role.into(), scope: v.events[ei].scope, span, tweak: v.events[ei].tweak(Obj::Technique(i)).cloned().map(Box::new) }),
            }
        }
        v.text_lines.extend(lines);
    }
}

/// The harmonic an event asks for and has not got yet.
fn spec_of(e: &Event) -> Option<(usize, HarmonicSpec, Span)> {
    e.techniques.iter().enumerate().find_map(|(i, (t, span))| match t {
        Technique::Harmonic(s) if !s.done => Some((i, s.clone(), *span)),
        _ => None,
    })
}

#[allow(clippy::too_many_arguments)]
fn event(cx: &mut Ctx, e: &mut Event, i: usize, spec: &HarmonicSpec, strings: &Strings, name: &str, style: &Style, last: &mut Option<Vec<Harmonic>>) {
    let ts = &style.techniques;
    for (t, _) in &mut e.techniques {
        if let Technique::Harmonic(s) = t {
            s.done = true;
        }
    }
    let own = e.tweak(Obj::Technique(i)).cloned();
    let fretted = matches!(strings, Strings::Known { hand, .. } if hand.fretted);
    let harp = matches!(strings, Strings::Harp);
    let mut taken: Vec<u8> = vec![];
    let mut played = vec![];
    let mut circles = 0;
    let mut aside = vec![];
    let mut told = false;
    for h in e.heads.iter_mut().filter(|h| !h.dead) {
        let (way, problem) = play(h, spec, strings, name, &taken);
        if let Some(p) = problem.filter(|_| !told && !spec.tied && ts.check_harmonics == "warn") {
            cx.warn(e.span, p.msg).code(W0028).label(p.label).help(p.help);
            told = true;
        }
        let Some(way) = way else {
            // As written: at sounding pitch, with a circle.
            circles += 1;
            continue;
        };
        taken.extend(way.string);
        let sounding = if spec.kind == HarmonicKind::Pinch && spec.partial.is_none() && spec.touch.is_empty() { way.base } else if way.partial < 2 { way.base } else { way.base.transpose(partial_interval(way.partial)) };
        // What sounds keeps the spelling it was written with.
        let sounding = if h.pitch.semitones() == sounding.semitones() { h.pitch } else { sounding };
        let natural = way.string.is_some();
        let wide = match strings {
            Strings::Known { open, hand } => !natural && spec.kind != HarmonicKind::Pinch && is_wide(open, *hand, h.string, way.base, &way.touch),
            _ => false,
        };
        let mut harm = Harmonic { wide, base: way.base, touch: way.touch, sounding, given: h.pitch, natural, main: true, extra: false };
        // The bracketed pitch, where the fingering does not say it to
        // players at once.
        let mut unusual = match harm.touch.as_slice() {
            [12] => false,
            [5] => fretted,
            _ => true,
        };
        if harp {
            circles += 1;
            h.pitch = harm.base;
            unusual = way.partial != 2;
        } else if spec.kind == HarmonicKind::Pinch {
            harm.touch.clear();
            h.pitch = harm.base;
            unusual = sounding != harm.base;
        } else if natural {
            let asked = !spec.touch.is_empty() || spec.note == Some(HarmonicNote::Touched);
            let touched = asked || match ts.natural_harmonics.as_str() {
                "touched" => true,
                "sounding" => false,
                _ => fretted,
            };
            if fretted || touched {
                h.string = way.string;
            }
            match harm.touched(0).filter(|_| touched) {
                Some(at) => {
                    h.pitch = at;
                    h.head = if fretted { Notehead::Diamond } else { Notehead::DiamondOpen };
                    harm.main = false;
                    // Which string is part of the fingering.
                    h.string_written |= !fretted || harm.touch != [12];
                }
                None => {
                    h.pitch = sounding;
                    circles += 1;
                    unusual = false;
                }
            }
        } else {
            h.pitch = harm.base;
        }
        let shown = spec.sounding.unwrap_or(match ts.sounding_pitches.as_str() {
            "always" => harm.sounding != h.pitch,
            "never" => false,
            _ => unusual && way.partial >= 2,
        });
        if shown && !spec.tied {
            aside.push(sounding);
        }
        h.harm = Some(Box::new(harm.clone()));
        played.push(harm);
    }
    // Said once for a harmonic that is repeated.
    if spec.sounding.is_none() && last.as_ref() == Some(&played) {
        aside.clear();
    }
    e.sounding = aside.into_iter().filter_map(|p| Some(Head { pitch: p, written: p, harm: None, ..plain(e.heads.first()?) })).collect();
    *last = Some(played);
    // Each harmonic of a double stop has its circle (Gould).
    e.arts.extend((0..circles).map(|_| Articulation::Harmonic));
    if let Some(t) = own.filter(|_| circles > 0) {
        e.adjust(Obj::Art(Articulation::Harmonic), &t);
    }
}

/// `h` as a notehead of its own, with nothing written on it.
fn plain(h: &Head) -> Head {
    Head {
        head: Notehead::Normal,
        look: crate::ast::HeadLook { color: h.look.color.clone(), ..Default::default() },
        acc: None,
        fingers: vec![],
        finger_src: vec![],
        string: None,
        string_written: false,
        force: false,
        ask_cautionary: false,
        written_accidental: false,
        ..h.clone()
    }
}

/// Add the diamonds that show where a string is touched to a notation staff.
pub(crate) fn add_touched(e: &mut Event) {
    let tweak = e.techniques.iter().position(|t| matches!(t.0, Technique::Harmonic(_))).and_then(|i| e.tweak(Obj::Technique(i))).cloned();
    let mut added = vec![];
    for h in &e.heads {
        let Some(m) = h.harm.as_ref().filter(|m| !m.extra) else { continue };
        // A circle says it all.
        if m.natural && m.main || e.arts.contains(&Articulation::Harmonic) && !m.natural {
            continue;
        }
        for i in if m.natural { 1 } else { 0 }..m.touch.len() {
            let Some(p) = m.touched(i) else { continue };
            let mut d = Head { pitch: p, written: p, head: Notehead::DiamondOpen, harm: Some(Box::new(Harmonic { extra: true, main: false, ..(**m).clone() })), ..plain(h) };
            d.look.tweak = tweak.clone().map(Box::new);
            added.push(d);
        }
    }
    e.heads.extend(added);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engrave, Options};

    fn score(src: &str) -> crate::model::Built {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let opts = Options::default();
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        crate::model::build(&sources, &doc, &opts, &style, &mut diags)
    }

    /// The noteheads of each note of the first staff, its sounding pitches in
    /// brackets, and the warnings' codes.
    fn heads(src: &str) -> (Vec<(Vec<i32>, Vec<i32>)>, Vec<&'static str>) {
        let out = engrave(src, &Options::default()).unwrap_or_else(|d| panic!("{src}: {d:?}"));
        let semis = |h: &[Head]| h.iter().map(|h| h.pitch.semitones()).collect::<Vec<_>>();
        let s = score(src);
        let notes = s.staves[0].voices[0].events.iter().filter(|e| e.kind == EvKind::Note).map(|e| (semis(&e.heads), semis(&e.sounding))).collect();
        (notes, out.diagnostics.iter().map(|d| d.code).filter(|c| *c == "W0028").collect())
    }

    #[test]
    fn nodes_and_partials() {
        let known = [(2, 9), (3, 6), (4, 5), (5, 4), (6, 7), (7, 3), (8, 8), (9, 5), (10, 7), (12, 2), (16, 5), (19, 3), (24, 4)];
        for (t, n) in known {
            assert_eq!(partial_at(t), Some(n), "touched at {t}");
        }
        assert_eq!([1, 11, 13].map(partial_at), [None; 3]);
        assert_eq!([2, 3, 4, 5, 6].map(touch_for), [Some(12), Some(7), Some(5), Some(4), Some(3)]);
        for n in 2..=HIGHEST {
            assert_eq!(partial_interval(n).semis, (12.0 * (n as f64).log2()).round() as i32, "partial {n}");
        }
        // Two places sound the partial they share.
        assert_eq!(partial_of(&[5, 7]), Some(12));
        assert_eq!(partial_of(&[4, 7]), Some(15));
        assert_eq!(partial_of(&[7, 12]), Some(6));
        assert_eq!(partial_of(&[4, 8]), None);
    }

    #[test]
    fn a_sounding_pitch_finds_its_fingering() {
        // D6 is the 4th partial of the D string: a circle.
        assert_eq!(heads("#part(violin)[ #harmonic[d'1] ]").0, [(vec![86], vec![])]);
        // F sharp 6 is the D string's 5th.
        assert_eq!(heads("#part(violin)[ #harmonic[fs''1] ]").0, [(vec![90], vec![])]);
        // C7 is stopped at C5, and touched a fourth above.
        assert_eq!(heads("#part(violin)[ #harmonic[c''1] ]").0, [(vec![72, 77], vec![])]);
        for low in ["g,1", "gs1"] {
            assert_eq!(heads(&format!("#part(violin)[ #harmonic[{low}] ]")).1, ["W0028"], "{low}");
        }
    }

    #[test]
    fn editors_say_how_it_is_played() {
        let a = crate::analysis::analyze("#part(violin)[ #harmonic[c''2 d] ]", &crate::source::no_loader, &Options::default());
        let of = |i: usize| (a.events[i].pitches.join(" "), a.events[i].harmonics.join(" "));
        assert_eq!(of(0), ("C7".into(), "on C5, touched at F5, sounds C7".into()));
        assert_eq!(of(1).0, "D7");
        assert!(of(1).1.starts_with("on the open"), "{}", of(1).1);
    }

    #[test]
    fn asked_for_fingerings() {
        // The touched major third, with the sounding pitch in brackets.
        assert_eq!(heads("#part(violin)[ #harmonic(artificial, touch: major-third)[a1] ]").0, [(vec![69, 73], vec![97])]);
        assert_eq!(heads("#part(violin)[ #harmonic(artificial)[b1] ]").0, [(vec![71, 76], vec![])]);
        // Two nodes of the G string.
        let (h, w) = heads("#part(violin)[ #harmonic(touch: 5+7)[g,1] ]");
        assert_eq!((h, w.len()), (vec![(vec![60, 62], vec![98])], 0));
        // An open D touched a fourth up sounds two octaves higher.
        assert_eq!(heads("#part(violin)[ #harmonic(note: touched)[g1] ]").0[0].0, [67]);
        // Not an open string; no node; past the hand.
        for bad in ["violin)[ #harmonic(natural, touch: 5)[b1]", "violin)[ #harmonic(touch: 11)[a1]", "double-bass)[ #harmonic(artificial)[f,,1]", "violin)[ #harmonic(pinch)[a1]", "guitar)[ #harmonic[11v3 1]"] {
            assert_eq!(heads(&format!("#part({bad} ]")).1, ["W0028"], "{bad}");
        }
        assert!(heads("#set techniques(check-harmonics: off)\n#part(violin)[ #harmonic(touch: 11)[a1] ]").1.is_empty());
    }

    #[test]
    fn the_hand_reaches_as_far_as_players_say() {
        let warns = |set: &str, part: &str, music: &str| !heads(&format!("#set techniques({set})\n#part({part})[ {music} ]")).1.is_empty();
        let auto = "hand-reach: auto";
        // A fourth and a fifth anywhere on the violin, viola and cello, and an
        // octave higher up only.
        for (part, low, high) in [("violin", "gs,1", "d1"), ("viola", "cs,1", "a1"), ("cello", "cs,1", "c'1")] {
            for (touch, music, bad) in [(5, low, false), (7, low, false), (12, low, true), (12, high, false)] {
                assert_eq!(warns(auto, part, &format!("#harmonic(artificial, touch: {touch})[{music}]")), bad, "{part} {touch} {music}");
            }
        }
        // A fourth from the thumb positions of the double bass.
        assert!(warns(auto, "double-bass", "#harmonic(artificial)[a,1]"));
        assert!(!warns(auto, "double-bass", "#harmonic(artificial)[d1]"));
        // Another hand.
        let fifth = "#harmonic(artificial, touch: fifth)[gs,1]";
        assert!(warns("hand-reach: comfortable", "violin", fifth));
        assert!(warns("hand-reach: 90mm", "violin", fifth));
        assert!(!warns("hand-reach: 160mm", "violin", "#harmonic(artificial, touch: octave)[gs,1]"));
        let out = engrave("#set techniques(hand-reach: big)\n#part(violin)[ c1 ]", &Options::default()).unwrap();
        assert!(out.diagnostics.iter().any(|d| d.message.contains("techniques.hand-reach")));
    }

    #[test]
    fn frets_and_harps() {
        // Tab gives the place touched; the pitch that sounds is in brackets.
        assert_eq!(heads("#part(guitar)[ #harmonic[7v3 1] ]").0, [(vec![62], vec![74])]);
        // A pitch finds its string, and the fret touched.
        let s = score("#part(guitar)[ #harmonic[d'1] ]");
        let h = &s.staves[0].voices[0].events[0].heads[0];
        assert_eq!(h.fret.map(|f| (f.string, f.fret)), Some((3, 7)));
        // The string of the harp, which sounds an octave higher.
        let s = score("#part(harp)[ #staff[ #harmonic[c1] ] #staff[ R ] ]");
        let h = &s.staves[0].voices[0].events[0].heads[0];
        assert_eq!((h.pitch.semitones(), h.harm.as_ref().unwrap().sounding.semitones()), (72, 84));
    }

    #[test]
    fn harmonics_go_on_through_ties_and_passages() {
        assert_eq!(heads("#meter(4/4)\n#part(violin)[ #harmonic[c''2] ~ c ]").0.len(), 2);
        let n = heads("#meter(4/4)\n#part(violin)[ #harmonic(artificial)[b2] ~ b ]").0;
        assert_eq!(n[0].0, n[1].0);
        let s = score("#meter(4/4)\n#part(guitar)[ #harmonic(pinch)[ 5v3 4 7v3 ] #harmonic(touch)[ 5v3 7v3 ] ]");
        let lines: Vec<_> = s.staves[0].voices[0].text_lines.iter().map(|l| (l.start, l.end, l.label.as_str())).collect();
        assert_eq!(lines, [(0, 1, "pinch"), (2, 3, "touch")]);
    }
}
