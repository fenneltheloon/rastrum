//! Reading the document: its parts and their measures, with everything in
//! them at its time.

use std::collections::HashMap;

use roxmltree::Node;

use super::Lost;
use crate::ast::{Duration, TimeSpec};
use crate::instruments::ClefKind;
use crate::pitch::{Frac, Interval, Key, Mode, Pitch};
use crate::write::length;

/// Shorthands for reading elements.
pub(super) trait Element<'a>: Sized {
    fn child(self, name: &str) -> Option<Node<'a, 'a>>;
    fn all(self, name: &'static str) -> Box<dyn Iterator<Item = Node<'a, 'a>> + 'a>;
    /// The text of a child, trimmed; `None` if it is empty.
    fn value(self, name: &str) -> Option<&'a str>;
    fn number<T: std::str::FromStr>(self, name: &str) -> Option<T>;
    fn is(self, attribute: &str, value: &str) -> bool;
}

impl<'a> Element<'a> for Node<'a, 'a> {
    fn child(self, name: &str) -> Option<Node<'a, 'a>> {
        self.children().find(|n| n.has_tag_name(name))
    }
    fn all(self, name: &'static str) -> Box<dyn Iterator<Item = Node<'a, 'a>> + 'a> {
        Box::new(self.children().filter(move |n| n.has_tag_name(name)))
    }
    fn value(self, name: &str) -> Option<&'a str> {
        self.child(name).and_then(|n| n.text()).map(str::trim).filter(|t| !t.is_empty())
    }
    fn number<T: std::str::FromStr>(self, name: &str) -> Option<T> {
        self.value(name)?.parse().ok()
    }
    fn is(self, attribute: &str, value: &str) -> bool {
        self.attribute(attribute) == Some(value)
    }
}

/// An instrument of a part, as the part list has it.
#[derive(Clone, Debug, Default)]
pub(super) struct Player {
    pub id: String,
    pub name: String,
    pub sound: Option<String>,
    /// General MIDI program, from 1.
    pub program: Option<u8>,
    /// General MIDI key of unpitched percussion, from 0.
    pub key: Option<u8>,
}

#[derive(Debug, Default)]
pub(super) struct RawPart<'a> {
    pub name: String,
    /// `None` if the file does not say.
    pub short: Option<String>,
    pub players: Vec<Player>,
    pub staves: usize,
    /// In a score at concert pitch: how the part of its own is transposed.
    pub own_transposition: Option<Interval>,
    pub bars: Vec<RawBar<'a>>,
}

/// A barline as the file has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Line {
    /// `Some("dashed")`…, if a style is written.
    pub style: Option<&'static str>,
    pub forward: bool,
    pub backward: bool,
}

impl Line {
    /// Join the barline at the end of a bar with the one at the start of the
    /// next.
    pub fn with(self, next: Line) -> Line {
        Line { style: self.style.or(next.style), forward: self.forward || next.forward, backward: self.backward || next.backward }
    }
    pub fn text(self) -> &'static str {
        match (self.backward, self.forward, self.style) {
            (true, true, _) => ":|:",
            (true, false, _) => ":|",
            (false, true, _) => "|:",
            (_, _, Some("light-heavy")) => "|.",
            (_, _, Some("light-light" | "heavy-light" | "heavy-heavy")) => "||",
            (_, _, Some("dashed" | "dotted")) => "|!",
            _ => "|",
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct RawBar<'a> {
    pub implicit: bool,
    pub number: String,
    /// How long its music is: up to where the last note or rest ends.
    pub used: Frac,
    /// How long the rests for the whole bar say it is.
    pub resting: Option<Frac>,
    pub time: Option<TimeSpec>,
    pub keys: Vec<(Frac, Option<usize>, Option<Key>)>,
    pub clefs: Vec<(Frac, usize, Option<ClefKind>)>,
    pub transposes: Vec<(Frac, Option<usize>, Interval)>,
    /// `<staff-details>`.
    pub details: Vec<(Frac, usize, Node<'a, 'a>)>,
    pub notes: Vec<RawNote<'a>>,
    /// Directions, with the staff and voice they name.
    pub directions: Vec<(Frac, usize, Option<&'a str>, Node<'a, 'a>)>,
    pub harmonies: Vec<(Frac, usize, Node<'a, 'a>)>,
    pub figures: Vec<(Frac, usize, Node<'a, 'a>)>,
    pub start: Line,
    pub end: Line,
    pub middle: Vec<(Frac, Line)>,
    pub endings: Vec<(Frac, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Note,
    Rest,
    BarRest,
}

/// A note, chord or rest.
#[derive(Clone, Debug)]
pub(super) struct RawNote<'a> {
    pub at: Frac,
    pub dur: Frac,
    pub staff: usize,
    pub voice: &'a str,
    pub kind: Kind,
    pub value: Option<Duration>,
    /// The ratio of the tuplets round it.
    pub ratio: (u32, u32),
    /// A grace note, and whether it is slashed.
    pub grace: Option<bool>,
    pub cue: bool,
    pub hidden: bool,
    /// The `<note>` of each note of the chord.
    pub nodes: Vec<Node<'a, 'a>>,
}

pub(super) fn duration(name: &str, dots: usize) -> Option<Duration> {
    const NAMES: [&str; 9] = ["breve", "whole", "half", "quarter", "eighth", "16th", "32nd", "64th", "128th"];
    let log = NAMES.iter().position(|n| *n == name)? as u8;
    Some(Duration { log, dots: dots.min(3) as u8 })
}

/// The key of a signature: major or minor unless the file names another mode.
pub(super) fn key(fifths: i32, mode: &str) -> Key {
    let mode = match mode.to_lowercase().as_str() {
        "none" if fifths == 0 => return Key::open(),
        m => Mode::parse(m).unwrap_or(Mode::Major),
    };
    // The major keys, then by where the mode's tonic is among them.
    let mut tonic = fifths.clamp(-7, 7) - Key { tonic: Pitch::new(0, 0, 4), mode }.fifths();
    let mut alter = 0;
    // F C G D A E B.
    tonic += 1;
    while tonic < 0 {
        tonic += 7;
        alter -= 1;
    }
    while tonic > 6 {
        tonic -= 7;
        alter += 1;
    }
    Key { tonic: Pitch::new(crate::pitch::SHARP_ORDER[tonic as usize], alter, 4), mode }
}

fn time(n: Node) -> Option<TimeSpec> {
    if n.child("senza-misura").is_some() {
        return Some(TimeSpec::None);
    }
    let beats: Vec<&str> = n.children().filter(|c| c.has_tag_name("beats")).filter_map(|c| c.text()).collect();
    let types: Vec<u32> = n.children().filter(|c| c.has_tag_name("beat-type")).filter_map(|c| c.text()?.trim().parse().ok()).filter(|t| *t > 0 && u32::is_power_of_two(*t)).collect();
    if beats.is_empty() || beats.len() != types.len() {
        return None;
    }
    let unit = *types.iter().max()?;
    let mut groups = vec![];
    for (b, t) in beats.iter().zip(&types) {
        for g in b.split('+') {
            groups.push(g.trim().parse::<u32>().ok().filter(|g| *g > 0 && *g < 1000)? * (unit / t));
        }
    }
    Some(match (&groups[..], n.attribute("symbol")) {
        ([4], Some("common")) if unit == 4 => TimeSpec::Common,
        ([2], Some("cut")) if unit == 2 => TimeSpec::Cut,
        ([b], _) => TimeSpec::Fraction(*b, unit),
        _ => TimeSpec::Additive(groups, unit),
    })
}

fn clef(n: Node) -> Option<ClefKind> {
    use ClefKind::*;
    let line: Option<i32> = n.number("line");
    Some(match (n.value("sign")?, line, n.number("clef-octave-change").unwrap_or(0)) {
        ("G", None | Some(2), 0) => Treble,
        ("G", None | Some(2), -1) => Treble8vb,
        ("G", None | Some(2), 1) => Treble8va,
        ("G", None | Some(2), 2) => Treble15ma,
        ("F", None | Some(4), 0) => Bass,
        ("F", None | Some(4), -1) => Bass8vb,
        ("F", None | Some(4), 1) => Bass8va,
        ("F", Some(3), 0) | ("C", Some(5), 0) => Baritone,
        ("C", None | Some(3), 0) => Alto,
        ("C", Some(4), 0) => Tenor,
        ("C", Some(1), 0) => Soprano,
        ("C", Some(2), 0) => MezzoSoprano,
        ("percussion", ..) => Percussion,
        ("TAB", ..) => Tab,
        _ => return None,
    })
}

/// From written to sounding pitch.
fn transposition(n: Node) -> Interval {
    let chromatic = n.number::<f64>("chromatic").unwrap_or(0.0).round() as i32;
    // The nearest interval of as many semitones.
    let usual = |c: i32| [0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6][c.unsigned_abs() as usize % 12] * c.signum() + 7 * (c / 12);
    let diatonic = n.number("diatonic").unwrap_or_else(|| usual(chromatic));
    let octaves: i32 = n.number("octave-change").unwrap_or(0);
    Interval::new(diatonic + 7 * octaves, chromatic + 12 * octaves)
}

fn style(name: &str) -> Option<&'static str> {
    ["light-heavy", "light-light", "heavy-light", "heavy-heavy", "dashed", "dotted", "none", "tick", "short"].into_iter().find(|s| *s == name)
}

/// The measures of each part, in either order the file can have them.
fn measures<'a>(root: Node<'a, 'a>) -> Vec<(&'a str, Vec<(Node<'a, 'a>, Node<'a, 'a>)>)> {
    let mut parts: Vec<(&str, Vec<_>)> = vec![];
    let mut put = |id, measure, content| match parts.iter_mut().find(|p| p.0 == id) {
        Some(p) => p.1.push((measure, content)),
        None => parts.push((id, vec![(measure, content)])),
    };
    let id = |n: Node<'a, 'a>| n.attribute("id").unwrap_or("");
    if root.has_tag_name("score-timewise") {
        root.all("measure").for_each(|m| m.all("part").for_each(|p| put(id(p), m, p)));
    } else {
        root.all("part").for_each(|p| p.all("measure").for_each(|m| put(id(p), m, m)));
    }
    parts
}

/// The parts of a score, in the order of its part list.
pub(super) fn parts<'a>(root: Node<'a, 'a>, lost: &mut Lost) -> Vec<RawPart<'a>> {
    let listed: Vec<Node> = root.child("part-list").into_iter().flat_map(|l| l.all("score-part")).collect();
    let mut music = measures(root);
    let place = |id: &str| listed.iter().position(|l| l.is("id", id)).unwrap_or(usize::MAX);
    music.sort_by_key(|m| place(m.0));
    music
        .into_iter()
        .map(|(id, bars)| {
            let entry = listed.iter().find(|l| l.is("id", id)).copied();
            let mut part = entry.map(describe).unwrap_or_default();
            part.staves = 1;
            let mut r = Reader { divisions: 1, part, lost };
            for (m, content) in bars {
                r.bar(m, content);
            }
            r.part
        })
        .collect()
}

/// A name as it is printed: that of the part list unless its display says
/// otherwise.
fn name(n: Node, plain: &str, display: &str) -> String {
    let shown = n.child(display).map(|d| {
        d.children()
            .map(|c| match (c.tag_name().name(), c.text().unwrap_or("").trim()) {
                ("accidental-text", "flat") => "♭",
                ("accidental-text", "sharp") => "♯",
                ("accidental-text", "natural") => "♮",
                _ => c.text().unwrap_or(""),
            })
            .collect::<String>()
    });
    let text = shown.filter(|s| !s.trim().is_empty()).or_else(|| n.value(plain).map(str::to_string)).unwrap_or_default();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn describe<'a>(n: Node<'a, 'a>) -> RawPart<'a> {
    let players = n
        .all("score-instrument")
        .map(|i| {
            let id = i.attribute("id").unwrap_or("");
            let midi = n.all("midi-instrument").find(|m| m.is("id", id));
            Player {
                id: id.into(),
                name: i.value("instrument-name").unwrap_or("").into(),
                sound: i.value("instrument-sound").map(str::to_string),
                program: midi.and_then(|m| m.number("midi-program")),
                key: midi.and_then(|m| m.number::<u8>("midi-unpitched")).and_then(|k| k.checked_sub(1)),
            }
        })
        .collect();
    RawPart { name: name(n, "part-name", "part-name-display"), short: n.child("part-abbreviation").map(|_| name(n, "part-abbreviation", "part-abbreviation-display")), players, ..RawPart::default() }
}

struct Reader<'a, 'l> {
    divisions: i64,
    part: RawPart<'a>,
    lost: &'l mut Lost,
}

impl<'a> Reader<'a, '_> {
    fn ticks(&self, n: Node<'a, 'a>) -> i64 {
        n.number::<f64>("duration").filter(|d| d.is_finite()).unwrap_or(0.0).round() as i64
    }
    fn long(&self, ticks: i64) -> Frac {
        Frac::new(ticks, 4 * self.divisions)
    }

    fn bar(&mut self, m: Node<'a, 'a>, content: Node<'a, 'a>) {
        let mut bar = RawBar { implicit: m.is("implicit", "yes"), number: m.attribute("number").unwrap_or("").into(), ..RawBar::default() };
        let name = if self.part.name.is_empty() { "a part" } else { &self.part.name };
        self.lost.place(&bar.number, name);
        let mut at = Frac::ZERO;
        // Where the last note of each voice ends by the file's durations, and
        // by its note values: durations of tuplets may be rounded.
        let mut ends: HashMap<(usize, &str), (Frac, Frac)> = HashMap::new();
        // The last note that a chord can join, and when it started.
        let mut chord: Option<(usize, Frac)> = None;
        for n in content.children().filter(Node::is_element) {
            let staff = n.number::<usize>("staff").unwrap_or(1).clamp(1, 16) - 1;
            // Programs keep where a sign was dragged to: to the nearest 16th,
            // it stands at a note, or at a time a person would write.
            let sixteenth = |x: f64| Frac::new((x * 16.0).round().clamp(-1e6, 1e6) as i64, 16);
            let offset = n.number::<f64>("offset").map_or(0.0, |o| o / (4 * self.divisions) as f64);
            let then = if sixteenth(offset).is_zero() { ends.values().find(|e| e.0 == at).map_or(at, |e| e.1) } else { sixteenth(at.f64() + offset).max(Frac::ZERO) };
            match n.tag_name().name() {
                "attributes" => self.attributes(&mut bar, at, n),
                "note" => {
                    if n.child("chord").is_some() {
                        match chord {
                            Some((i, _)) => bar.notes[i].nodes.push(n),
                            None => self.lost.add("note of a chord without its first", "notes of chords without their first"),
                        }
                        continue;
                    }
                    self.part.staves = self.part.staves.max(staff + 1);
                    let long = self.long(self.ticks(n));
                    let voice = n.value("voice").unwrap_or("1");
                    let mut note = self.note(n, at, long, staff, voice);
                    if note.grace.is_none() {
                        let (file, exact) = ends.get(&(staff, voice)).copied().unwrap_or((at, at));
                        note.at = if file == at { exact } else { at };
                        note.dur = settle(&note, long);
                        at = at + long;
                        ends.insert((staff, voice), (at, note.at + note.dur));
                        if note.kind == Kind::BarRest {
                            bar.resting = bar.resting.max(Some(at));
                        } else if !(note.hidden && note.kind == Kind::Note) {
                            bar.used = bar.used.max(note.at + note.dur);
                        }
                    } else {
                        note.at = ends.get(&(staff, voice)).filter(|e| e.0 == at).map_or(at, |e| e.1);
                    }
                    bar.notes.push(note);
                    chord = Some((bar.notes.len() - 1, at));
                }
                "backup" => at = (at - self.long(self.ticks(n))).max(Frac::ZERO),
                "forward" => at = at + self.long(self.ticks(n)),
                "direction" => {
                    self.part.staves = self.part.staves.max(staff + 1);
                    bar.directions.push((then, staff, n.value("voice"), n));
                }
                "harmony" => bar.harmonies.push((then, staff, n)),
                "figured-bass" => {
                    bar.figures.push((then, staff, n));
                    // Several on one note follow each other.
                }
                "barline" => self.barline(&mut bar, at, n),
                "sound" => {}
                _ => {}
            }
        }
        self.part.bars.push(bar);
    }

    fn attributes(&mut self, bar: &mut RawBar<'a>, at: Frac, n: Node<'a, 'a>) {
        if let Some(d) = n.number::<f64>("divisions").filter(|d| *d >= 1.0 && *d < 1e7) {
            self.divisions = d.round() as i64;
        }
        if let Some(s) = n.number::<usize>("staves") {
            self.part.staves = self.part.staves.max(s.clamp(1, 16));
        }
        let staff = |n: Node| n.attribute("number").and_then(|s| s.parse::<usize>().ok()).map(|s| s.clamp(1, 16) - 1);
        for c in n.children().filter(Node::is_element) {
            match c.tag_name().name() {
                "key" => match c.number::<i32>("fifths") {
                    Some(f) => bar.keys.push((at, staff(c), Some(key(f, c.value("mode").unwrap_or(""))))),
                    None => {
                        bar.keys.push((at, staff(c), Some(Key::open())));
                        self.lost.add("key signature with accidentals of its own", "key signatures with accidentals of their own");
                    }
                },
                "time" => {
                    let t = time(c);
                    if t.is_none() {
                        self.lost.add("time signature that Rastrum cannot write", "time signatures that Rastrum cannot write");
                    }
                    // The first of several staves speaks for them all.
                    if bar.time.is_none() {
                        bar.time = t;
                    }
                }
                "clef" => {
                    let s = staff(c).unwrap_or(0);
                    self.part.staves = self.part.staves.max(s + 1);
                    let k = clef(c);
                    if k.is_none() {
                        self.lost.add("clef that Rastrum does not have", "clefs that Rastrum does not have");
                    }
                    bar.clefs.push((at, s, k));
                }
                "transpose" => bar.transposes.push((at, staff(c), transposition(c))),
                "for-part" => {
                    if let Some(t) = c.child("part-transpose") {
                        self.part.own_transposition.get_or_insert(transposition(t));
                    }
                }
                "staff-details" => bar.details.push((at, staff(c).unwrap_or(0), c)),
                _ => {}
            }
        }
    }

    fn barline(&mut self, bar: &mut RawBar<'a>, at: Frac, n: Node<'a, 'a>) {
        let repeat = n.child("repeat");
        let line = Line {
            style: n.value("bar-style").and_then(style),
            forward: repeat.is_some_and(|r| r.is("direction", "forward")),
            backward: repeat.is_some_and(|r| r.is("direction", "backward")),
        };
        let place = n.attribute("location").unwrap_or("right");
        if let Some(e) = n.child("ending").filter(|e| e.is("type", "start")) {
            let printed = e.text().map(str::trim).filter(|t| !t.is_empty());
            let label = printed.or(e.attribute("number")).unwrap_or("").trim();
            bar.endings.push((if place == "left" { Frac::ZERO } else { at }, label.into()));
        }
        if n.child("fermata").is_some() {
            self.lost.add("fermata on a barline", "fermatas on barlines");
        }
        match place {
            "left" => bar.start = bar.start.with(line),
            "middle" => bar.middle.push((at, line)),
            _ => bar.end = bar.end.with(line),
        }
    }

    fn note(&mut self, n: Node<'a, 'a>, at: Frac, long: Frac, staff: usize, voice: &'a str) -> RawNote<'a> {
        let value = n.value("type").and_then(|t| duration(t, n.all("dot").count()));
        let ratio = n.child("time-modification").and_then(|t| Some((t.number::<u32>("actual-notes")?, t.number::<u32>("normal-notes")?)));
        let kind = match n.child("rest") {
            Some(r) if r.is("measure", "yes") => Kind::BarRest,
            Some(_) => Kind::Rest,
            None => Kind::Note,
        };
        RawNote {
            at,
            dur: long,
            staff,
            voice,
            kind,
            value,
            ratio: ratio.filter(|r| r.0 > 0 && r.1 > 0 && r.0 < 1000 && r.1 < 1000).unwrap_or((1, 1)),
            grace: n.child("grace").map(|g| g.is("slash", "yes")),
            cue: n.child("cue").is_some(),
            hidden: n.is("print-object", "no"),
            nodes: vec![n],
        }
    }
}

/// How long a note lasts: as long as its value says, unless the file's
/// duration is another one altogether. One that no values make up (as
/// played, or rounded by a program) is the nearest that some do.
fn settle(n: &RawNote, long: Frac) -> Frac {
    const FINEST: i64 = 64;
    let near = || match Frac::new((long.f64() * FINEST as f64).round() as i64, FINEST) {
        _ if n.ratio != (1, 1) || long.d <= 128 && long.d.count_ones() == 1 => long,
        r if r.is_zero() => long,
        r => r,
    };
    if n.kind == Kind::BarRest {
        return long;
    }
    let Some(v) = n.value else { return near() };
    let exact = length(v) * Frac::new(n.ratio.1 as i64, n.ratio.0 as i64);
    let away = (exact.f64() - long.f64()).abs();
    if away <= exact.f64() / 8.0 { exact } else { near() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_by_their_signature() {
        for fifths in -7..=7 {
            for mode in ["major", "minor", "dorian", "phrygian", "lydian", "mixolydian", "locrian"] {
                assert_eq!(key(fifths, mode).fifths(), fifths, "{mode}");
            }
        }
        assert_eq!(key(-3, "minor").tonic, Pitch::new(0, 0, 4));
        assert_eq!(key(0, "none"), Key::open());
    }

    fn with<T>(xml: &str, f: impl FnOnce(Node) -> T) -> T {
        f(roxmltree::Document::parse(xml).unwrap().root_element())
    }

    #[test]
    fn meters() {
        let t = |x: &str| with(x, time);
        assert!(matches!(t("<time><beats>3+2</beats><beat-type>8</beat-type></time>"), Some(TimeSpec::Additive(g, 8)) if g == [3, 2]));
        assert!(matches!(t("<time><beats>2</beats><beat-type>4</beat-type><beats>3</beats><beat-type>8</beat-type></time>"), Some(TimeSpec::Additive(g, 8)) if g == [4, 3]));
        assert!(matches!(t("<time symbol='cut'><beats>2</beats><beat-type>2</beat-type></time>"), Some(TimeSpec::Cut)));
        assert!(matches!(t("<time><senza-misura/></time>"), Some(TimeSpec::None)));
        assert!(t("<time><beats>x</beats><beat-type>4</beat-type></time>").is_none());
    }

    #[test]
    fn transpositions() {
        let t = |x: &str| with(x, transposition);
        assert_eq!(t("<transpose><chromatic>-2</chromatic></transpose>"), Interval::new(-1, -2));
        assert_eq!(t("<transpose><chromatic>-14</chromatic></transpose>"), Interval::new(-8, -14));
        assert_eq!(t("<transpose><diatonic>-1</diatonic><chromatic>-2</chromatic><octave-change>-1</octave-change></transpose>"), Interval::new(-8, -14));
    }
}
