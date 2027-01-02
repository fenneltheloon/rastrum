//! Stringed instruments: tunings, capos and the choice of string and fret.
//! Bowed strings have their tunings here too; see `crate::scordatura`.
//!
//! Strings are numbered as players number them: string 1 is the highest
//! sounding string in standard tuning (the thinnest), and a [`Tuning`] stores
//! its strings in that order. A capo raises every string it covers; fret
//! numbers in tablature count from the capo, which reads as fret 0.

use crate::pitch::Pitch;

/// One string of a fretted or bowed instrument.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StringDef {
    /// Open pitch, at sounding pitch.
    pub open: Pitch,
    /// The lowest fret the string can be stopped at: 0 for ordinary strings, 5
    /// for the short fifth string of a five-string banjo, whose open pitch is
    /// the pitch at its fifth fret.
    pub first_fret: u8,
}

/// The strings of a fretted or bowed instrument, string 1 first.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Tuning {
    pub strings: Vec<StringDef>,
    /// The highest fret, or the highest place on a fingerboard without them.
    pub frets: u8,
    /// A string with an extension, such as a double bass's, and the note the
    /// extension goes down to.
    pub extension: Option<(u8, Pitch)>,
}

/// A note on a string: string number (from 1) and fret, counted from the capo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fretting {
    pub string: u8,
    pub fret: u8,
}

/// Parse a pitch in scientific notation: `E2`, `Fs3`, `Bf1`, `cs4`.
pub fn parse_scientific(s: &str) -> Option<Pitch> {
    let s = s.trim();
    let step = match s.chars().next()?.to_ascii_lowercase() {
        'c' => 0,
        'd' => 1,
        'e' => 2,
        'f' => 3,
        'g' => 4,
        'a' => 5,
        'b' => 6,
        _ => return None,
    };
    let rest = &s[1..];
    let at = rest.find(|c: char| c.is_ascii_digit() || c == '-')?;
    let alter = if at == 0 { 0 } else { crate::pitch::parse_alter(&rest[..at])? };
    let octave: i8 = rest[at..].parse().ok()?;
    Some(Pitch::new(step, alter, octave))
}

impl Tuning {
    /// Build a tuning from pitches listed from the lowest string up, as
    /// players name tunings ("D A D G B E"). A string written with a `/5`
    /// suffix starts at that fret, like the short string of a banjo; `E1+C1`
    /// is an E string with an extension down to C.
    pub fn parse(s: &str, frets: u8) -> Result<Tuning, String> {
        let mut strings = Vec::new();
        let mut extended = None;
        for word in s.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()) {
            let (word, down) = match word.split_once('+') {
                Some((w, d)) => (w, Some(parse_scientific(d).ok_or_else(|| format!("`{d}` is not a pitch with an octave number, such as C1"))?)),
                None => (word, None),
            };
            let (name, first) = match word.split_once('/') {
                Some((n, f)) => (n, f.parse::<u8>().map_err(|_| format!("`{word}`: the number after `/` is the fret the string starts at"))?),
                None => (word, 0),
            };
            let open = parse_scientific(name).ok_or_else(|| format!("`{name}` is not a pitch with an octave number, such as E2 or Fs3"))?;
            if let Some(d) = down {
                if d.semitones() >= open.semitones() {
                    return Err(format!("an extension goes down from the open string, and `{d}` is not below `{name}`", d = d.name()));
                }
                extended = Some((strings.len(), d));
            }
            strings.push(StringDef { open, first_fret: first });
        }
        if strings.is_empty() {
            return Err("a tuning needs at least one string".into());
        }
        strings.reverse();
        let extension = extended.map(|(i, d)| ((strings.len() - i) as u8, d));
        Ok(Tuning { strings, frets, extension })
    }

    /// The lowest note, and the highest for strings that are like `standard`
    /// ones that go up to `high`.
    pub fn reach(&self, standard: Option<&Tuning>, high: i32) -> (i32, i32) {
        let open = self.strings.iter().map(|s| s.open.semitones());
        let low = open.clone().chain(self.extension.map(|e| e.1.semitones())).min().unwrap_or(0);
        let usual = standard.and_then(|t| t.strings.iter().map(|s| s.open.semitones()).max());
        (low, high + open.max().zip(usual).map_or(0, |(a, b)| a - b))
    }

    pub fn len(&self) -> usize {
        self.strings.len()
    }

    /// The open pitch of each string as a short label, lowest string first:
    /// "D A D G B E".
    pub fn names(&self) -> Vec<String> {
        self.strings.iter().rev().map(|s| pitch_class_name(s.open)).collect()
    }

    /// Sounding semitone of a fretting, with the capo at `capo`.
    pub fn semitones(&self, f: Fretting, capo: u8) -> Option<i32> {
        let s = self.strings.get(f.string as usize - 1)?;
        let physical = capo.max(s.first_fret) as i32 + f.fret as i32;
        Some(s.open.semitones() + physical - s.first_fret as i32)
    }

    /// Every way to play the semitone `target` with the capo at `capo`.
    pub fn candidates(&self, target: i32, capo: u8) -> Vec<Fretting> {
        let mut out = Vec::new();
        for (i, s) in self.strings.iter().enumerate() {
            // Physical fret (from the nut) that sounds the target.
            let physical = target - s.open.semitones() + s.first_fret as i32;
            let lowest = capo.max(s.first_fret) as i32;
            if physical >= lowest && physical <= self.frets as i32 {
                out.push(Fretting { string: i as u8 + 1, fret: (physical - lowest) as u8 });
            }
        }
        out
    }
}

/// "E", "F♯", "B♭": the name of a pitch without its octave, for tuning labels.
pub fn pitch_class_name(p: Pitch) -> String {
    let acc = match p.alter {
        -2 => "𝄫",
        -1 => "♭",
        1 => "♯",
        2 => "𝄪",
        _ => "",
    };
    format!("{}{}", crate::pitch::STEP_NAMES[p.step as usize], acc)
}

/// Built-in tunings: (instrument, preset name, strings lowest first, frets).
/// The first preset of each instrument is its standard tuning.
static PRESETS: &[(&str, &str, &str)] = &[
    ("guitar", "standard", "E2 A2 D3 G3 B3 E4"),
    ("guitar", "drop-d", "D2 A2 D3 G3 B3 E4"),
    ("guitar", "double-drop-d", "D2 A2 D3 G3 B3 D4"),
    ("guitar", "drop-c", "C2 G2 C3 F3 A3 D4"),
    ("guitar", "dadgad", "D2 A2 D3 G3 A3 D4"),
    ("guitar", "open-d", "D2 A2 D3 Fs3 A3 D4"),
    ("guitar", "open-e", "E2 B2 E3 Gs3 B3 E4"),
    ("guitar", "open-g", "D2 G2 D3 G3 B3 D4"),
    ("guitar", "open-a", "E2 A2 E3 A3 Cs4 E4"),
    ("guitar", "open-c", "C2 G2 C3 G3 C4 E4"),
    ("guitar", "half-step-down", "Ef2 Af2 Df3 Gf3 Bf3 Ef4"),
    ("guitar", "whole-step-down", "D2 G2 C3 F3 A3 D4"),
    ("guitar", "seven-string", "B1 E2 A2 D3 G3 B3 E4"),
    ("guitar", "eight-string", "Fs1 B1 E2 A2 D3 G3 B3 E4"),
    ("bass-guitar", "standard", "E1 A1 D2 G2"),
    ("bass-guitar", "drop-d", "D1 A1 D2 G2"),
    ("bass-guitar", "half-step-down", "Ef1 Af1 Df2 Gf2"),
    ("bass-guitar", "five-string", "B0 E1 A1 D2 G2"),
    ("bass-guitar", "five-string-high-c", "E1 A1 D2 G2 C3"),
    ("bass-guitar", "six-string", "B0 E1 A1 D2 G2 C3"),
    ("ukulele", "standard", "G4 C4 E4 A4"),
    ("ukulele", "low-g", "G3 C4 E4 A4"),
    ("ukulele", "d-tuning", "A4 D4 Fs4 B4"),
    ("ukulele", "baritone", "D3 G3 B3 E4"),
    ("mandolin", "standard", "G3 D4 A4 E5"),
    ("banjo", "standard", "G4/5 D3 G3 B3 D4"),
    ("banjo", "open-g", "G4/5 D3 G3 B3 D4"),
    ("banjo", "double-c", "G4/5 C3 G3 C4 D4"),
    ("banjo", "open-d", "Fs4/5 D3 Fs3 A3 D4"),
    ("banjo", "tenor", "C3 G3 D4 A4"),
    ("bouzouki", "standard", "G2 D3 A3 D4"),
    ("bouzouki", "greek", "C3 F3 A3 D4"),
    ("lute", "standard", "G2 C3 F3 A3 D4 G4"),
    // Bowed strings. `crate::scordatura` knows which are tunings of their own
    // and which are the usual one with strings moved.
    ("violin", "standard", "G3 D4 A4 E5"),
    ("violin", "half-step-up", "Af3 Ef4 Bf4 F5"),
    ("violin", "half-step-down", "Gf3 Df4 Af4 Ef5"),
    ("violin", "whole-step-down", "F3 C4 G4 D5"),
    ("violin", "danse-macabre", "G3 D4 A4 Ef5"),
    ("violin", "cross-a", "A3 E4 A4 E5"),
    ("violin", "cross-g", "G3 D4 G4 D5"),
    ("violin", "high-bass", "A3 D4 A4 E5"),
    ("violin", "calico", "A3 E4 A4 Cs5"),
    ("violin", "gdad", "G3 D4 A4 D5"),
    ("violin", "open-d", "D3 D4 A4 D5"),
    ("violin", "five-string", "C3 G3 D4 A4 E5"),
    ("viola", "standard", "C3 G3 D4 A4"),
    ("viola", "half-step-up", "Df3 Af3 Ef4 Bf4"),
    ("viola", "half-step-down", "B2 Fs3 Cs4 Gs4"),
    ("viola", "drop-b", "B2 G3 D4 A4"),
    ("viola", "drop-bf", "Bf2 G3 D4 A4"),
    ("viola", "five-string", "C3 G3 D4 A4 E5"),
    ("cello", "standard", "C2 G2 D3 A3"),
    ("cello", "half-step-up", "Df2 Af2 Ef3 Bf3"),
    ("cello", "half-step-down", "B1 Fs2 Cs3 Gs3"),
    ("cello", "drop-b", "B1 G2 D3 A3"),
    ("cello", "drop-bf", "Bf1 G2 D3 A3"),
    ("cello", "bach-suite-5", "C2 G2 D3 G3"),
    ("cello", "kodaly", "B1 Fs2 D3 A3"),
    ("cello", "five-string", "C2 G2 D3 A3 E4"),
    ("double-bass", "standard", "E1 A1 D2 G2"),
    ("double-bass", "solo", "Fs1 B1 E2 A2"),
    ("double-bass", "c-extension", "E1+C1 A1 D2 G2"),
    ("double-bass", "b-extension", "E1+B0 A1 D2 G2"),
    ("double-bass", "solo-c-extension", "Fs1+D1 B1 E2 A2"),
    ("double-bass", "drop-d", "D1 A1 D2 G2"),
    ("double-bass", "half-step-up", "F1 Bf1 Ef2 Af2"),
    ("double-bass", "half-step-down", "Ef1 Af1 Df2 Gf2"),
    ("double-bass", "high-c", "A1 D2 G2 C3"),
    ("double-bass", "five-string", "B0 E1 A1 D2 G2"),
    ("double-bass", "five-string-low-c", "C1 E1 A1 D2 G2"),
    ("double-bass", "five-string-high-c", "E1 A1 D2 G2 C3"),
    ("double-bass", "solo-five-string", "Cs1 Fs1 B1 E2 A2"),
    ("double-bass", "six-string", "B0 E1 A1 D2 G2 C3"),
    ("double-bass", "three-string", "A1 D2 G2"),
    ("double-bass", "three-string-fifths", "G1 D2 A2"),
    ("double-bass", "viennese", "F1 A1 D2 Fs2 A2"),
    ("double-bass", "viennese-four-string", "A1 D2 Fs2 A2"),
    ("double-bass", "fifths", "C1 G1 D2 A2"),
    ("double-bass", "fifths-five-string", "C1 G1 D2 A2 E3"),
];

/// Number of frets on the fingerboard, or the semitones a bowed string can be
/// stopped over.
fn fret_count(instrument: &str) -> u8 {
    match instrument {
        "guitar" => 24,
        "bass-guitar" => 24,
        "ukulele" => 18,
        "mandolin" => 20,
        "banjo" => 22,
        "bouzouki" => 22,
        "lute" => 10,
        "violin" | "viola" | "cello" | "double-bass" => 29,
        _ => 24,
    }
}

/// The preset family an instrument id uses, if it has strings to tune.
pub fn family_of(instrument: &str) -> Option<&'static str> {
    Some(match instrument {
        "guitar" | "electric-guitar" | "jazz-guitar" => "guitar",
        "bass-guitar" => "bass-guitar",
        "ukulele" => "ukulele",
        "mandolin" => "mandolin",
        "banjo" => "banjo",
        "bouzouki" => "bouzouki",
        "lute" => "lute",
        "violin" => "violin",
        "viola" => "viola",
        "cello" => "cello",
        "double-bass" => "double-bass",
        _ => return None,
    })
}

pub fn is_fretted(instrument: &str) -> bool {
    family_of(instrument).is_some() && !is_bowed(instrument)
}

/// The bowed strings with tunings.
pub fn is_bowed(instrument: &str) -> bool {
    matches!(instrument, "violin" | "viola" | "cello" | "double-bass")
}

/// A named tuning for an instrument; `standard` is always available.
pub fn preset(instrument: &str, name: &str) -> Option<Tuning> {
    let fam = family_of(instrument)?;
    let (_, _, s) = PRESETS.iter().find(|(i, n, _)| *i == fam && *n == name)?;
    Tuning::parse(s, fret_count(fam)).ok()
}

pub fn standard_tuning(instrument: &str) -> Option<Tuning> {
    preset(instrument, "standard")
}

/// Names of every preset for an instrument, for error messages and docs.
pub fn preset_names(instrument: &str) -> Vec<&'static str> {
    let Some(fam) = family_of(instrument) else { return Vec::new() };
    PRESETS.iter().filter(|(i, _, _)| *i == fam).map(|(_, n, _)| *n).collect()
}

/// Every preset as (instrument family, name, strings lowest first).
pub fn all_presets() -> &'static [(&'static str, &'static str, &'static str)] {
    PRESETS
}

/// Preferences for the automatic choice of strings and frets.
#[derive(Clone, Copy, Debug, Hash)]
pub struct FretPrefs {
    /// Widest stretch, in frets, between the lowest and highest stopped note
    /// of a chord.
    pub max_span: u8,
    /// Whether open strings are preferred to the same note stopped.
    pub prefer_open: bool,
}

impl Default for FretPrefs {
    fn default() -> Self {
        FretPrefs { max_span: 4, prefer_open: true }
    }
}

/// One note to fret.
#[derive(Clone, Copy, Debug, Default)]
pub struct FretNote {
    /// Sounding semitones.
    pub semitones: i32,
    /// The string forced by the score (`c4v5`); `None` leaves it to the engine.
    pub string: Option<u8>,
    /// Still sounding from the event before, in another voice: its string is
    /// taken, but it is not plucked again.
    pub held: bool,
    /// The note of the event before that it goes on from, and what it costs
    /// to leave that note's string (slides, bends and slurs stay on one
    /// string; ties and held notes cannot leave it, see [`STAY`]).
    pub from: Option<(usize, f64)>,
}

/// The cost of leaving a string that a note cannot leave.
pub const STAY: f64 = 1000.0;

/// One moment to fret: the notes sounding together, in every voice of the
/// staff, and the hand position asked for with `#position`.
#[derive(Clone, Debug, Default)]
pub struct FretEvent {
    pub notes: Vec<FretNote>,
    pub position: Option<u8>,
    pub capo: u8,
}

/// The engine's answer for one note.
pub type FretResult = Option<Fretting>;

/// Choose a string and fret for every note of a sequence of events, so that
/// each chord is playable and the hand moves as little as possible.
///
/// Each event's possible fingerings are scored on their own (stretch, height
/// on the neck, distance from a requested position) and then a shortest path
/// through the whole sequence adds the cost of moving between them. Notes no
/// string can reach come back as `None`, and so do held notes whose string
/// another note has to take.
pub fn assign(tuning: &Tuning, events: &[FretEvent], prefs: FretPrefs) -> Vec<Vec<FretResult>> {
    const MAX_CANDIDATES: usize = 48;
    // Held notes leave less choice, so more of the dearer fingerings matter.
    const MAX_CANDIDATES_HELD: usize = 120;
    // Candidate fingerings per event: (cost, lowest and highest stopped fret, frettings).
    let per_event: Vec<Vec<(f64, f64, f64, Vec<FretResult>)>> = events
        .iter()
        .map(|ev| {
            let mut c = chord_candidates(tuning, ev, prefs);
            c.sort_by(|a, b| a.0.total_cmp(&b.0));
            c.truncate(if ev.notes.iter().any(|n| n.held) { MAX_CANDIDATES_HELD } else { MAX_CANDIDATES });
            c
        })
        .collect();

    // Viterbi over hand positions.
    let mut best: Vec<Vec<(f64, usize)>> = Vec::with_capacity(events.len());
    for (i, cands) in per_event.iter().enumerate() {
        let mut row = Vec::with_capacity(cands.len());
        for (cost, pos, hi, frets) in cands {
            if i == 0 || per_event[i - 1].is_empty() {
                row.push((*cost, usize::MAX));
                continue;
            }
            let prev = &per_event[i - 1];
            let (mut bc, mut bj) = (f64::INFINITY, 0);
            for (j, (_, ppos, _, pfrets)) in prev.iter().enumerate() {
                // Notes under the hand where it already is cost nothing; a
                // shift costs a little, more the further it goes.
                let span = prefs.max_span.max(1) as f64;
                let move_cost = if pos.is_nan() || ppos.is_nan() || (*pos >= *ppos && *hi <= ppos + span - 1.0) { 0.0 } else { 0.2 + (pos - ppos).abs() * 0.1 };
                let leaves: f64 = events[i]
                    .notes
                    .iter()
                    .zip(frets)
                    .filter_map(|(n, f)| {
                        let (k, cost) = n.from?;
                        match (pfrets.get(k)?, f) {
                            (Some(a), Some(b)) => (a.string != b.string).then_some(cost),
                            // A note that was cut off does not sound again.
                            (None, Some(_)) if n.held => Some(cost),
                            _ => None,
                        }
                    })
                    .sum();
                let c = best[i - 1][j].0 + move_cost + leaves;
                if c < bc {
                    bc = c;
                    bj = j;
                }
            }
            row.push((bc + cost, bj));
        }
        best.push(row);
    }

    let mut out: Vec<Vec<FretResult>> = events.iter().map(|e| vec![None; e.notes.len()]).collect();
    let mut i = events.len();
    let mut pick: Option<usize> = None;
    while i > 0 {
        i -= 1;
        if per_event[i].is_empty() {
            pick = None;
            continue;
        }
        let k = match pick {
            Some(k) if k != usize::MAX => k,
            _ => (0..best[i].len()).min_by(|&a, &b| best[i][a].0.total_cmp(&best[i][b].0)).unwrap(),
        };
        out[i] = per_event[i][k].3.clone();
        pick = Some(best[i][k].1);
    }
    out
}

/// Every playable fingering of one event, with its own cost and the hand
/// position it implies (`NaN` when every note is open).
fn chord_candidates(tuning: &Tuning, ev: &FretEvent, prefs: FretPrefs) -> Vec<(f64, f64, f64, Vec<FretResult>)> {
    let options: Vec<Vec<Fretting>> = ev
        .notes
        .iter()
        .map(|n| {
            let all = tuning.candidates(n.semitones, ev.capo);
            match n.string {
                Some(s) => all.into_iter().filter(|f| f.string == s).collect(),
                None => all,
            }
        })
        .collect();
    // Notes that cannot be played are left out of the search and come back as None.
    let playable: Vec<usize> = (0..options.len()).filter(|&i| !options[i].is_empty()).collect();
    let mut out = Vec::new();
    // Each note takes a string of its own. A held note may be cut off (at a
    // cost) by a note that needs its string. When the chord cannot be played
    // whole, notes may be left out (at a high cost) so the rest still are.
    #[allow(clippy::too_many_arguments)]
    fn walk(
        k: usize,
        playable: &[usize],
        options: &[Vec<Fretting>],
        notes: &[FretNote],
        current: &mut Vec<Option<Fretting>>,
        out: &mut Vec<Vec<Option<Fretting>>>,
        limit: usize,
        allow_drop: bool,
    ) {
        if out.len() >= limit {
            return;
        }
        if k == playable.len() {
            out.push(current.clone());
            return;
        }
        for f in &options[playable[k]] {
            if current.iter().flatten().any(|c| c.string == f.string) {
                continue;
            }
            current.push(Some(*f));
            walk(k + 1, playable, options, notes, current, out, limit, allow_drop);
            current.pop();
        }
        if allow_drop || notes[playable[k]].held {
            current.push(None);
            walk(k + 1, playable, options, notes, current, out, limit, allow_drop);
            current.pop();
        }
    }
    let mut combos = Vec::new();
    walk(0, &playable, &options, &ev.notes, &mut Vec::new(), &mut combos, 4096, false);
    if combos.is_empty() {
        walk(0, &playable, &options, &ev.notes, &mut Vec::new(), &mut combos, 4096, true);
        combos.retain(|c| c.iter().any(|f| f.is_some()));
    }
    for combo in combos {
        let dropped: f64 = playable.iter().zip(&combo).filter(|(_, f)| f.is_none()).map(|(&i, _)| if ev.notes[i].held { 60.0 } else { 100.0 }).sum();
        let combo: Vec<Option<Fretting>> = combo;
        let stopped: Vec<u8> = combo.iter().flatten().map(|f| f.fret).filter(|&f| f > 0).collect();
        let (lo, hi) = (stopped.iter().min().copied(), stopped.iter().max().copied());
        let span = match (lo, hi) {
            (Some(l), Some(h)) => h - l,
            _ => 0,
        };
        let mut cost = dropped;
        if span > prefs.max_span {
            cost += 20.0 + (span - prefs.max_span) as f64 * 10.0;
        }
        cost += span as f64 * 0.3;
        let pos = match lo {
            Some(l) => l as f64,
            None => f64::NAN,
        };
        // Lower on the neck is easier to read and play, and the high frets
        // are kept for when they are needed.
        if let Some(h) = hi {
            cost += h as f64 * 0.1 + (h as f64 - 5.0).max(0.0) * 0.3;
        }
        for f in combo.iter().flatten() {
            if f.fret == 0 && !prefs.prefer_open {
                cost += 1.0;
            }
            if f.fret == 0 && prefs.prefer_open {
                cost -= 0.2;
            }
        }
        if let (Some(want), Some(l)) = (ev.position, lo) {
            // Within the hand at the requested position is free.
            let w = want as f64;
            let off = if (l as f64) < w { w - l as f64 } else { ((l as f64) - (w + prefs.max_span as f64 - 1.0)).max(0.0) };
            cost += off * 3.0;
        }
        let mut result: Vec<FretResult> = vec![None; ev.notes.len()];
        for (k, f) in playable.iter().zip(combo) {
            result[*k] = f;
        }
        out.push((cost, pos, hi.map_or(f64::NAN, |h| h as f64), result));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn semi(s: &str) -> i32 {
        parse_scientific(s).unwrap().semitones()
    }

    fn note(semitones: i32, string: Option<u8>) -> FretNote {
        FretNote { semitones, string, ..Default::default() }
    }

    #[test]
    fn parse_tunings() {
        let t = standard_tuning("guitar").unwrap();
        assert_eq!(t.len(), 6);
        assert_eq!(t.strings[0].open, Pitch::new(2, 0, 4)); // string 1 = E4
        assert_eq!(t.names().join(" "), "E A D G B E");
        assert_eq!(preset("electric-guitar", "drop-d").unwrap().names()[0], "D");
        assert_eq!(standard_tuning("bass-guitar").unwrap().len(), 4);
        assert!(Tuning::parse("E2 A2 X3", 24).is_err());
        assert_eq!(parse_scientific("Fs3"), Some(Pitch::new(3, 1, 3)));
        assert_eq!(parse_scientific("Bf1"), Some(Pitch::new(6, -1, 1)));
        assert!(standard_tuning("flute").is_none());
        assert!(is_bowed("violin") && !is_fretted("violin"));
        let t = Tuning::parse("E1+C1 A1 D2 G2", 29).unwrap();
        assert_eq!((t.len(), t.extension.map(|(s, p)| (s, p.name()))), (4, Some((4, "c1".into()))));
    }

    #[test]
    fn candidates_and_capo() {
        let t = standard_tuning("guitar").unwrap();
        // E4 is open string 1, fret 5 on string 2, 9 on 3, 14 on 4, 19 on 5, 24 on 6.
        let c = t.candidates(semi("E4"), 0);
        assert_eq!(c.len(), 6);
        assert_eq!(c[0], Fretting { string: 1, fret: 0 });
        // With a capo at 2, Fs4 is "open" string 1, and E4 cannot be played there.
        assert_eq!(t.candidates(semi("Fs4"), 2)[0], Fretting { string: 1, fret: 0 });
        assert!(t.candidates(semi("E4"), 2).iter().all(|f| f.string != 1));
        assert_eq!(t.semitones(Fretting { string: 1, fret: 0 }, 2), Some(semi("Fs4")));
        assert_eq!(t.semitones(Fretting { string: 6, fret: 3 }, 0), Some(semi("G2")));
    }

    #[test]
    fn banjo_short_string() {
        let t = standard_tuning("banjo").unwrap();
        assert_eq!(t.strings[4].first_fret, 5);
        // The open fifth string sounds G4 and is tabbed as 0.
        assert_eq!(t.semitones(Fretting { string: 5, fret: 0 }, 0), Some(semi("G4")));
        let on5: Vec<_> = t.candidates(semi("A4"), 0).into_iter().filter(|f| f.string == 5).collect();
        assert_eq!(on5, vec![Fretting { string: 5, fret: 2 }]);
        assert!(t.candidates(semi("F4"), 0).iter().all(|f| f.string != 5));
    }

    #[test]
    fn open_chords_and_scales() {
        let t = standard_tuning("guitar").unwrap();
        // C major chord: C3 E3 G3 C4 E4 → x32010.
        let ev = FretEvent { notes: ["C3", "E3", "G3", "C4", "E4"].iter().map(|s| note(semi(s), None)).collect(), ..Default::default() };
        let r = assign(&t, &[ev], FretPrefs::default());
        let got: Vec<_> = r[0].iter().map(|f| f.map(|f| (f.string, f.fret)).unwrap()).collect();
        assert_eq!(got, vec![(5, 3), (4, 2), (3, 0), (2, 1), (1, 0)]);
        // A melody climbs one string before it jumps up the neck.
        let evs: Vec<FretEvent> = ["E4", "G4", "B4", "E5"].iter().map(|s| FretEvent { notes: vec![note(semi(s), None)], ..Default::default() }).collect();
        let r = assign(&t, &evs, FretPrefs::default());
        assert_eq!(r[1][0], Some(Fretting { string: 1, fret: 3 }), "{r:?}");
        // A scale stays in first position.
        let evs: Vec<FretEvent> = ["G3", "A3", "B3", "C4", "D4"].iter().map(|s| FretEvent { notes: vec![note(semi(s), None)], ..Default::default() }).collect();
        let r = assign(&t, &evs, FretPrefs::default());
        assert!(r.iter().all(|n| n[0].unwrap().fret <= 3), "{r:?}");
    }

    #[test]
    fn forced_strings_and_positions() {
        let t = standard_tuning("guitar").unwrap();
        let ev = FretEvent { notes: vec![note(semi("C4"), Some(3))], ..Default::default() };
        assert_eq!(assign(&t, &[ev], FretPrefs::default())[0][0], Some(Fretting { string: 3, fret: 5 }));
        // #position(7): A4 at fret 10 on string 2 rather than 5 on string 1.
        let ev = FretEvent { notes: vec![note(semi("A4"), None)], position: Some(7), ..Default::default() };
        assert_eq!(assign(&t, &[ev], FretPrefs::default())[0][0], Some(Fretting { string: 2, fret: 10 }));
        // When two notes need the same string, one is left out.
        let ev = FretEvent { notes: vec![note(semi("E2"), None), note(semi("F2"), None)], ..Default::default() };
        let r = assign(&t, &[ev], FretPrefs::default());
        assert_eq!(r[0].iter().filter(|f| f.is_some()).count(), 1);
        // Out of range notes come back as None.
        let ev = FretEvent { notes: vec![note(semi("C2"), None)], ..Default::default() };
        assert_eq!(assign(&t, &[ev], FretPrefs::default())[0][0], None);
    }

    #[test]
    fn held_notes_keep_their_string() {
        let t = standard_tuning("guitar").unwrap();
        // E5 held over E4: only string 1 reaches E5 low on the neck, so E4 goes to string 2.
        let held = |s, k| FretNote { semitones: semi(s), held: true, from: Some((k, STAY)), ..Default::default() };
        let evs = [
            FretEvent { notes: vec![note(semi("E5"), None), note(semi("C4"), None)], ..Default::default() },
            FretEvent { notes: vec![held("E5", 0), note(semi("E4"), None)], ..Default::default() },
        ];
        let r = assign(&t, &evs, FretPrefs::default());
        assert_eq!(r[0][0], r[1][0]);
        assert_ne!(r[1][0].unwrap().string, r[1][1].unwrap().string);
        // Two notes that need string 6: the held one is cut off, not the new one.
        let evs = [
            FretEvent { notes: vec![note(semi("E2"), None)], ..Default::default() },
            FretEvent { notes: vec![held("E2", 0), note(semi("F2"), None)], ..Default::default() },
        ];
        let r = assign(&t, &evs, FretPrefs::default());
        assert_eq!(r[1], vec![None, Some(Fretting { string: 6, fret: 1 })]);
    }
}
