//! The names of notes: which of its two or three names a key has in the
//! music's key, and which key that is.

use super::voices::Chord;
use crate::pitch::{Frac, Key, Mode, Pitch, STEP_NAMES};
use crate::write::Tone;

/// A pitch class by its place on the circle of fifths (C = 0, G = 1), at the
/// octave that `midi` is in.
fn at_fifth(fifth: i32, midi: i32) -> Pitch {
    const STEPS: [u8; 7] = [3, 0, 4, 1, 5, 2, 6];
    let step = STEPS[(fifth + 1).rem_euclid(7) as usize];
    let alter = (fifth + 1).div_euclid(7);
    let natural = Pitch::new(step, 0, -1).semitones();
    Pitch::new(step, alter as i8, ((midi - alter - natural).div_euclid(12) - 1) as i8)
}

/// The key with this many sharps (or, below 0, flats).
pub(super) fn key(fifths: i32, minor: bool) -> Key {
    let tonic = at_fifth(fifths + if minor { 3 } else { 0 }, 60);
    Key { tonic: Pitch { octave: 4, ..tonic }, mode: if minor { Mode::Minor } else { Mode::Major } }
}

pub(super) fn name(k: Key) -> String {
    let sign = match k.tonic.alter {
        -1 => "♭",
        1 => "♯",
        _ => "",
    };
    format!("{}{sign} {}", STEP_NAMES[k.tonic.step as usize], if k.mode == Mode::Minor { "minor" } else { "major" })
}

/// The part of the music that needs accidentals in a key.
pub(super) fn accidentals(key: Key, notes: impl Iterator<Item = (u8, f64)>) -> f64 {
    let tonic = (7 * key.fifths() as i32).rem_euclid(12);
    let (mut out, mut all) = (0.0, 0.0);
    for (k, len) in notes {
        let len = len.min(4.0);
        all += len;
        if ![0, 2, 4, 5, 7, 9, 11].contains(&(k as i32 - tonic).rem_euclid(12)) {
            out += len;
        }
    }
    out / f64::max(all, 1e-9)
}

/// The key whose notes these are most like: keys with how long they sound.
/// The weights are Krumhansl and Kessler's, of how well each note of the
/// scale fits its key.
pub(super) fn likely_key(notes: impl Iterator<Item = (u8, f64)>, (first, last): (u8, u8)) -> Option<Key> {
    const MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mut heard = [0.0; 12];
    for (k, len) in notes {
        // A long note does not count for more than a few short ones.
        heard[k as usize % 12] += len.min(4.0);
    }
    if heard.iter().sum::<f64>() <= 0.0 {
        return None;
    }
    let alike = |profile: &[f64; 12], tonic: usize| {
        let mean = |v: &[f64; 12]| v.iter().sum::<f64>() / 12.0;
        let (a, b) = (mean(&heard), mean(profile));
        let pairs = (0..12).map(|i| (heard[(tonic + i) % 12] - a, profile[i] - b));
        let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
        for (x, y) in pairs {
            (ab, aa, bb) = (ab + x * y, aa + x * x, bb + y * y);
        }
        ab / (aa * bb).sqrt().max(1e-9)
    };
    // From five flats to six sharps.
    let keys = (-5..=6).flat_map(|f: i32| [(f, false), (f, true)]);
    let fit = |(f, minor): (i32, bool)| {
        let tonic = (7 * (f + if minor { 3 } else { 0 })).rem_euclid(12) as usize;
        // Music often starts, and mostly ends, on the tonic in the bass.
        let on = |k: u8, much: f64| if k as usize % 12 == tonic { much } else { 0.0 };
        alike(if minor { &MINOR } else { &MAJOR }, tonic) + on(first, 0.05) + on(last, 0.1)
    };
    keys.max_by(|a, b| fit(*a).total_cmp(&fit(*b))).map(|(f, m)| key(f, m))
}

/// The notes of a voice by name. Notes of the key have the names it gives
/// them. Others lead on where they can: a sharp to the note above it, a flat
/// to the one below; elsewhere they have the names usual in the key.
pub(super) fn spell(lane: &[Chord], keys: &[(Frac, Key)]) -> Vec<Vec<Tone>> {
    let mut out = vec![];
    for (i, c) in lane.iter().enumerate() {
        let k = keys.iter().rev().find(|k| k.0 <= c.start).map_or(Key::default(), |k| k.1);
        // The twelve names in use reach from the flat third below the key's
        // own notes to the raised fifth above them, one further in minor.
        let low = k.fifths() - if k.mode == Mode::Minor { 2 } else { 3 };
        let next = lane.get(i + 1).filter(|n| n.start == c.end && n.keys.len() == 1 && c.keys.len() == 1).map(|n| n.keys[0] as i32);
        let named = |midi: i32| {
            let usual = low + (midi * 7 - low).rem_euclid(12);
            let natural = (k.fifths() - 1..=k.fifths() + 5).contains(&usual);
            let leads = match next.map(|n| n - midi) {
                Some(1) => 1,
                Some(-1) => -1,
                _ => 0,
            };
            let sharp = usual > k.fifths() + 5;
            let fifth = match (natural, leads) {
                (false, 1) if !sharp => usual + 12,
                (false, -1) if sharp => usual - 12,
                _ => usual,
            };
            let p = at_fifth(fifth, midi);
            // Never a double sharp or flat for the sake of it, nor E♯ for F.
            let plain = p.alter.abs() <= 1 && !matches!((p.step, p.alter), (2, 1) | (6, 1) | (0, -1) | (3, -1));
            if fifth == usual || plain { p } else { at_fifth(usual, midi) }
        };
        out.push(c.keys.iter().map(|m| Tone::new(named(*m as i32))).collect());
    }
    out
}
