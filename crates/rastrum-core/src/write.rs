//! Rastrum source, written from music: what importers make of files from
//! other programs.
//!
//! An importer fills in a [`Piece`] with sounding pitches and note values,
//! and [`source`] writes it the way a person would: octaves relative to the
//! note before, accidentals only where the key does not give them, a note
//! value where it changes, empty bars counted (`R*4`), and `#voices` only
//! where voices share a staff.
//!
//! ```
//! use rastrum_core::write::{self, Bar, Event, Item, Part, Piece, Staff, Tone};
//! use rastrum_core::ast::Duration;
//! use rastrum_core::pitch::Pitch;
//!
//! let quarter = Duration { log: 3, dots: 0 };
//! let bar = [0, 2, 4, 0].map(|step| Item::Event(Event::note(vec![Tone::new(Pitch::new(step, 0, 5))], quarter)));
//! let piece = Piece {
//!     bars: vec![Bar::default()],
//!     parts: vec![Part::new("flute", "flute", vec![Staff::new(vec![vec![bar.to_vec()]])])],
//!     ..Piece::default()
//! };
//! assert_eq!(write::source(&piece), "#meter(4/4)\n\n#part(flute)[\n  c4 e g c, |\n]\n");
//! ```

use std::fmt::Write as _;

use crate::ast::{Duration, TimeSpec};
use crate::instruments::{self, ClefKind, Instrument};
use crate::model::{decompose, dur_value, reads_afresh, TimeSig};
use crate::pitch::{spell_alter, Frac, Key, Mode, Pitch};

/// Bars to a line of source, if they are short enough.
const BARS: usize = 4;
/// How long a line may be before its bars are divided.
const WIDTH: usize = 100;

/// What an importer makes of a file.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Imported {
    /// The score as Rastrum source.
    pub source: String,
    /// What the file has that the source does not, for the person importing
    /// it: one sentence for each kind of thing.
    pub notes: Vec<String>,
}

/// A score, as an importer reads it. Times are in whole notes from the start
/// of the music.
#[derive(Clone, Debug, Default)]
pub struct Piece {
    /// Header fields (`title`, `composer`, …) as plain text.
    pub info: Vec<(String, String)>,
    /// Commands for the top of the file (`#transpose(concert)`).
    pub setup: Vec<String>,
    /// The bars all parts share.
    pub bars: Vec<Bar>,
    /// Key signatures at concert pitch, by time.
    pub keys: Vec<(Frac, Key)>,
    /// Commands for every part, by time: tempo and rehearsal marks, endings.
    pub marks: Vec<(Frac, String)>,
    pub parts: Vec<Part>,
}

/// A bar of the score.
#[derive(Clone, Debug, Default)]
pub struct Bar {
    /// The time signature, where it changes. The first bar is in 4/4 without.
    pub time: Option<TimeSpec>,
    /// How long it lasts, if not as long as its time signature says.
    pub len: Option<Frac>,
    /// It is short because it is a pickup, which is not counted.
    pub pickup: bool,
    /// The barline at its end: `|` unless something else is written.
    pub barline: Barline,
}

/// A barline as it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Barline(pub &'static str);

impl Default for Barline {
    fn default() -> Self {
        Barline("|")
    }
}

/// A player.
#[derive(Clone, Debug, Default)]
pub struct Part {
    /// The label, unique in the piece.
    pub label: String,
    /// An id of [`instruments::INSTRUMENTS`].
    pub instrument: String,
    /// The names to print, where they are not the instrument's own.
    pub name: Option<String>,
    pub short: Option<String>,
    /// Keys of its own, at concert pitch, in place of the piece's.
    pub keys: Option<Vec<(Frac, Key)>>,
    /// Lines of the whole part, before the staff with this number.
    pub lines: Vec<(usize, Line)>,
    pub staves: Vec<Staff>,
}

impl Part {
    pub fn new(label: &str, instrument: &str, staves: Vec<Staff>) -> Part {
        Part { label: label.into(), instrument: instrument.into(), staves, ..Part::default() }
    }
}

/// A staff of a part.
#[derive(Clone, Debug, Default)]
pub struct Staff {
    /// For each voice, its music in each bar of the piece. A bar without
    /// items is one the voice has no part in; a bar in which no voice has any
    /// is a bar's rest. In a bar with several voices the first has its stems
    /// up.
    pub voices: Vec<Vec<Vec<Item>>>,
    pub lyrics: Vec<Verse>,
    /// Lines of marks beside the music (`#dynamics`, `#chords`).
    pub lines: Vec<Line>,
}

impl Staff {
    pub fn new(voices: Vec<Vec<Vec<Item>>>) -> Staff {
        Staff { voices, ..Staff::default() }
    }
}

/// A verse of lyrics.
#[derive(Clone, Debug, Default)]
pub struct Verse {
    pub label: Option<String>,
    /// The words of each bar as they are written: a syllable for each note
    /// that takes one (`Glo-`), or `_`. See [`syllable`].
    pub bars: Vec<Vec<String>>,
}

/// Marks beside the music, on spacers.
#[derive(Clone, Debug, Default)]
pub struct Line {
    /// The command and its options: `#dynamics`, `#chords(place: below)`.
    pub command: String,
    /// The marks by time, in order.
    pub marks: Vec<(Frac, String)>,
    /// The marks attach to their spacers (`2-p`) rather than stand before
    /// them (`Cm7 2`).
    pub attached: bool,
}

/// Something in a voice.
#[derive(Clone, Debug)]
pub enum Item {
    Event(Event),
    /// `num` notes in the time of `den`. `unit` is the note value counted,
    /// where it is not plain from the music.
    Tuplet { num: u32, den: u32, unit: Option<Duration>, options: Vec<String>, items: Vec<Item> },
    /// Grace notes before the next note.
    Grace { slash: bool, notes: Vec<Event> },
    /// A command between the notes (`#clef(bass)`), or a barline inside the
    /// bar.
    Command(String),
    /// The player takes up another instrument: its id, and the options after
    /// it.
    Change { instrument: String, options: String },
}

#[derive(Clone, Debug)]
pub struct Event {
    pub what: What,
    pub dur: Duration,
    /// What is written on the note, in any order: `*`, `-p`, `(`, `~`,
    /// `^"dolce"`, `fermata`, `#ped`.
    pub marks: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// A note, or a chord of several.
    Notes(Vec<Tone>),
    Rest,
    /// A rest for the whole bar, whatever its length.
    BarRest,
    /// Time in which nothing is printed.
    Spacer,
    Slash,
}

impl Event {
    pub fn note(tones: Vec<Tone>, dur: Duration) -> Event {
        Event { what: What::Notes(tones), dur, marks: vec![] }
    }
    pub fn rest(dur: Duration) -> Event {
        Event { what: What::Rest, dur, marks: vec![] }
    }
    pub fn spacer(dur: Duration) -> Event {
        Event { what: What::Spacer, dur, marks: vec![] }
    }
    pub fn bar_rest() -> Event {
        Event { what: What::BarRest, dur: Duration { log: 1, dots: 0 }, marks: vec![] }
    }
}

/// How the accidental of a note is asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sign {
    /// Printed where the usual rules print one.
    #[default]
    Auto,
    /// `!`: always printed.
    Forced,
    /// `?`: printed in parentheses.
    Cautionary,
}

/// One note of a chord.
#[derive(Clone, Debug, PartialEq)]
pub struct Tone {
    /// The sounding pitch.
    pub pitch: Pitch,
    pub sign: Sign,
    /// The name of an instrument of a percussion staff (`sn`, `x`), written
    /// in place of the pitch.
    pub drum: Option<String>,
    /// The string it is played on, from the highest.
    pub string: Option<u8>,
    /// This note is tied to the next. Where every note of a chord is, one tie
    /// is written after the chord.
    pub tie: bool,
    /// The arguments of `#notehead(…)`.
    pub head: Option<String>,
    /// Fingerings on this note: `-3`.
    pub fingering: Vec<String>,
}

impl Tone {
    pub fn new(pitch: Pitch) -> Tone {
        Tone { pitch, sign: Sign::Auto, drum: None, string: None, tie: false, head: None, fingering: vec![] }
    }
    pub fn drum(name: &str) -> Tone {
        Tone { drum: Some(name.into()), ..Tone::new(Pitch::new(0, 0, 4)) }
    }
}

/// The note values that last as long as `len` together, the longest first,
/// with at most one dot each. `None` if note values cannot make it up.
pub fn values(mut len: Frac) -> Option<Vec<Duration>> {
    let mut out = vec![];
    while len > Frac::ZERO {
        let fits = |&(log, dots): &(u8, u8)| dur_value(log, dots) <= len;
        let (log, dots) = (0..=8).flat_map(|log| [(log, 1), (log, 0)]).filter(|v| *v != (8, 1)).find(fits)?;
        len = len - dur_value(log, dots);
        out.push(Duration { log, dots });
    }
    Some(out)
}

/// How long a note value lasts, in whole notes.
pub fn length(d: Duration) -> Frac {
    dur_value(d.log, d.dots)
}

/// A note value as it is written: `4.`.
pub fn value(d: Duration) -> String {
    let base = if d.log == 0 { 0 } else { 1u32 << (d.log - 1) };
    format!("{base}{}", ".".repeat(d.dots as usize))
}

/// Plain text as a string in the source, quotes and all.
pub fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' | '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Plain text as Typst markup that prints it, for content in brackets.
pub fn markup(text: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for (i, c) in text.char_indices() {
        let next = text[i + c.len_utf8()..].chars().next();
        let special = match c {
            '\\' | '#' | '[' | ']' | '*' | '_' | '$' | '`' | '<' | '>' | '@' | '~' | '"' | '\'' => true,
            // Comments, dashes and dots that Typst joins.
            '/' => matches!(next, Some('/' | '*')),
            '-' => start || matches!(next, Some('-' | '?')),
            '.' => next == Some('.'),
            // List, heading and term markers at the start of a line; `1.` too.
            '=' | '+' => start,
            _ => false,
        };
        if special && !matches!(c, '"' | '\'') {
            out.push('\\');
        }
        match c {
            '\n' => out.push_str(" \\ "),
            '.' if start_number(&text[..i]) => out.push_str("\\."),
            c => out.push(c),
        }
        start = c == '\n' || start && c == ' ';
    }
    out
}

/// Whether a line is only a number so far, so that a dot would make it a list.
fn start_number(before: &str) -> bool {
    let line = before.rsplit('\n').next().unwrap_or("").trim_start();
    !line.is_empty() && line.chars().all(|c| c.is_ascii_digit())
}

/// A syllable as `#lyrics` reads it back.
pub fn syllable(text: &str, hyphen: bool) -> String {
    let text = text.trim();
    let quote = text.is_empty() || text.contains(|c: char| c.is_whitespace() || "~\"\\[]#|()<>{}@/".contains(c)) || text.ends_with('-') || text.starts_with('_') || text.starts_with('-');
    let mut out = if quote { string(text) } else { text.to_string() };
    if hyphen {
        out.push('-');
    }
    out
}

/// A key as `#key(…)`.
pub fn key(k: Key) -> String {
    let mut tonic = String::from(crate::pitch::STEP_NAMES[k.tonic.step as usize]);
    if k.mode != Mode::Major {
        tonic.make_ascii_lowercase();
    }
    if k.tonic.alter != 0 {
        tonic.push_str(&spell_alter(k.tonic.alter));
    }
    let mode = match k.mode {
        Mode::None => return "#key(none)".into(),
        Mode::Major | Mode::Minor => "",
        Mode::Dorian => " dorian",
        Mode::Phrygian => " phrygian",
        Mode::Lydian => " lydian",
        Mode::Mixolydian => " mixolydian",
        Mode::Locrian => " locrian",
    };
    format!("#key({tonic}{mode})")
}

/// A time signature as `#meter(…)`.
pub fn time(t: &TimeSpec) -> String {
    match t {
        TimeSpec::Fraction(n, d) => format!("#meter({n}/{d})"),
        TimeSpec::Additive(g, d) => format!("#meter({}/{d})", g.iter().map(u32::to_string).collect::<Vec<_>>().join("+")),
        TimeSpec::Common => "#meter(common)".into(),
        TimeSpec::Cut => "#meter(cut)".into(),
        TimeSpec::None => "#meter(none)".into(),
    }
}

/// A bar with its place in the piece.
struct Placed<'a> {
    bar: &'a Bar,
    start: Frac,
    len: Frac,
    /// How long its time signature makes a bar.
    full: Frac,
    free: bool,
}

fn place(bars: &[Bar]) -> Vec<Placed<'_>> {
    let mut sig = TimeSig::new(4, 4);
    let mut start = Frac::ZERO;
    bars.iter()
        .map(|bar| {
            if let Some(t) = &bar.time {
                sig = TimeSig::from_spec(t);
            }
            let len = bar.len.filter(|l| *l > Frac::ZERO).unwrap_or(sig.len());
            let p = Placed { bar, start, len, full: sig.len(), free: sig.is_free() };
            start = start + len;
            p
        })
        .collect()
}

/// When each bar of the piece starts, and when the last one ends.
pub fn starts(bars: &[Bar]) -> Vec<Frac> {
    let placed = place(bars);
    let end = placed.last().map_or(Frac::ZERO, |b| b.start + b.len);
    placed.iter().map(|b| b.start).chain([end]).collect()
}

/// The length command a bar needs, if any.
fn own_length(b: &Placed) -> Option<String> {
    if b.free || b.len == b.full {
        return None;
    }
    let value_of = values(b.len).filter(|v| v.len() == 1);
    Some(match value_of {
        Some(v) if b.bar.pickup => format!("#partial({})", value(v[0])),
        _ => {
            // Say eighths of a bar of eighths, not a reduced fraction.
            format!("#bar-length({}/{})", b.len.n, b.len.d)
        }
    })
}

/// Write a piece as Rastrum source.
pub fn source(piece: &Piece) -> String {
    let bars = place(&piece.bars);
    let mut out = String::new();
    if !piece.info.is_empty() {
        let fields: Vec<String> = piece.info.iter().map(|(k, v)| format!("{k}: [{}]", markup(v.trim()))).collect();
        let one = fields.join(", ");
        if one.len() < WIDTH - 20 {
            let _ = writeln!(out, "#set info({one})");
        } else {
            let _ = writeln!(out, "#set info(\n  {},\n)", fields.join(",\n  "));
        }
    }
    for s in &piece.setup {
        let _ = writeln!(out, "{s}");
    }
    let mut later: Vec<(Frac, String)> = vec![];
    let mut put = |out: &mut String, t: Frac, s: String| {
        if t.is_zero() && !in_global(&s) {
            let _ = writeln!(out, "{s}");
        } else {
            later.push((t, s));
        }
    };
    for (t, k) in &piece.keys {
        put(&mut out, *t, key(*k));
    }
    for (i, b) in bars.iter().enumerate() {
        match &b.bar.time {
            Some(t) => put(&mut out, b.start, time(t)),
            None if i == 0 => put(&mut out, Frac::ZERO, "#meter(4/4)".into()),
            None => {}
        }
        if let Some(l) = own_length(b) {
            put(&mut out, b.start, l);
        }
    }
    for (t, m) in &piece.marks {
        put(&mut out, *t, m.clone());
    }
    later.sort_by(|a, b| a.0.cmp(&b.0));
    if !later.is_empty() {
        let line = Line { command: "#global".into(), marks: later, attached: false };
        out.push('\n');
        block_line(&mut out, &line, &bars, 0);
    }
    for p in &piece.parts {
        out.push('\n');
        part(&mut out, piece, p, &bars);
    }
    out
}

/// Whether a command for the start of the music can only stand in `#global`.
fn in_global(s: &str) -> bool {
    !["#key", "#meter", "#tempo", "#partial", "#bar-length"].iter().any(|c| s.starts_with(c))
}

/// Write a line of spacers as a block of its own.
fn block_line(out: &mut String, line: &Line, bars: &[Placed], indent: usize) {
    let texts = spacers(line, bars);
    let pad = " ".repeat(indent);
    let _ = writeln!(out, "{pad}{}[", line.command);
    wrap(out, &texts, indent + 2);
    let _ = writeln!(out, "{pad}]");
}

/// Text for consecutive bars, and how many of them it holds.
struct Chunk {
    text: String,
    bars: usize,
}

/// Bars on lines, a few to each.
fn wrap(out: &mut String, bars: &[Chunk], indent: usize) {
    let pad = " ".repeat(indent);
    let (mut line, mut n) = (String::new(), 0);
    for b in bars {
        if n > 0 && (n + b.bars > BARS && n > 0 || line.len() + b.text.len() + 1 > WIDTH) {
            let _ = writeln!(out, "{pad}{line}");
            line.clear();
            n = 0;
        }
        if n > 0 {
            line.push(' ');
        }
        line.push_str(&b.text);
        n += b.bars.min(BARS);
    }
    if n > 0 {
        let _ = writeln!(out, "{pad}{line}");
    }
}

/// The spacers of a line up to its last mark, a chunk for each bar or run of
/// empty bars.
fn spacers(line: &Line, bars: &[Placed]) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = vec![];
    let mut empty = 0;
    let Some(last) = line.marks.last().map(|m| m.0) else { return out };
    let flush = |out: &mut Vec<Chunk>, empty: &mut usize| {
        if *empty > 0 {
            let text = if *empty == 1 { "S |".into() } else { format!("S*{empty} |") };
            out.push(Chunk { text, bars: *empty });
            *empty = 0;
        }
    };
    let mut marks = line.marks.iter().peekable();
    for b in bars.iter().take_while(|b| b.start <= last) {
        let end = b.start + b.len;
        let mut here: Vec<(Frac, Vec<&str>)> = vec![];
        while let Some((t, m)) = marks.next_if(|m| m.0 < end) {
            let t = *t - b.start;
            match here.last_mut() {
                Some(h) if h.0 == t => h.1.push(m),
                _ => here.push((t, vec![m])),
            }
        }
        if here.is_empty() {
            empty += 1;
            continue;
        }
        flush(&mut out, &mut empty);
        let mut text = match &here[..] {
            [(t, m)] if t.is_zero() => spaced("S", m, line.attached),
            _ => fill(Frac::ZERO, b.len, &here, line.attached),
        };
        text.push_str(" |");
        out.push(Chunk { text, bars: 1 });
    }
    flush(&mut out, &mut empty);
    // Marks at the end of the music stand on their own.
    let rest: Vec<&str> = marks.map(|m| m.1.trim_start_matches(['-', '^', '_'])).collect();
    if !rest.is_empty() {
        out.push(Chunk { text: rest.join(" "), bars: 0 });
    }
    out
}

/// A spacer with its marks.
fn spaced(spacer: &str, marks: &[&str], attached: bool) -> String {
    if attached {
        with_marks(spacer.into(), marks.iter().map(|m| m.to_string()).collect())
    } else {
        format!("{}{spacer}", marks.iter().map(|m| format!("{m} ")).collect::<String>())
    }
}

/// Spacers from `from` to `to`, with marks at their times in the bar.
fn fill(from: Frac, to: Frac, marks: &[(Frac, Vec<&str>)], attached: bool) -> String {
    let mut out: Vec<String> = vec![];
    let mut at = from;
    let whole = |f: Frac| f.d.count_ones() == 1 && f.d <= 128;
    let mut k = 0;
    while at < to {
        let here = marks.get(k).filter(|m| m.0 == at).map(|m| &m.1[..]).unwrap_or(&[]);
        k += usize::from(!here.is_empty());
        let mut until = marks.get(k).map_or(to, |m| m.0.min(to));
        if !whole(until) {
            // A mark inside a tuplet: divide the shortest beat round it.
            let cell = [4, 2, 8, 16, 1].iter().map(|d| Frac::new(1, *d)).find_map(|unit| {
                let start = Frac::int(until.floor_div(unit)) * unit;
                let end = start + unit;
                let inside: Vec<_> = marks[k..].iter().take_while(|m| m.0 < end).collect();
                let num = inside.iter().fold(1, |n, m| lcm(n, odd(((m.0 - start) / unit).d)));
                (start >= at && end <= to && num > 1 && num <= 15).then_some((start, unit, num, inside.len()))
            });
            let Some((start, unit, num, inside)) = cell else {
                // Nowhere to put it: with what stands here.
                let late: Vec<&str> = here.iter().copied().chain(marks[k].1.iter().copied()).collect();
                let rest: Vec<(Frac, Vec<&str>)> = std::iter::once((at, late)).chain(marks[k + 1..].iter().cloned()).collect();
                out.push(fill(at, to, &rest, attached));
                return out.join(" ");
            };
            if start == at {
                let den = 1i64 << (63 - num.leading_zeros() as i64);
                let ratio = Frac::new(num, den);
                let scale = |t: Frac| (t - at) * ratio;
                let first = (!here.is_empty()).then(|| (Frac::ZERO, here.to_vec()));
                let inner: Vec<(Frac, Vec<&str>)> = first.into_iter().chain(marks[k..k + inside].iter().map(|m| (scale(m.0), m.1.clone()))).collect();
                let name = if usual(num, den) { num.to_string() } else { format!("{num}:{den}") };
                out.push(format!("#tuplet({name})[{}]", fill(Frac::ZERO, unit * ratio, &inner, attached)));
                k += inside;
                at = at + unit;
                continue;
            }
            until = start;
        }
        let parts = decompose(until - at);
        for (i, (log, dots, _)) in parts.iter().enumerate() {
            let v = value(Duration { log: *log, dots: *dots });
            out.push(if i == 0 { spaced(&v, here, attached) } else { v });
        }
        at = until;
    }
    out.join(" ")
}

/// Whether a tuplet of `num` notes is in the time of `den` unless it says
/// otherwise.
fn usual(num: i64, den: i64) -> bool {
    matches!((num, den), (3, 2) | (5, 4) | (6, 4) | (7, 4))
}

fn lcm(a: i64, b: i64) -> i64 {
    a * Frac::new(b, a).n
}

/// `n` without its factors of two.
fn odd(n: i64) -> i64 {
    n >> n.trailing_zeros()
}

/// What a voice's next note is written against.
#[derive(Clone, Copy)]
struct Hand {
    prev: Pitch,
    /// When the staff starts, or changes to an instrument that is read afresh,
    /// until the first note after it. A `#clef` then places that note.
    begins: Option<Frac>,
    /// That clef.
    clef: Option<ClefKind>,
    /// The same, kept after the first note for the staff's other voices.
    opening: Option<ClefKind>,
    dur: Option<Duration>,
    instrument: Option<&'static Instrument>,
    staff: usize,
}

impl Hand {
    /// What the next note is written against.
    fn near(&self) -> Pitch {
        match (self.begins, self.clef, self.instrument) {
            (Some(_), Some(clef), Some(inst)) => inst.reference_in(clef),
            _ => self.prev,
        }
    }
    fn played(&mut self, p: Pitch) {
        (self.prev, self.begins, self.clef) = (p, None, None);
    }
}

struct Writer<'a> {
    keys: &'a [(Frac, Key)],
    bars: &'a [Placed<'a>],
}

fn part(out: &mut String, piece: &Piece, p: &Part, bars: &[Placed]) {
    let inst = instruments::lookup(&p.instrument);
    let mut args = vec![p.label.clone()];
    args.extend(p.name.as_ref().map(|n| format!("name: {}", string(n))));
    args.extend(p.short.as_ref().map(|n| format!("short: {}", string(n))));
    if instruments::lookup(instruments::instrument_of_handle(&p.label)).map(|i| i.id) != inst.map(|i| i.id) {
        args.push(format!("instrument: {}", p.instrument));
    }
    let _ = writeln!(out, "#part({})[", args.join(", "));
    let own_keys: Vec<(Frac, String)> = p.keys.iter().flatten().map(|(t, k)| (*t, key(*k))).collect();
    let w = Writer { keys: p.keys.as_ref().unwrap_or(&piece.keys), bars };
    let several = p.staves.len() > 1;
    for (i, st) in p.staves.iter().enumerate() {
        for (_, l) in p.lines.iter().filter(|l| l.0 == i) {
            block_line(out, l, bars, 2);
        }
        let indent = if several { 4 } else { 2 };
        if several {
            let _ = writeln!(out, "  #staff[");
        }
        for l in &st.lines {
            block_line(out, l, bars, indent);
        }
        let hand = Hand { prev: inst.map_or(Pitch::new(6, 0, 4), |x| x.reference_pitch(i)), begins: Some(Frac::ZERO), clef: None, opening: None, dur: None, instrument: inst, staff: i };
        // A part's own keys are written in its first staff.
        w.staff(out, st, hand, if i == 0 { &own_keys } else { &[] }, indent);
        for v in &st.lyrics {
            w.verse(out, v, indent);
        }
        if several {
            let _ = writeln!(out, "  ]");
        }
    }
    for (_, l) in p.lines.iter().filter(|l| l.0 >= p.staves.len()) {
        block_line(out, l, bars, 2);
    }
    let _ = writeln!(out, "]");
}

impl Writer<'_> {
    fn key_at(&self, t: Frac) -> Key {
        self.keys.iter().rev().find(|k| k.0 <= t).map_or(Key::default(), |k| k.1)
    }

    fn staff(&self, out: &mut String, st: &Staff, mut hand: Hand, keys: &[(Frac, String)], indent: usize) {
        let none = vec![];
        let of = |v: usize, b: usize| -> &Vec<Item> { st.voices.get(v).and_then(|v| v.get(b)).unwrap_or(&none) };
        let shared = |b: usize| (1..st.voices.len()).any(|v| !of(v, b).is_empty());
        let mut b = 0;
        while b < self.bars.len() {
            let run = (b..self.bars.len()).take_while(|&i| shared(i) == shared(b)).count();
            if !shared(b) {
                let music: Vec<&Vec<Item>> = (b..b + run).map(|i| of(0, i)).collect();
                wrap(out, &self.voice(&music, b, &mut hand, keys, "R"), indent);
            } else {
                let pad = " ".repeat(indent);
                let _ = write!(out, "{pad}#voices");
                let mut from = hand;
                let playing = (0..st.voices.len()).filter(|&v| v == 0 || (b..b + run).any(|i| !of(v, i).is_empty()));
                for v in playing {
                    let mut own = Hand { dur: None, opening: None, ..from };
                    let music: Vec<&Vec<Item>> = (b..b + run).map(|i| of(v, i)).collect();
                    let _ = writeln!(out, "[");
                    let chunks = self.voice(&music, b, &mut own, if v == 0 { keys } else { &[] }, "S");
                    wrap(out, &chunks, indent + 2);
                    let _ = write!(out, "{pad}]");
                    // (A clef at the start of the staff is the other voices' too.)
                    if from.begins.is_some() {
                        from.clef = own.opening.or(from.clef);
                    }
                    if v == 0 {
                        hand = own;
                    }
                }
                out.push('\n');
                hand.dur = None;
            }
            b += run;
        }
    }

    /// The bars of a voice from the `first` of the piece on. `empty` is what
    /// a bar with nothing in it is.
    fn voice(&self, music: &[&Vec<Item>], first: usize, hand: &mut Hand, keys: &[(Frac, String)], empty: &str) -> Vec<Chunk> {
        let mut out: Vec<Chunk> = vec![];
        let mut resting: Option<(&str, usize)> = None;
        let flush = |out: &mut Vec<Chunk>, resting: &mut Option<(&str, usize)>, line: &str| {
            if let Some((r, n)) = resting.take() {
                let text = if n == 1 { format!("{r} {line}") } else { format!("{r}*{n} {line}") };
                out.push(Chunk { text, bars: n });
            }
        };
        for (i, items) in music.iter().enumerate() {
            let bar = &self.bars[first + i];
            let end = bar.start + bar.len;
            let line = bar.bar.barline.0;
            let mut own = keys.iter().filter(|k| k.0 >= bar.start && k.0 < end).peekable();
            let plain = match &items[..] {
                [] => Some(empty),
                [Item::Event(e)] if e.marks.is_empty() && e.what == What::BarRest => Some("R"),
                _ => None,
            };
            if let (Some(r), None) = (plain, own.peek()) {
                if resting.is_some_and(|x| x.0 != r) {
                    flush(&mut out, &mut resting, "|");
                }
                resting = Some((r, resting.map_or(1, |x| x.1 + 1)));
                if line != "|" {
                    flush(&mut out, &mut resting, line);
                }
                // The value before a run of rests is far away.
                hand.dur = None;
                continue;
            }
            flush(&mut out, &mut resting, "|");
            hand.dur = None;
            let mut words = vec![];
            let mut at = bar.start;
            let mut put_keys = |words: &mut Vec<String>, at: Frac| {
                while let Some(k) = own.next_if(|k| k.0 <= at) {
                    words.push(k.1.clone());
                }
            };
            put_keys(&mut words, at);
            if let Some(r) = plain {
                words.push(r.into());
            }
            for item in items.iter().filter(|_| plain.is_none()) {
                put_keys(&mut words, at);
                self.item(&mut words, item, &mut at, Frac::int(1), hand);
            }
            words.push(line.into());
            out.push(Chunk { text: words.join(" "), bars: 1 });
        }
        flush(&mut out, &mut resting, "|");
        out
    }

    /// Write an item that starts at `at`. `scale` is how long a note value
    /// lasts inside the tuplets round it.
    fn item(&self, words: &mut Vec<String>, item: &Item, at: &mut Frac, scale: Frac, hand: &mut Hand) {
        match item {
            Item::Event(e) => {
                words.push(self.event(e, *at, hand));
                if e.what != What::BarRest {
                    *at = *at + length(e.dur) * scale;
                }
            }
            Item::Tuplet { num, den, unit, options, items } => {
                let mut args = vec![if usual(*num as i64, *den as i64) { num.to_string() } else { format!("{num}:{den}") }];
                args.extend(unit.map(|u| format!("unit: {}", value(u))));
                args.extend(options.iter().cloned());
                let mut inner = vec![];
                for i in items {
                    self.item(&mut inner, i, at, scale * Frac::new(*den as i64, *num as i64), hand);
                }
                words.push(format!("#tuplet({})[{}]", args.join(", "), inner.join(" ")));
            }
            Item::Grace { slash, notes } => {
                let mut own = Hand { dur: None, ..*hand };
                let inner: Vec<String> = notes.iter().map(|n| self.event(n, *at, &mut own)).collect();
                // Its values are its own; the octave goes on from it.
                (hand.prev, hand.begins, hand.clef) = (own.prev, own.begins, own.clef);
                words.push(format!("{}[{}]", if *slash { "#acciaccatura" } else { "#grace" }, inner.join(" ")));
            }
            Item::Command(c) => {
                let clef = c.strip_prefix("#clef(").and_then(|c| ClefKind::parse(c.strip_suffix(')')?)).filter(|c| c.is_pitched());
                if clef.is_some() && hand.begins == Some(*at) {
                    (hand.clef, hand.opening) = (clef, clef);
                }
                words.push(c.clone())
            }
            Item::Change { instrument, options } => {
                let new = instruments::lookup(instrument);
                if let (Some(old), Some(new)) = (hand.instrument, new) {
                    if reads_afresh(old, new) {
                        (hand.prev, hand.begins, hand.clef, hand.opening) = (new.reference_pitch(hand.staff), Some(*at), None, None);
                    }
                }
                hand.instrument = new.or(hand.instrument);
                words.push(format!("#instrument-change({instrument}{options})"));
            }
        }
    }

    fn event(&self, e: &Event, at: Frac, hand: &mut Hand) -> String {
        let mut marks = e.marks.clone();
        let mut head = None;
        let mut text = match &e.what {
            What::BarRest => "R".into(),
            What::Rest => "r".into(),
            What::Spacer => "s".into(),
            What::Slash => "/".into(),
            What::Notes(tones) => {
                let key = self.key_at(at);
                let tied = tones.iter().all(|t| t.tie);
                if tied && !tones.is_empty() {
                    marks.push("~".into());
                }
                let mut prev = hand.near();
                let one = tones.len() == 1;
                let mut names = vec![];
                for (i, t) in tones.iter().enumerate() {
                    let mut name = name(t, key, &mut prev);
                    if i == 0 {
                        hand.played(prev);
                    }
                    if let Some(s) = t.string {
                        let _ = write!(name, "v{s}");
                    }
                    if one {
                        marks.extend(t.fingering.iter().cloned());
                        head = t.head.clone();
                    } else {
                        t.fingering.iter().for_each(|f| name.push_str(f));
                        if let Some(h) = &t.head {
                            name = format!("#notehead({h})[{name}]");
                        }
                        if t.tie && !tied {
                            name.push('~');
                        }
                    }
                    names.push(name);
                }
                if one {
                    names.remove(0)
                } else {
                    format!("<{}>", names.join(" "))
                }
            }
        };
        if e.what != What::BarRest && hand.dur != Some(e.dur) {
            // The string of a note goes after its value: `c4v3`.
            match text.rfind('v').filter(|_| !text.ends_with('>') && matches!(&e.what, What::Notes(t) if t[0].string.is_some())) {
                Some(i) => text.insert_str(i, &value(e.dur)),
                None => text.push_str(&value(e.dur)),
            }
            hand.dur = Some(e.dur);
        }
        let text = with_marks(text, marks);
        match head {
            Some(h) => format!("#notehead({h})[{text}]"),
            None => text,
        }
    }

    fn verse(&self, out: &mut String, v: &Verse, indent: usize) {
        let pad = " ".repeat(indent);
        let label = v.label.as_ref().map(|l| format!("(verse: {})", string(l))).unwrap_or_default();
        let _ = writeln!(out, "{pad}#lyrics{label}[");
        let last = v.bars.iter().rposition(|b| !b.is_empty()).map_or(0, |i| i + 1);
        let bars: Vec<Chunk> = v.bars[..last].iter().map(|b| Chunk { text: b.iter().map(|w| format!("{w} ")).collect::<String>() + "|", bars: 1 }).collect();
        wrap(out, &bars, indent + 2);
        let _ = writeln!(out, "{pad}]");
    }
}

/// A note's name against the note before it.
fn name(t: &Tone, key: Key, prev: &mut Pitch) -> String {
    if let Some(d) = &t.drum {
        return d.clone();
    }
    let mut out = String::from(crate::pitch::STEP_NAMES[t.pitch.step as usize].to_ascii_lowercase());
    if t.pitch.alter != key.alter_for(t.pitch.step) {
        out.push_str(&spell_alter(t.pitch.alter));
    }
    let away = t.pitch.diatonic() - prev.diatonic();
    // The nearest of its name is at most a fourth away.
    let octaves = (away + 3).div_euclid(7);
    match t.sign {
        Sign::Auto => {}
        Sign::Forced => out.push('!'),
        Sign::Cautionary => out.push('?'),
    }
    out.push_str(&if octaves > 0 { "'" } else { "," }.repeat(octaves.unsigned_abs() as usize));
    *prev = t.pitch;
    out
}

/// Marks in the order they are read back: articulations, fingerings, texts,
/// dynamics, ties, slurs, beams, then the commands that stand apart.
fn with_marks(mut text: String, mut marks: Vec<String>) -> String {
    let class = |m: &str| match m.chars().next() {
        Some('*') => 0,
        Some('>') if m.len() == 1 => 0,
        Some('_' | '^') if m.len() == 1 => 0,
        Some('-' | '^' | '_' | '+') if m[1..].starts_with(|c: char| c.is_ascii_digit() || c == 't') => 1,
        Some('+') => 1,
        Some('-') if matches!(m, "-u" | "-d" | "-R" | "-L") => 1,
        Some('^' | '_') => 2,
        Some('-') if m[1..].starts_with(['"', '#']) => 2,
        Some('-') if m.starts_with("-!") => 3,
        Some('-') if m.starts_with(['<', '>']) || m[1..].starts_with(['<', '>']) => 5,
        Some('-') => 4,
        Some('~') => 6,
        Some(')') => 7,
        Some('(') => 8,
        Some(']') => 9,
        Some('[') => 10,
        _ => 11,
    };
    marks.sort_by_key(|m| class(m));
    // Text in brackets attaches only as the last of the marks that do; else
    // it stands apart.
    let attached = marks.iter().filter(|m| class(m) != 11).count();
    for m in marks.iter_mut().take(attached.saturating_sub(1)) {
        for (mark, place) in [("^#", "(placement: above)"), ("_#", "(placement: below)"), ("-#", "")] {
            if let Some((name, body)) = m.strip_prefix(mark).and_then(|r| r.split_once('[')) {
                *m = format!("#{name}{place}[{body}");
                break;
            }
        }
    }
    // A name goes on over a `-` that touches it, so a named hairpin before
    // other marks is written as a command.
    let hairpin = |m: &str| matches!(class(m), 3..=5);
    for i in 1..marks.len() {
        if marks[i - 1].contains('@') && marks[i - 1].starts_with('-') && hairpin(&marks[i]) {
            marks[i - 1].replace_range(..1, "#");
        }
    }
    marks.sort_by_key(|m| class(m));
    for m in &marks {
        if class(m) == 11 {
            text.push(' ');
        }
        text.push_str(m);
    }
    text
}

#[cfg(test)]
mod tests;
