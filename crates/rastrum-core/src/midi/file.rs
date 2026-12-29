//! Standard MIDI Files: writing a [`Performance`] as one, and reading any.

use super::performance::{Performance, Track, UNSWELLED};
use crate::pitch::Frac;

/// Ticks of a quarter note in the files written: a whole number for every
/// note value to a 256th, in triplets and quintuplets too.
pub const TICKS: u16 = 960;

/// The channel of percussion, counted from 0.
pub const PERCUSSION: u8 = 9;

fn tick(t: Frac) -> u64 {
    let n = t * Frac::int(4 * TICKS as i64);
    ((2 * n.n + n.d).div_euclid(2 * n.d)).max(0) as u64
}

fn length(out: &mut Vec<u8>, n: u64) {
    let groups = (1..=4).find(|g| n < 1 << (7 * g)).unwrap_or(4);
    for g in (0..groups).rev() {
        out.push((n >> (7 * g) & 0x7f) as u8 | if g > 0 { 0x80 } else { 0 });
    }
}

/// The events of a track, in any order.
#[derive(Default)]
struct Chunk {
    /// The tick, what goes first among those at the same one, and the bytes.
    events: Vec<(u64, u8, Vec<u8>)>,
}

impl Chunk {
    fn add(&mut self, t: Frac, rank: u8, bytes: impl Into<Vec<u8>>) {
        self.events.push((tick(t), rank, bytes.into()));
    }
    fn meta(&mut self, t: Frac, kind: u8, data: &[u8]) {
        let mut b = vec![0xff, kind];
        length(&mut b, data.len() as u64);
        b.extend(data);
        self.add(t, 0, b);
    }
    fn text(&mut self, t: Frac, kind: u8, text: &str) {
        self.meta(t, kind, text.as_bytes());
    }
    fn write(mut self, out: &mut Vec<u8>, end: Frac) {
        self.events.sort_by_key(|e| (e.0, e.1));
        let mut body = vec![];
        let mut now = 0;
        for (t, _, bytes) in &self.events {
            length(&mut body, t - now);
            body.extend(bytes);
            now = *t;
        }
        length(&mut body, tick(end).saturating_sub(now));
        body.extend([0xff, 0x2f, 0]);
        out.extend(b"MTrk");
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(body);
    }
}

/// The port and channel of each track. There are 15 channels for pitched
/// instruments: with more players, those who sound alike share one, and
/// if that is not enough the rest are on further ports.
fn channels(tracks: &[Track]) -> Vec<(u8, u8)> {
    let pitched = tracks.iter().filter(|t| !t.programs.is_empty()).count();
    let mut out = vec![];
    let mut taken: Vec<&Track> = vec![];
    for t in tracks {
        if t.programs.is_empty() {
            out.push((0, PERCUSSION));
            continue;
        }
        // Pedals and changes of instrument would be heard on the others.
        let alike = |o: &&Track| o.programs == t.programs && o.programs.len() == 1 && o.pedals.is_empty() && t.pedals.is_empty();
        let n = taken.iter().position(alike).filter(|_| pitched > 15).unwrap_or_else(|| {
            taken.push(t);
            taken.len() - 1
        });
        let channel = (n % 15) as u8;
        out.push(((n / 15).min(127) as u8, if channel >= PERCUSSION { channel + 1 } else { channel }));
    }
    out
}

/// A performance as a Standard MIDI File: a first track with the tempos,
/// meters and keys, then one for each player.
pub fn write(p: &Performance) -> Vec<u8> {
    let mut out = b"MThd\0\0\0\x06\0\x01".to_vec();
    out.extend((p.tracks.len() as u16 + 1).to_be_bytes());
    out.extend(TICKS.to_be_bytes());

    let mut c = Chunk::default();
    c.text(Frac::ZERO, 3, p.title.as_deref().unwrap_or(""));
    if let Some(t) = &p.composer {
        c.text(Frac::ZERO, 1, t);
    }
    if let Some(t) = &p.copyright {
        c.text(Frac::ZERO, 2, t);
    }
    for (t, n, d) in &p.meters {
        // The clicks of a metronome go by dotted notes in compound meters.
        let clicks = 96 / d.max(&1) * if *d >= 8 && n % 3 == 0 && *n > 3 { 3 } else { 1 };
        c.meta(*t, 0x58, &[*n as u8, d.trailing_zeros() as u8, clicks.clamp(1, 255) as u8, 8]);
    }
    for (t, fifths, minor) in &p.keys {
        c.meta(*t, 0x59, &[*fifths as u8, *minor as u8]);
    }
    for (t, quarters) in &p.tempos {
        let micros = (60e6 / quarters).round().clamp(1.0, 0xff_ffff as f64) as u32;
        c.meta(*t, 0x51, &micros.to_be_bytes()[1..]);
    }
    for (t, label) in &p.markers {
        c.text(*t, 6, label);
    }
    c.write(&mut out, p.end);

    let channels = channels(&p.tracks);
    let ports = channels.iter().any(|c| c.0 > 0);
    for (i, t) in p.tracks.iter().enumerate() {
        let (port, ch) = channels[i];
        let shared = channels.iter().filter(|c| **c == (port, ch)).count() > 1;
        let mut c = Chunk::default();
        c.text(Frac::ZERO, 3, &t.name);
        if ports {
            c.meta(Frac::ZERO, 0x21, &[port]);
        }
        for (at, program) in &t.programs {
            c.add(*at, 2, [0xc0 | ch, *program]);
        }
        // On a channel of several players, a swell would be everyone's.
        for (at, level) in t.swells.iter().filter(|_| !shared) {
            c.add(*at, 2, [0xb0 | ch, 11, *level]);
        }
        for (at, down) in &t.pedals {
            c.add(*at, 2, [0xb0 | ch, 64, if *down { 127 } else { 0 }]);
        }
        for (at, text) in &t.lyrics {
            c.text(*at, 5, text);
        }
        // A key that is struck again before it is let go, as by two voices,
        // is let go first.
        let mut last: std::collections::HashMap<(bool, u8), usize> = Default::default();
        let mut notes = t.notes.clone();
        for i in 0..notes.len() {
            let n = notes[i];
            if let Some(o) = last.insert((n.percussion, n.key), i) {
                if notes[o].start == n.start {
                    // One note for both.
                    notes[i].end = n.end.max(notes[o].end);
                    notes[i].velocity = n.velocity.max(notes[o].velocity);
                    notes[o].end = notes[o].start;
                } else if notes[o].end > n.start {
                    notes[o].end = n.start;
                }
            }
        }
        for n in notes.iter().filter(|n| tick(n.end) > tick(n.start)) {
            let ch = if n.percussion { PERCUSSION } else { ch };
            c.add(n.start, 3, [0x90 | ch, n.key, n.velocity]);
            c.add(n.end, 1, [0x80 | ch, n.key, 64]);
        }
        c.write(&mut out, p.end);
    }
    debug_assert!(UNSWELLED < 128);
    out
}

// ── reading ──────────────────────────────────────────────────────────────

/// A Standard MIDI File as read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contents {
    /// 0: one track with everything; 1: tracks played together; 2: one
    /// after another.
    pub format: u16,
    /// Ticks of a quarter note.
    pub ticks: u32,
    pub tracks: Vec<Vec<(u64, Event)>>,
}

/// What a MIDI file says that matters to notation.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    On { channel: u8, key: u8, velocity: u8 },
    Off { channel: u8, key: u8 },
    Control { channel: u8, number: u8, value: u8 },
    /// From 0.
    Program { channel: u8, program: u8 },
    /// Kinds 1 to 15: text, copyright, track name, instrument, lyric, marker.
    Text { kind: u8, text: String },
    /// Microseconds a quarter note.
    Tempo(u32),
    Meter(u32, u32),
    Key { fifths: i8, minor: bool },
    /// The port of the track from here on.
    Port(u8),
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let b = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(b)
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.bytes.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    fn number(&mut self, bytes: usize) -> Option<u32> {
        Some(self.take(bytes)?.iter().fold(0, |n, b| n << 8 | *b as u32))
    }
    fn length(&mut self) -> Option<u64> {
        let mut n = 0u64;
        for _ in 0..4 {
            let b = self.byte()?;
            n = n << 7 | (b & 0x7f) as u64;
            if b & 0x80 == 0 {
                return Some(n);
            }
        }
        Some(n)
    }
}

/// Text in UTF-8, or in Latin-1 as older files have it.
fn text(b: &[u8]) -> String {
    let s = std::str::from_utf8(b).map_or_else(|_| b.iter().map(|c| *c as char).collect(), str::to_string);
    s.trim_end_matches('\0').to_string()
}

/// Read a Standard MIDI File. A track that breaks off is read as far as it
/// goes.
pub fn read(bytes: &[u8]) -> Result<Contents, String> {
    // Files from Windows may be wrapped in a RIFF container.
    let start = if bytes.starts_with(b"RIFF") { bytes.windows(4).position(|w| w == b"MThd") } else { bytes.starts_with(b"MThd").then_some(0) };
    let mut r = Reader { bytes, at: start.ok_or("this is not a MIDI file")? + 4 };
    let broken = || "the MIDI file breaks off in its header".to_string();
    let size = r.number(4).ok_or_else(broken)? as usize;
    let mut header = Reader { bytes: r.take(size).ok_or_else(broken)?, at: 0 };
    let format = header.number(2).ok_or_else(broken)? as u16;
    header.number(2).ok_or_else(broken)?;
    let division = header.number(2).ok_or_else(broken)?;
    if division & 0x8000 != 0 {
        return Err("the MIDI file counts time in frames of film, not in beats, so it has no bars or note values to read".into());
    }
    if division == 0 {
        return Err("the MIDI file has no length for its quarter notes".into());
    }
    let mut out = Contents { format, ticks: division, tracks: vec![] };
    while let (Some(id), Some(size)) = (r.take(4), r.number(4)) {
        let rest = &r.bytes[r.at..];
        let body = &rest[..rest.len().min(size as usize)];
        r.at += body.len();
        if id == b"MTrk" {
            out.tracks.push(track(body));
        }
    }
    if out.tracks.is_empty() {
        return Err("the MIDI file has no tracks".into());
    }
    Ok(out)
}

fn track(body: &[u8]) -> Vec<(u64, Event)> {
    let mut r = Reader { bytes: body, at: 0 };
    let mut out = vec![];
    let mut now = 0;
    let mut running = 0;
    let mut next = || -> Option<Option<(u64, Event)>> {
        now += r.length()?;
        let b = *r.bytes.get(r.at)?;
        let status = if b & 0x80 != 0 {
            r.at += 1;
            b
        } else {
            running
        };
        let channel = status & 0x0f;
        if (0x80..0xf0).contains(&status) {
            running = status;
        }
        let event = match status >> 4 {
            0x8 => {
                let key = r.byte()? & 0x7f;
                r.byte()?;
                Event::Off { channel, key }
            }
            0x9 => match (r.byte()? & 0x7f, r.byte()? & 0x7f) {
                (key, 0) => Event::Off { channel, key },
                (key, velocity) => Event::On { channel, key, velocity },
            },
            0xb => Event::Control { channel, number: r.byte()?, value: r.byte()? },
            0xc => Event::Program { channel, program: r.byte()? & 0x7f },
            0xa | 0xe => {
                r.take(2)?;
                return Some(None);
            }
            0xd => {
                r.byte()?;
                return Some(None);
            }
            0xf if status == 0xff => {
                let kind = r.byte()?;
                let n = r.length()? as usize;
                let data = r.take(n)?;
                match (kind, data) {
                    (0x2f, _) => return None,
                    (1..=15, _) => Event::Text { kind, text: text(data) },
                    (0x51, [a, b, c]) => Event::Tempo(u32::from_be_bytes([0, *a, *b, *c])),
                    (0x58, [n, d, ..]) if *n > 0 && *d < 8 => Event::Meter(*n as u32, 1 << d),
                    (0x59, [f, m]) if (*f as i8).abs() <= 7 => Event::Key { fifths: *f as i8, minor: *m == 1 },
                    (0x21, [p]) => Event::Port(*p),
                    _ => return Some(None),
                }
            }
            0xf if matches!(status, 0xf0 | 0xf7) => {
                let n = r.length()? as usize;
                r.take(n)?;
                return Some(None);
            }
            // Not a status that a file may have, or none was given.
            _ => return None,
        };
        Some(Some((now, event)))
    };
    while let Some(e) = next() {
        out.extend(e);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_take_as_many_bytes_as_they_need() {
        for (n, bytes) in [(0u64, vec![0u8]), (0x7f, vec![0x7f]), (0x80, vec![0x81, 0]), (0x3fff, vec![0xff, 0x7f]), (0x0fff_ffff, vec![0xff, 0xff, 0xff, 0x7f])] {
            let mut out = vec![];
            length(&mut out, n);
            assert_eq!(out, bytes);
            assert_eq!(Reader { bytes: &out, at: 0 }.length(), Some(n));
        }
    }

    #[test]
    fn running_status_and_notes_struck_at_nothing() {
        let body = [0, 0x90, 60, 80, 10, 62, 80, 10, 60, 0, 0, 0xff, 0x2f, 0];
        let on = |key| Event::On { channel: 0, key, velocity: 80 };
        assert_eq!(track(&body), [(0, on(60)), (10, on(62)), (20, Event::Off { channel: 0, key: 60 })]);
    }

    #[test]
    fn broken_files_do_not_panic() {
        assert!(read(b"").is_err());
        assert!(read(b"MThd\0\0\0\x06\0\0").is_err());
        assert!(read(b"MThd\0\0\0\x06\0\0\0\x01\xe7\x28").unwrap_err().contains("film"));
        let whole = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk\0\0\0\xff\0\x90\x3c\x40\x60\x80\x3c";
        assert_eq!(read(whole).unwrap().tracks[0].len(), 1);
        for n in 0..whole.len() {
            let _ = read(&whole[..n]);
        }
    }
}
