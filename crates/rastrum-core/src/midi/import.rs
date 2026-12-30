//! MIDI import: a Standard MIDI File as Rastrum source a person can edit.
//!
//! A MIDI file says which keys were struck, when and how hard. Everything
//! else about the notation is worked out here:
//!
//! - this module: the players and their instruments, bars, keys, tempos,
//!   dynamics and lyrics;
//! - `rhythm`: the times of notes, rounded to note values and tuplets, and
//!   written with the ties and rests that show the beats;
//! - `voices`: the hands of a keyboard player, and the voices of a staff;
//! - `spelling`: the names of notes, and the key if the file gives none.
//!
//! [`crate::write`] then writes the source.

mod rhythm;
mod spelling;
mod voices;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::file::{read, Contents, Event, PERCUSSION};
use crate::ast::TimeSpec;
use crate::instruments::{self, Family, Instrument, INSTRUMENTS};
use crate::model::TimeSig;
use crate::musicxml::sounds;
use crate::pitch::Frac;
use crate::write::{self, Barline, Imported, Line, Part, Piece, Staff, Tone, Verse};
use rhythm::{Grid, Timing};
use voices::Chord;

/// More bars than any piece has: a file that asks for more is broken.
const MOST_BARS: usize = 20_000;

/// A note of the file. Times are in quarter notes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Struck {
    start: f64,
    end: f64,
    key: u8,
    velocity: u8,
}

/// A note at the times it is written with, in whole notes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Timed {
    start: Frac,
    end: Frac,
    key: u8,
    velocity: u8,
}

/// Notes of one track that belong to one player.
struct Source {
    track: usize,
    port: u8,
    channel: u8,
    name: String,
    /// The program of its first note, from 0; `None` if the file gives none.
    program: Option<u8>,
    notes: Vec<Struck>,
    /// Later programs, by time in quarters.
    changes: Vec<(f64, u8)>,
    lyrics: Vec<(f64, String)>,
}

impl Source {
    fn drums(&self) -> bool {
        self.channel == PERCUSSION
    }
}

/// A bar of the piece.
#[derive(Clone, Debug)]
struct Bar {
    start: Frac,
    len: Frac,
    time: TimeSig,
}

/// Read a MIDI file as Rastrum source.
pub fn import(bytes: &[u8]) -> Result<Imported, String> {
    let mut file = read(bytes)?;
    if file.format == 2 {
        one_after_another(&mut file);
    }
    let sources = sources(&file);
    let Some(end) = sources.iter().flat_map(|s| &s.notes).map(|n| n.end).reduce(f64::max) else {
        return Err("the MIDI file has no notes".into());
    };
    let mut notes: Vec<String> = vec![];
    let global = |f: &dyn Fn(&Event) -> bool| -> Vec<(Frac, Event)> {
        let mut out: Vec<(u64, Event)> = file.tracks.iter().flatten().filter(|e| f(&e.1)).cloned().collect();
        out.sort_by_key(|e| e.0);
        out.dedup();
        out.into_iter().map(|(t, e)| (Frac::new(t as i64, file.ticks as i64 * 4), e)).collect()
    };

    let meters: Vec<(Frac, u32, u32)> = global(&|e| matches!(e, Event::Meter(..))).into_iter().filter_map(|(t, e)| if let Event::Meter(n, d) = e { Some((t, n, d)) } else { None }).collect();
    let bars = bars(&meters, end)?;
    let pickup = pickup(&bars);

    // The key signatures of the first track that has some: another may give
    // those of a transposing instrument.
    let keyed = file.tracks.iter().find(|t| t.iter().any(|e| matches!(e.1, Event::Key { .. })));
    let mut keys: Vec<(Frac, crate::pitch::Key)> = vec![];
    for (t, e) in keyed.into_iter().flatten() {
        if let Event::Key { fifths, minor } = e {
            let t = nearest(Frac::new(*t as i64, file.ticks as i64 * 4), 16);
            let key = spelling::key(*fifths as i32, *minor);
            keys.retain(|k| k.0 != t);
            if keys.last().is_none_or(|k| k.1 != key) {
                keys.push((t, key));
            }
        }
    }
    // The lowest of the first notes, and of the last.
    let sung = || sources.iter().filter(|s| !s.drums()).flat_map(|s| &s.notes);
    let first = sung().min_by(|a, b| a.start.total_cmp(&b.start).then(a.key.cmp(&b.key))).map_or(0, |n| n.key);
    let last = sung().max_by(|a, b| a.start.total_cmp(&b.start).then(b.key.cmp(&a.key))).map_or(0, |n| n.key);
    let outer = (first, last);
    let mut guess = keys.is_empty();
    if let [(_, only)] = keys[..] {
        // Programs that ask for no key write C major. It is not the key where
        // another has far fewer accidentals.
        let pitched = || sources.iter().filter(|s| !s.drums()).flat_map(|s| &s.notes).map(|n| (n.key, n.end - n.start));
        if only == spelling::key(0, false) {
            if let Some(likely) = spelling::likely_key(pitched(), outer) {
                let (c, k) = (spelling::accidentals(only, pitched()), spelling::accidentals(likely, pitched()));
                guess = c > 0.08 && k < 0.5 * c;
            }
        }
        if guess {
            keys.clear();
        }
    }
    if guess {
        let pitched = sources.iter().filter(|s| !s.drums()).flat_map(|s| &s.notes);
        if let Some(key) = spelling::likely_key(pitched.map(|n| (n.key, n.end - n.start)), outer) {
            let why = if keyed.is_some() { "The file says C major, which programs write by themselves, but its notes do not fit" } else { "The file has no key signature" };
            notes.push(format!("{why}. {} was worked out from the notes.", spelling::name(key)));
            keys.push((Frac::ZERO, key));
        }
    }

    let played = sources.iter().any(|s| rhythm::timing(&s.notes) == Timing::Played);
    if played {
        notes.push("The notes were played rather than written, so their rhythms were rounded to the nearest note values.".into());
    }

    let mut marks: Vec<(Frac, String)> = vec![];
    let tempos = global(&|e| matches!(e, Event::Tempo(_))).into_iter().filter_map(|(t, e)| if let Event::Tempo(m) = e { Some((t, 60e6 / m.max(1) as f64)) } else { None }).collect::<Vec<_>>();
    if tempo_marks(&tempos, &bars, &mut marks) {
        notes.push("Small or passing changes of tempo, such as ritardandos and fermatas, were left out.".into());
    }
    // Some files have a marker for every chord or beat.
    let markers = global(&|e| matches!(e, Event::Text { kind: 6, .. }));
    let sections = markers.len() <= 2 + bars.len() / 4;
    if !sections {
        notes.push("The file has too many markers to be rehearsal marks, so they were left out.".into());
    }
    for (t, e) in markers.into_iter().filter(|_| sections) {
        let Event::Text { text, .. } = e else { continue };
        let at = bars.iter().map(|b| b.start).min_by(|a, b| distance(*a, t).cmp(&distance(*b, t))).unwrap_or_default();
        if !text.trim().is_empty() {
            marks.push((at, format!("#mark[{}]", write::markup(text.trim()))));
        }
    }

    let mut parts = vec![];
    let mut labels: HashMap<&'static str, usize> = HashMap::new();
    let players = players(sources);
    let instruments: Vec<&'static Instrument> = players.iter().map(|p| instrument(p)).collect();
    let mut left_out: BTreeSet<u8> = BTreeSet::new();
    for (p, inst) in players.iter().zip(&instruments) {
        let several = instruments.iter().filter(|i| i.id == inst.id).count() > 1;
        let n = labels.entry(inst.id).or_default();
        *n += 1;
        let label = if several { format!("{}{n}", inst.id) } else { inst.id.to_string() };
        let mut part = player(p, inst, &bars, &keys, &mut left_out, &mut notes);
        part.label = label;
        part.name = printed_name(&p[0].name, inst);
        parts.push(part);
    }
    if !left_out.is_empty() {
        let list = left_out.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
        notes.push(format!("Some percussion has no name on a drum staff and was left out: General MIDI {} {list}.", if left_out.len() == 1 { "key" } else { "keys" }));
    }

    let mut info = vec![];
    if let Some(t) = title(&file) {
        info.push(("title".to_string(), t));
    }
    if let Some((_, Event::Text { text, .. })) = file.tracks.iter().flatten().find(|e| matches!(&e.1, Event::Text { kind: 2, text } if !text.trim().is_empty())) {
        info.push(("copyright".into(), text.trim().to_string()));
    }
    marks.sort_by_key(|m| m.0);
    let written = written_bars(&bars, pickup);
    let source = write::source(&Piece { info, setup: vec!["#set page(paper: \"a4\")".into()], bars: written, keys, marks, parts, ..Piece::default() });
    Ok(Imported { source, notes })
}

fn distance(a: Frac, b: Frac) -> Frac {
    if a < b { b - a } else { a - b }
}

/// The nearest multiple of a `1/d` note.
fn nearest(t: Frac, d: i64) -> Frac {
    Frac::new((t * Frac::int(d) + Frac::new(1, 2)).floor_div(Frac::int(1)), d)
}

fn quarters(t: Frac) -> f64 {
    t.f64() * 4.0
}

/// Put the tracks of a file of separate pieces one after another.
fn one_after_another(file: &mut Contents) {
    let mut start = 0;
    for t in &mut file.tracks {
        let end = t.last().map_or(0, |e| e.0);
        t.iter_mut().for_each(|e| e.0 += start);
        start += end;
    }
}

/// The name of the first track, if it is one for the whole piece.
fn title(file: &Contents) -> Option<String> {
    let first = file.tracks.first()?;
    if file.tracks.len() < 2 || first.iter().any(|e| matches!(e.1, Event::On { .. })) {
        return None;
    }
    let name = first.iter().find_map(|e| if let Event::Text { kind: 3, text } = &e.1 { Some(text.trim()) } else { None })?;
    let plain = ["tempo", "tempo track", "conductor", "master", "master track", "meta", "midi", "untitled", "control track", "new song", "untitled score"];
    (!name.is_empty() && !plain.contains(&name.to_lowercase().as_str()) && !generic(name)).then(|| name.to_string())
}

/// A name that programs give tracks by themselves: `Track 1`, `MIDI 02`.
fn generic(name: &str) -> bool {
    let word: String = name.to_lowercase().chars().filter(|c| c.is_alphabetic()).collect();
    matches!(word.as_str(), "" | "track" | "staff" | "midi" | "miditrack" | "instrument" | "inst" | "part" | "channel" | "ch" | "midiout" | "midich" | "midichannel" | "sequence" | "seq" | "untitled" | "voice" | "acousticgrandpiano" | "new")
}

// ── the notes of each player ─────────────────────────────────────────────

/// The notes of each track, one source for each sound in it.
fn sources(file: &Contents) -> Vec<Source> {
    let q = |t: u64| t as f64 / file.ticks as f64;
    // Programs hold for a channel, whichever track sets them.
    let mut programs: HashMap<(u8, u8), Vec<(u64, u8)>> = HashMap::new();
    for t in &file.tracks {
        let mut port = 0;
        for (at, e) in t {
            match e {
                Event::Port(p) => port = *p,
                Event::Program { channel, program } => programs.entry((port, *channel)).or_default().push((*at, *program)),
                _ => {}
            }
        }
    }
    programs.values_mut().for_each(|p| p.sort_by_key(|p| p.0));

    let mut out: Vec<Source> = vec![];
    for (ti, t) in file.tracks.iter().enumerate() {
        let mut port = 0;
        let mut name = String::new();
        let mut lyrics: Vec<(f64, String)> = vec![];
        let mut sounding: HashMap<(u8, u8), Vec<(u64, u8)>> = HashMap::new();
        let mut struck: BTreeMap<u8, Vec<Struck>> = BTreeMap::new();
        let end = t.last().map_or(0, |e| e.0);
        let mut stop = |channel: u8, key: u8, at: u64, sounding: &mut HashMap<(u8, u8), Vec<(u64, u8)>>| {
            let Some(on) = sounding.get_mut(&(channel, key)).filter(|v| !v.is_empty()).map(|v| v.remove(0)) else { return };
            if at > on.0 {
                struck.entry(channel).or_default().push(Struck { start: q(on.0), end: q(at), key, velocity: on.1 });
            }
        };
        for (at, e) in t {
            match e {
                Event::Port(p) => port = *p,
                Event::Text { kind: 3, text } if name.is_empty() => name = text.trim().to_string(),
                Event::Text { kind: 5, text } => lyrics.push((q(*at), text.clone())),
                Event::On { channel, key, velocity } => sounding.entry((*channel, *key)).or_default().push((*at, *velocity)),
                Event::Off { channel, key } => stop(*channel, *key, *at, &mut sounding),
                _ => {}
            }
        }
        // Notes never let go sound to the end.
        let mut left: Vec<(u8, u8)> = sounding.iter().flat_map(|(k, v)| std::iter::repeat_n(*k, v.len())).collect();
        left.sort();
        for (channel, key) in left {
            stop(channel, key, end, &mut sounding);
        }
        let first = out.len();
        for (channel, mut notes) in struck {
            notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.key.cmp(&b.key)));
            let all: &[(u64, u8)] = programs.get(&(port, channel)).map_or(&[], |p| p);
            let start = notes[0].start;
            let program = all.iter().rev().find(|p| q(p.0) <= start + 1e-6).map(|p| p.1);
            let changes: Vec<(f64, u8)> = all.iter().filter(|p| q(p.0) > start + 1e-6 && q(p.0) < notes[notes.len() - 1].end).map(|p| (q(p.0), p.1)).collect();
            // A track that has a channel for each string of a guitar.
            let alike = out[first..].iter().position(|s| channel != PERCUSSION && !s.drums() && program.is_some() && s.program == program && s.changes.is_empty() && changes.is_empty());
            if let Some(i) = alike.map(|i| i + first).filter(|_| file.format != 0) {
                out[i].notes.extend(notes);
                out[i].notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.key.cmp(&b.key)));
            } else {
                out.push(Source { track: ti, port, channel, name: name.clone(), program, notes, changes, lyrics: vec![] });
            }
        }
        if lyrics.is_empty() {
            continue;
        }
        // Words go to the notes they are sung on, which may be in another
        // track.
        let sung = |s: &Source| {
            let hit = lyrics.iter().filter(|l| s.notes.iter().any(|n| (n.start - l.0).abs() < 0.05)).count();
            hit * 5 >= lyrics.len() * 4
        };
        if let Some(s) = out[first..].iter_mut().find(|s| !s.drums() && sung(s)) {
            s.lyrics = lyrics;
        } else if first == out.len() {
            out.push(Source { track: ti, port, channel: 0, name, program: None, notes: vec![], changes: vec![], lyrics });
        }
    }
    let words: Vec<Source> = { let (w, o) = out.into_iter().partition(|s| s.notes.is_empty()); out = o; w };
    for w in words {
        let hits = |s: &Source| w.lyrics.iter().filter(|l| s.notes.iter().any(|n| (n.start - l.0).abs() < 0.05)).count();
        let best = out.iter().enumerate().filter(|(_, s)| !s.drums() && s.lyrics.is_empty()).max_by_key(|(i, s)| (hits(s), usize::MAX - i)).map(|(i, _)| i);
        if let Some(i) = best.filter(|&i| hits(&out[i]) * 5 >= w.lyrics.len() * 4) {
            out[i].lyrics = w.lyrics;
        }
    }
    out
}

/// The sources of each player: one, or a track for each hand.
fn players(sources: Vec<Source>) -> Vec<Vec<Source>> {
    let mut out: Vec<Vec<Source>> = vec![];
    for s in sources {
        let hands = |p: &Vec<Source>| {
            let l = &p[p.len() - 1];
            let same = (l.port, l.channel, l.program) == (s.port, s.channel, s.program) && l.track + 1 == s.track && !s.drums();
            // Hands on channels of their own have the player's name.
            let mean = |s: &Source| s.notes.iter().map(|n| n.key as f64).sum::<f64>() / s.notes.len() as f64;
            let apart = l.channel != s.channel && l.track + 1 == s.track && !s.name.is_empty() && l.name == s.name && l.program == s.program && !s.drums() && mean(l) > mean(&s) + 7.0;
            // An unnamed or like-named track goes on with the one before.
            let named = |n: &str| n.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !matches!(*w, "" | "left" | "right" | "hand" | "lh" | "rh" | "l" | "r" | "upper" | "lower" | "treble" | "bass" | "1" | "2")).collect::<Vec<_>>().join(" ");
            (same || apart) && (named(&l.name) == named(&s.name) || s.name.is_empty()) && p.len() < instrument(p).clefs.len()
        };
        match out.last_mut().filter(|p| hands(p)) {
            Some(p) => p.push(s),
            None => out.push(vec![s]),
        }
    }
    out
}

// ── instruments ──────────────────────────────────────────────────────────

/// The instruments of General MIDI's programs, from 0. `strings`, `choir`
/// and `brass` are sections, whose instrument is chosen by its range.
const PROGRAMS: [&str; 128] = [
    "piano", "piano", "piano", "piano", "electric-piano", "electric-piano", "harpsichord", "keyboard",
    "celesta", "glockenspiel", "celesta", "vibraphone", "marimba", "xylophone", "tubular-bells", "santur",
    "drawbar-organ", "drawbar-organ", "drawbar-organ", "organ", "organ", "accordion", "harmonica", "bandoneon",
    "guitar", "guitar", "jazz-guitar", "electric-guitar", "electric-guitar", "electric-guitar", "electric-guitar", "electric-guitar",
    "double-bass", "bass-guitar", "bass-guitar", "bass-guitar", "bass-guitar", "bass-guitar", "bass-guitar", "bass-guitar",
    "violin", "viola", "cello", "double-bass", "strings", "strings", "harp", "timpani",
    "strings", "strings", "strings", "strings", "choir", "choir", "choir", "piano",
    "trumpet", "trombone", "tuba", "trumpet", "horn", "brass", "brass", "brass",
    "soprano-sax", "alto-sax", "tenor-sax", "baritone-sax", "oboe", "english-horn", "bassoon", "clarinet",
    "piccolo", "flute", "recorder", "pan-flute", "pan-flute", "shakuhachi", "tin-whistle", "recorder",
    "synth", "synth", "synth", "synth", "synth", "synth", "synth", "synth",
    "synth", "synth", "synth", "synth", "synth", "synth", "synth", "synth",
    "synth", "synth", "synth", "synth", "synth", "synth", "synth", "synth",
    "sitar", "banjo", "shamisen", "koto", "mbira", "bagpipes", "violin", "duduk",
    "glockenspiel", "synth", "steelpan", "synth", "synth", "synth", "synth", "synth",
    "synth", "synth", "synth", "synth", "synth", "synth", "synth", "synth",
];

/// The words of a track's name without what tells players of one instrument
/// apart: `Violin II` and `2nd Violins` are both violins.
fn instrument_words(name: &str) -> String {
    let words = name.to_lowercase().replace(['♭', '♯'], " ");
    let words = words.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !w.starts_with(|c: char| c.is_ascii_digit()) && !matches!(*w, "i" | "ii" | "iii" | "iv" | "v" | "solo" | "part"));
    words.map(|w| w.trim_end_matches(|c: char| c.is_ascii_digit())).collect::<Vec<_>>().join("-")
}

/// The instrument a track is named after.
fn named_instrument(name: &str) -> Option<&'static Instrument> {
    let words = instrument_words(name);
    if words.is_empty() {
        return None;
    }
    let find = |w: &str| instruments::lookup(w).or_else(|| INSTRUMENTS.iter().find(|i| instrument_words(i.name) == w));
    if let Some(i) = find(&words).or_else(|| find(words.trim_end_matches('s'))) {
        return Some(i);
    }
    // `Clarinet in B`, `Grand Piano`: the longest name among its words.
    let within = |w: &str| format!("-{words}-").contains(&format!("-{w}-")) || format!("-{words}-").contains(&format!("-{w}s-"));
    let ids = INSTRUMENTS.iter().filter(|i| i.family != Family::Sketch).flat_map(|i| std::iter::once(i.id).chain(i.aliases.iter().copied()).map(move |n| (n, i)));
    ids.filter(|(n, _)| n.len() > 3 && within(n)).max_by_key(|(n, _)| n.len()).map(|(_, i)| i)
}

fn instrument(p: &[Source]) -> &'static Instrument {
    let known = |id: &str| instruments::lookup(id).expect("a built-in instrument");
    if p[0].drums() {
        return known("drums");
    }
    let mut keys: Vec<u8> = p.iter().flat_map(|s| &s.notes).map(|n| n.key).collect();
    keys.sort();
    let middle = keys[keys.len() / 2];
    // The families of General MIDI are eight programs each; the strings and
    // ensembles are one here.
    let family = |p: u8| match p {
        40..=51 | 55 => 5,
        52..=54 => 6,
        _ => p / 8 + 7,
    };
    let named = named_instrument(&p[0].name).filter(|i| !i.percussion && i.family != Family::Sketch).filter(|i| match p[0].program {
        // Many files play everything on a piano.
        None | Some(0) => true,
        Some(p) => sounds::of(i).is_some_and(|s| family(s.program - 1) == family(p)),
    });
    if let Some(i) = named {
        return i;
    }
    let by_range = |ids: [(u8, &'static str); 4]| ids.iter().find(|(low, _)| middle >= *low).map_or(ids[3].1, |i| i.1);
    known(match PROGRAMS[p[0].program.unwrap_or(0) as usize & 127] {
        "strings" => by_range([(67, "violin"), (57, "viola"), (43, "cello"), (0, "double-bass")]),
        "choir" => by_range([(69, "soprano"), (62, "alto"), (55, "tenor"), (0, "bass")]),
        "brass" => by_range([(60, "trumpet"), (45, "trombone"), (0, "tuba"), (0, "tuba")]),
        id => id,
    })
}

/// The name to print for a player, if the instrument's own does not say it.
fn printed_name(name: &str, inst: &Instrument) -> Option<String> {
    let name = name.trim();
    let same = name.eq_ignore_ascii_case(inst.name) || name.eq_ignore_ascii_case(inst.id);
    (!name.is_empty() && !same && !generic(name)).then(|| name.to_string())
}

// ── bars ─────────────────────────────────────────────────────────────────

fn bars(meters: &[(Frac, u32, u32)], end: f64) -> Result<Vec<Bar>, String> {
    let mut out: Vec<Bar> = vec![];
    let mut start = Frac::ZERO;
    let mut time = TimeSig::new(4, 4);
    let mut next = meters.iter().peekable();
    while out.is_empty() || quarters(start) < end - 0.05 {
        while let Some((_, n, d)) = next.next_if(|m| m.0 <= start) {
            time = TimeSig::new(*n, *d);
        }
        let mut len = time.len();
        while let Some(&&(t, n, d)) = next.peek() {
            if t >= start + len {
                break;
            }
            if (n, d) != (time.num, time.den) {
                // Barlines are written on 64th notes at the closest.
                let cut = nearest(t - start, 64);
                if cut > Frac::ZERO {
                    len = cut;
                    // What is cut off cannot be told from where it is.
                    if cut != t - start {
                        return Err("the MIDI file changes its meter between beats, so its bars cannot be told".into());
                    }
                }
                break;
            }
            next.next();
        }
        out.push(Bar { start, len, time: time.clone() });
        start = start + len;
        if out.len() > MOST_BARS {
            return Err(format!("the MIDI file lasts more than {MOST_BARS} bars"));
        }
    }
    Ok(out)
}

/// Whether the first bar is a pickup: programs give it a meter of its own.
fn pickup(bars: &[Bar]) -> bool {
    matches!(bars, [a, b, ..] if a.time != b.time && a.len < b.len && a.len == a.time.len() && (a.time.den >= b.time.den || a.time.num == 1))
}

fn written_bars(bars: &[Bar], pickup: bool) -> Vec<write::Bar> {
    let mut now: Option<&TimeSig> = None;
    let last = bars.len() - 1;
    bars.iter()
        .enumerate()
        .map(|(i, b)| {
            let first = pickup && i == 0;
            let sig = if first { &bars[1].time } else { &b.time };
            let time = (now != Some(sig)).then(|| TimeSpec::Fraction(sig.num, sig.den));
            now = Some(sig);
            write::Bar { time, len: (b.len != sig.len()).then_some(b.len), pickup: first, barline: if i == last { Barline("|.") } else { Barline::default() } }
        })
        .collect()
}

// ── marks ────────────────────────────────────────────────────────────────

/// The tempos as marks, but for those that hold for less than a bar. Returns
/// whether any were left out.
fn tempo_marks(tempos: &[(Frac, f64)], bars: &[Bar], marks: &mut Vec<(Frac, String)>) -> bool {
    let bar_at = |t: Frac| &bars[bars.partition_point(|b| b.start <= t).saturating_sub(1)];
    let mut written: Option<f64> = None;
    let mut left_out = false;
    // Where the tempo changes all the time it was shaped by hand, and only
    // its large changes are marks.
    let shaped = tempos.len() > 3 + bars.len() / 8;
    for (i, &(t, q)) in tempos.iter().enumerate() {
        let until = tempos.get(i + 1).map_or(bars[bars.len() - 1].start + bars[bars.len() - 1].len, |n| n.0);
        let bar = bar_at(t);
        if written.is_some_and(|w| (w - q).abs() < 0.5) {
            continue;
        }
        if shaped && written.is_some_and(|w| (w / q).max(q / w) < 1.2) {
            left_out = true;
            continue;
        }
        if t.is_zero() && until.is_zero() || written.is_some() && until - t < bar.len {
            left_out = true;
            continue;
        }
        written = Some(q);
        // The beat of the meter: a dotted quarter in 6/8, a half in 2/2.
        let sig = &bar.time;
        let (beat, quarters) = match (sig.num, sig.den) {
            (n, 8) if n % 3 == 0 && n > 3 => ("4.", 1.5),
            (n, 16) if n % 3 == 0 && n > 3 => ("8.", 0.75),
            (_, 2) => ("2", 2.0),
            _ => ("4", 1.0),
        };
        let at = nearest(t, 16);
        marks.push((at, format!("#tempo({beat}={})", (q / quarters).round().max(1.0))));
    }
    left_out
}

/// Dynamics, if the velocities are those that notation programs give them.
/// Loudness as it was played says too little about what would be written.
fn dynamics(notes: &[Timed]) -> Vec<(Frac, &'static str)> {
    const LEVELS: [(u8, &str); 8] = [(16, "ppp"), (33, "pp"), (49, "p"), (64, "mp"), (80, "mf"), (96, "f"), (112, "ff"), (126, "fff")];
    let mut struck: BTreeMap<(i64, i64), (Frac, u8)> = BTreeMap::new();
    for n in notes {
        let s = struck.entry((n.start.n, n.start.d)).or_insert((n.start, n.velocity));
        s.1 = s.1.max(n.velocity);
    }
    let mut struck: Vec<(Frac, u8)> = struck.into_values().collect();
    struck.sort_by_key(|s| s.0);
    let level = |v: u8| LEVELS.iter().find(|l| l.0.abs_diff(v) <= 1).map(|l| l.1);
    let known = struck.iter().filter(|s| level(s.1).is_some()).count();
    let mut out: Vec<(Frac, &str)> = vec![];
    for (t, v) in &struck {
        if let Some(l) = level(*v).filter(|l| out.last().is_none_or(|o| o.1 != *l)) {
            out.push((*t, l));
        }
    }
    let bars = struck.last().map_or(0.0, |s| s.0.f64());
    let steady = known * 10 >= struck.len() * 9 && out.len() > 1 && out.len() as f64 <= bars + 2.0;
    if steady { out } else { vec![] }
}

/// A verse under the notes that start at `onsets`.
fn verse(lyrics: &[(f64, String)], onsets: &[Frac], bars: &[Bar]) -> Option<Verse> {
    let clean = |t: &str| t.trim_start_matches(['/', '\\', '@']).replace(['\n', '\r'], " ");
    // Either words end in a space, or the syllables before their ends in a
    // hyphen.
    let spaced = lyrics.iter().any(|l| l.1.ends_with(' ')) && !lyrics.iter().any(|l| l.1.trim_end().ends_with('-'));
    let mut words: Vec<Vec<String>> = vec![vec![]; bars.len()];
    let mut used = 0;
    for t in onsets {
        let bar = bars.partition_point(|b| b.start <= *t).saturating_sub(1);
        let here = lyrics.iter().enumerate().find(|(_, l)| (l.0 - quarters(*t)).abs() < 0.13 && !l.1.trim().is_empty());
        words[bar].push(match here {
            Some((i, (_, text))) => {
                used += 1;
                let text = clean(text);
                let goes_on = if spaced { !text.ends_with(' ') && lyrics.get(i + 1).is_some_and(|n| !n.1.starts_with([' ', '/', '\\'])) } else { text.trim_end().ends_with('-') };
                write::syllable(text.trim().trim_end_matches('-'), goes_on)
            }
            None => "_".into(),
        });
    }
    (used > 0).then(|| Verse { label: None, bars: words })
}

// ── a player's music ─────────────────────────────────────────────────────

/// The name of a General MIDI drum on a drum staff.
fn drum(key: u8) -> Option<&'static str> {
    Some(match key {
        35 | 36 => "bd",
        38 | 40 => "sn",
        37 => "ss",
        42 => "hh",
        46 => "hho",
        44 => "hhp",
        51 | 59 => "ride",
        53 => "rb",
        49 | 57 => "cr",
        55 => "spl",
        52 => "ch",
        48 | 50 => "tomh",
        45 | 47 => "tomm",
        43 => "ft",
        41 => "ftl",
        56 => "cb",
        54 => "tamb",
        39 => "cl",
        76 | 77 => "ws",
        _ => return None,
    })
}

fn player(p: &[Source], inst: &'static Instrument, bars: &[Bar], keys: &[(Frac, crate::pitch::Key)], left_out: &mut BTreeSet<u8>, notes: &mut Vec<String>) -> Part {
    let drums = p[0].drums();
    let mut played = false;
    let mut staves: Vec<Vec<Timed>> = p.iter().map(|s| {
        let kept: Vec<Struck> = s.notes.iter().filter(|n| {
            let there = !drums || drum(n.key).is_some();
            if !there {
                left_out.insert(n.key);
            }
            there
        }).copied().collect();
        let timing = rhythm::timing(&kept);
        played |= timing == Timing::Played;
        Grid::new(&kept, bars, timing).round(&kept)
    }).collect();
    let all: Vec<Timed> = staves.concat();
    let n = if drums { 1 } else { inst.clefs.len().max(1) };
    if staves.len() == 1 && n > 1 {
        let (right, left) = voices::hands(&staves[0]);
        staves = vec![right, left];
    } else if staves.len() > 1 {
        let mean = |s: &Vec<Timed>| s.iter().map(|n| n.key as f64).sum::<f64>() / s.len().max(1) as f64;
        if mean(&staves[0]) < mean(&staves[1]) {
            staves.swap(0, 1);
        }
    }
    staves.resize(n.max(staves.len()), vec![]);
    if played {
        staves.iter_mut().for_each(|s| rhythm::release(s, bars));
    }

    let levels = dynamics(&all);
    let mut part = Part::new("", inst.id, vec![]);
    let braced = n > 1 && !levels.is_empty();
    if braced {
        part.lines.push((1, Line { command: "#dynamics".into(), marks: levels.iter().map(|(t, l)| (*t, l.to_string())).collect(), attached: false }));
    }
    let mut on_notes: Vec<(Frac, String)> = if braced { vec![] } else { levels.iter().map(|(t, l)| (*t, format!("-{l}"))).collect() };
    let strings = inst.family == Family::Strings;
    if strings && p[0].program == Some(45) {
        on_notes.extend(all.first().map(|n| (n.start, "^\"pizz.\"".to_string())));
    }
    let mut other = false;
    let mut plucked = p[0].program == Some(45);
    for (t, program) in p.iter().flat_map(|s| &s.changes) {
        let pizz = *program == 45;
        if strings && (pizz || (40..=43).contains(program)) {
            // On the first note that sounds with it.
            let next = all.iter().map(|n| n.start).filter(|s| quarters(*s) > t - 0.05).min();
            if let Some(at) = next.filter(|_| pizz != plucked) {
                on_notes.push((at, format!("^\"{}\"", if pizz { "pizz." } else { "arco" })));
                plucked = pizz;
            }
        } else {
            other |= Some(*program) != p[0].program;
        }
    }
    if other {
        notes.push(format!("{} changes to other sounds during the music. It was written for one instrument.", if p[0].name.is_empty() { inst.name } else { &p[0].name }));
    }

    for (i, timed) in staves.iter().enumerate() {
        let mut lanes = if drums { voices::hands_and_feet(timed, bars, |k| drum(k).is_some_and(|d| matches!(d, "bd" | "hhp"))) } else { voices::separate(timed) };
        if i == 0 {
            for (t, m) in &on_notes {
                let chord = lanes.iter_mut().flatten().find(|c| c.start == *t);
                chord.into_iter().for_each(|c| c.marks.push(m.clone()));
            }
        }
        let tones: Vec<Vec<Vec<Tone>>> = lanes.iter().map(|lane| {
            if drums {
                lane.iter().map(|c| c.keys.iter().filter_map(|k| drum(*k)).map(Tone::drum).collect()).collect()
            } else {
                spelling::spell(lane, keys)
            }
        }).collect();
        let mut music: Vec<Vec<Vec<write::Item>>> = lanes.iter().zip(&tones).map(|(l, t)| rhythm::notate(l, t, bars)).collect();
        // A voice alone in a bar is the first.
        for b in 0..bars.len() {
            if music.first().is_some_and(|v| v[b].is_empty()) {
                if let Some(v) = (1..music.len()).find(|&v| !music[v][b].is_empty()) {
                    music[0][b] = std::mem::take(&mut music[v][b]);
                }
            }
        }
        let mut staff = Staff::new(music);
        let onsets = |lane: &Vec<Chord>| lane.iter().map(|c| c.start).collect::<Vec<_>>();
        if let Some(lane) = lanes.first() {
            staff.lyrics.extend(p.get(i).filter(|s| !s.lyrics.is_empty()).and_then(|s| verse(&s.lyrics, &onsets(lane), bars)));
        }
        part.staves.push(staff);
    }
    part
}

#[cfg(test)]
mod tests;
