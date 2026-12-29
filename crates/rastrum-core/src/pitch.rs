//! Pitches, intervals, keys and rational durations.

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Div, Mul, Sub};

/// Exact rational number used for musical time (in whole notes).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Frac {
    pub n: i64,
    pub d: i64,
}

fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

impl Default for Frac {
    fn default() -> Frac {
        Frac::ZERO
    }
}

impl Frac {
    pub const ZERO: Frac = Frac { n: 0, d: 1 };
    pub fn new(n: i64, d: i64) -> Frac {
        assert!(d != 0, "zero denominator");
        let g = gcd(n, d);
        let s = if d < 0 { -1 } else { 1 };
        Frac { n: s * n / g, d: s * d / g }
    }
    pub fn int(n: i64) -> Frac {
        Frac { n, d: 1 }
    }
    pub fn f64(self) -> f64 {
        self.n as f64 / self.d as f64
    }
    pub fn is_zero(self) -> bool {
        self.n == 0
    }
    pub fn floor_div(self, other: Frac) -> i64 {
        let q = self / other;
        q.n.div_euclid(q.d)
    }
}

impl Add for Frac {
    type Output = Frac;
    fn add(self, o: Frac) -> Frac {
        Frac::new(self.n * o.d + o.n * self.d, self.d * o.d)
    }
}
impl Sub for Frac {
    type Output = Frac;
    fn sub(self, o: Frac) -> Frac {
        Frac::new(self.n * o.d - o.n * self.d, self.d * o.d)
    }
}
impl Mul for Frac {
    type Output = Frac;
    fn mul(self, o: Frac) -> Frac {
        Frac::new(self.n * o.n, self.d * o.d)
    }
}
impl Div for Frac {
    type Output = Frac;
    fn div(self, o: Frac) -> Frac {
        Frac::new(self.n * o.d, self.d * o.n)
    }
}
impl PartialOrd for Frac {
    fn partial_cmp(&self, o: &Frac) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Frac {
    fn cmp(&self, o: &Frac) -> Ordering {
        (self.n as i128 * o.d as i128).cmp(&(o.n as i128 * self.d as i128))
    }
}
impl fmt::Display for Frac {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.d == 1 { write!(f, "{}", self.n) } else { write!(f, "{}/{}", self.n, self.d) }
    }
}

/// Diatonic step: 0 = C … 6 = B.
pub const STEP_NAMES: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];
const STEP_SEMIS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

/// The most sharps or flats a note can be written with: there are signs for
/// three (♯𝄪, ♭𝄫) and none for four.
pub const MAX_ALTER: i8 = 3;

/// An accidental as it is written after a note's letter: `s` for each sharp,
/// `f` for each flat, `n` for a natural.
pub fn spell_alter(alter: i8) -> String {
    match alter {
        0 => "n".into(),
        a => if a > 0 { "s" } else { "f" }.repeat(a.unsigned_abs() as usize),
    }
}

/// Read a whole accidental: `s`, `ff`, `n`, or the signs themselves (`♯`,
/// `𝄫`, `♮`).
pub fn parse_alter(s: &str) -> Option<i8> {
    if matches!(s, "n" | "♮") {
        return Some(0);
    }
    let first = s.chars().next()?;
    let sum = |one: char, two: char, sign: i8| s.chars().try_fold(0i8, |a, c| a.checked_add(if c == one { sign } else if c == two { 2 * sign } else { return None }));
    let alter = match first {
        's' | 'f' => s.chars().all(|c| c == first).then(|| if first == 's' { 1 } else { -1 } * s.len().min(100) as i8),
        '♯' | '𝄪' => sum('♯', '𝄪', 1),
        '♭' | '𝄫' => sum('♭', '𝄫', -1),
        _ => None,
    }?;
    (alter.abs() <= MAX_ALTER).then_some(alter)
}

/// The accidental of an older file (`#`, `b`, `x`, and `n` among them), as it
/// is written now; `None` if `s` is not one.
pub fn respell_alter(s: &str) -> Option<String> {
    if !s.contains(['#', 'b', 'x']) {
        return None;
    }
    let alter = s.chars().try_fold(0i8, |a, c| {
        a.checked_add(match c {
            '#' | 's' => 1,
            'x' => 2,
            'b' | 'f' => -1,
            'n' => 0,
            _ => return None,
        })
    })?;
    Some(spell_alter(alter))
}

/// Note names in an argument (`"d c# bb"`, `"Eb2 f#4"`) with the accidentals
/// of older files respelled; `None` if there are none.
pub fn respell_names(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut changed = false;
    for word in text.split_inclusive(|c: char| c.is_whitespace() || matches!(c, ',' | '|')) {
        let letter = word.starts_with(|c: char| matches!(c, 'a'..='g' | 'A'..='G'));
        let end = word[letter as usize..].find(|c: char| !matches!(c, '#' | 'b' | 'x' | 'n')).map_or(word.len(), |i| i + letter as usize);
        match respell_alter(&word[letter as usize..end]).filter(|_| letter) {
            Some(new) => {
                changed = true;
                out += &format!("{}{new}{}", &word[..1], &word[end..]);
            }
            None => out += word,
        }
    }
    changed.then_some(out)
}

/// A spelled pitch. Octave numbering is scientific (C4 = middle C).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pitch {
    pub step: u8,
    pub alter: i8,
    pub octave: i8,
}

impl Pitch {
    pub fn new(step: u8, alter: i8, octave: i8) -> Pitch {
        Pitch { step, alter, octave }
    }
    /// Diatonic index: octave * 7 + step.
    pub fn diatonic(self) -> i32 {
        self.octave as i32 * 7 + self.step as i32
    }
    pub fn from_diatonic(d: i32, alter: i8) -> Pitch {
        Pitch { step: d.rem_euclid(7) as u8, alter, octave: d.div_euclid(7) as i8 }
    }
    /// MIDI-style semitone number (C4 = 60).
    pub fn semitones(self) -> i32 {
        (self.octave as i32 + 1) * 12 + STEP_SEMIS[self.step as usize] + self.alter as i32
    }
    pub fn transpose(self, iv: Interval) -> Pitch {
        let d = self.diatonic() + iv.steps;
        let natural = Pitch::from_diatonic(d, 0);
        let target = self.semitones() + iv.semis;
        let alter = target - natural.semitones();
        Pitch { alter: alter as i8, ..natural }
    }
    /// The enharmonic spelling with the fewest accidentals at the nearest
    /// letter (F𝄪 → G, E𝄫 → D, B♯ stays B♯).
    pub fn simplified(self) -> Pitch {
        if self.alter.abs() < 2 {
            return self;
        }
        let dir = self.alter.signum() as i32;
        let other = Pitch::from_diatonic(self.diatonic() + dir, 0);
        let alter = self.semitones() - other.semitones();
        if alter.abs() < self.alter.abs() as i32 { Pitch { alter: alter as i8, ..other } } else { self }
    }
    /// Position on the circle of fifths of this pitch class (C = 0, G = 1, F = -1).
    pub fn fifths(self) -> i32 {
        const F: [i32; 7] = [0, 2, 4, -1, 1, 3, 5];
        F[self.step as usize] + 7 * self.alter as i32
    }
    pub fn name(self) -> String {
        let acc = match self.alter {
            0 => String::new(),
            a => spell_alter(a),
        };
        format!("{}{}{}", STEP_NAMES[self.step as usize].to_ascii_lowercase(), acc, self.octave)
    }
}

/// A spelled interval: diatonic steps plus chromatic semitones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Interval {
    pub steps: i32,
    pub semis: i32,
}

impl Interval {
    pub const UNISON: Interval = Interval { steps: 0, semis: 0 };
    pub const fn new(steps: i32, semis: i32) -> Interval {
        Interval { steps, semis }
    }
    pub fn neg(self) -> Interval {
        Interval { steps: -self.steps, semis: -self.semis }
    }
    pub fn add(self, o: Interval) -> Interval {
        Interval { steps: self.steps + o.steps, semis: self.semis + o.semis }
    }
    pub fn is_unison(self) -> bool {
        self.steps == 0 && self.semis == 0
    }
    /// Interval from `a` up to `b`.
    pub fn between(a: Pitch, b: Pitch) -> Interval {
        Interval { steps: b.diatonic() - a.diatonic(), semis: b.semitones() - a.semitones() }
    }
    /// Parse an interval name: an optional sign, a quality (`P`, `M`, `m`,
    /// `A`, `d`) and a number: `P8`, `-P8`, `M2`, `+m3`, `-M9`.
    pub fn parse(s: &str) -> Option<Interval> {
        let s = s.trim();
        let (down, rest) = match s.strip_prefix('-').or_else(|| s.strip_prefix('−')) {
            Some(r) => (true, r),
            None => (false, s.strip_prefix('+').unwrap_or(s)),
        };
        let mut chars = rest.chars();
        let q = chars.next()?;
        let n: i32 = chars.as_str().parse().ok()?;
        if n < 1 {
            return None;
        }
        let steps = n - 1;
        let simple = steps % 7;
        const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let perfect = matches!(simple, 0 | 3 | 4);
        let base = MAJOR[simple as usize] + 12 * (steps / 7);
        let semis = match (q, perfect) {
            ('P', true) | ('M', false) => base,
            ('m', false) => base - 1,
            ('A', _) => base + 1,
            ('d', true) => base - 1,
            ('d', false) => base - 2,
            _ => return None,
        };
        let iv = Interval { steps, semis };
        Some(if down { iv.neg() } else { iv })
    }
    /// Pure octave shifts only (e.g. guitar, piccolo).
    pub fn octaves(self) -> Option<i32> {
        if self.steps % 7 == 0 && self.semis == self.steps / 7 * 12 { Some(self.steps / 7) } else { None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Major,
    Minor,
    Dorian,
    Phrygian,
    Lydian,
    Mixolydian,
    Locrian,
    /// No key signature (open key / atonal).
    None,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        Some(match s {
            "major" | "maj" | "ionian" => Mode::Major,
            "minor" | "min" | "aeolian" => Mode::Minor,
            "dorian" => Mode::Dorian,
            "phrygian" => Mode::Phrygian,
            "lydian" => Mode::Lydian,
            "mixolydian" => Mode::Mixolydian,
            "locrian" => Mode::Locrian,
            _ => return None,
        })
    }
    fn offset(self) -> i32 {
        match self {
            Mode::Major | Mode::None => 0,
            Mode::Minor => -3,
            Mode::Dorian => -2,
            Mode::Phrygian => -4,
            Mode::Lydian => 1,
            Mode::Mixolydian => -1,
            Mode::Locrian => -5,
        }
    }
}

/// A key signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub tonic: Pitch,
    pub mode: Mode,
}

impl Default for Key {
    fn default() -> Self {
        Key { tonic: Pitch::new(0, 0, 4), mode: Mode::Major }
    }
}

/// Order in which sharps are added to key signatures (F C G D A E B).
pub const SHARP_ORDER: [u8; 7] = [3, 0, 4, 1, 5, 2, 6];
/// Order in which flats are added (B E A D G C F).
pub const FLAT_ORDER: [u8; 7] = [6, 2, 5, 1, 4, 0, 3];

impl Key {
    pub fn open() -> Key {
        Key { tonic: Pitch::new(0, 0, 4), mode: Mode::None }
    }
    /// Number of sharps (positive) or flats (negative).
    pub fn fifths(self) -> i32 {
        if self.mode == Mode::None {
            return 0;
        }
        self.tonic.fifths() + self.mode.offset()
    }
    /// Alteration the key signature applies to a diatonic step.
    pub fn alter_for(self, step: u8) -> i8 {
        let f = self.fifths();
        let mut alter = 0i8;
        // Keys beyond 7 sharps/flats produce double accidentals.
        for i in 0..f.unsigned_abs() as usize {
            let order = if f > 0 { SHARP_ORDER } else { FLAT_ORDER };
            if order[i % 7] == step {
                alter += if f > 0 { 1 } else { -1 };
            }
        }
        alter
    }
    /// Changing from this key to `new` prints cancellation naturals (the new
    /// key has no sharps or flats and this one had some).
    pub fn shows_cancellation(self, new: Key) -> bool {
        new.fifths() == 0 && self.fifths() != 0
    }
    pub fn transpose(self, iv: Interval) -> Key {
        self.transpose_spelled(iv, false).0
    }
    /// Transpose, then respell enharmonically to keep the signature readable:
    /// always beyond seven sharps or flats, and with `fewer` whenever the
    /// other spelling has fewer accidentals (C♯ major → D♭ major). Returns the
    /// key and the respelling (a diminished second, or unison), which notes in
    /// the key must follow.
    pub fn transpose_spelled(self, iv: Interval, fewer: bool) -> (Key, Interval) {
        if self.mode == Mode::None {
            return (self, Interval::UNISON);
        }
        let k = Key { tonic: self.tonic.transpose(iv), mode: self.mode };
        let f = k.fifths();
        // A diminished second up (G♯ → A♭) moves 12 fifths flatwards.
        let limit = if fewer { 6 } else { 7 };
        let respell = if f > limit {
            Interval::new(1, 0)
        } else if f < -limit {
            Interval::new(-1, 0)
        } else {
            Interval::UNISON
        };
        (Key { tonic: k.tonic.transpose(respell), mode: k.mode }, respell)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transpose_major_second() {
        let c = Pitch::new(0, 0, 4);
        let d = c.transpose(Interval::new(1, 2));
        assert_eq!(d, Pitch::new(1, 0, 4));
        let bb = Pitch::new(6, -1, 3);
        assert_eq!(bb.transpose(Interval::new(1, 2)), Pitch::new(0, 0, 4));
        let fs = Pitch::new(3, 1, 4);
        assert_eq!(fs.transpose(Interval::new(1, 2)), Pitch::new(4, 1, 4));
    }
    #[test]
    fn keys() {
        let d_major = Key { tonic: Pitch::new(1, 0, 4), mode: Mode::Major };
        assert_eq!(d_major.fifths(), 2);
        assert_eq!(d_major.alter_for(3), 1);
        assert_eq!(d_major.alter_for(0), 1);
        let g_minor = Key { tonic: Pitch::new(4, 0, 4), mode: Mode::Minor };
        assert_eq!(g_minor.fifths(), -2);
        // Concert Eb major for a Bb instrument becomes F major.
        let eb = Key { tonic: Pitch::new(2, -1, 4), mode: Mode::Major };
        assert_eq!(eb.transpose(Interval::new(1, 2)).fifths(), -1);
    }
    #[test]
    fn respelled_keys() {
        // Concert B major for a B♭ instrument: C♯ major (7♯) or D♭ major (5♭).
        let b = Key { tonic: Pitch::new(6, 0, 4), mode: Mode::Major };
        let up = Interval::new(1, 2);
        assert_eq!(b.transpose_spelled(up, false).0.fifths(), 7);
        let (k, respell) = b.transpose_spelled(up, true);
        assert_eq!(k.fifths(), -5);
        assert_eq!(Pitch::new(0, 1, 4).transpose(respell), Pitch::new(1, -1, 4));
        // F♯ and G♭ have six each: no change.
        let e = Key { tonic: Pitch::new(2, 0, 4), mode: Mode::Major };
        assert_eq!(e.transpose_spelled(up, true).0.fifths(), 6);
    }
    #[test]
    fn written_accidentals() {
        for (s, a) in [("s", 1), ("ss", 2), ("sss", 3), ("f", -1), ("ff", -2), ("fff", -3), ("n", 0), ("♯", 1), ("𝄫", -2), ("♯𝄪", 3)] {
            assert_eq!(parse_alter(s), Some(a), "{s}");
        }
        for s in ["", "ssss", "ffff", "sf", "#", "b", "x", "bb", "sn"] {
            assert_eq!(parse_alter(s), None, "{s}");
        }
        assert_eq!(Pitch::new(3, 2, 4).name(), "fss4");
        assert_eq!(respell_names("d c# bb | eb f g a"), Some("d cs bf | ef f g a".into()));
        assert_eq!(respell_names("Eb2, F#3 bbb1 fx"), Some("Ef2, Fs3 bff1 fss".into()));
        assert_eq!(respell_names("d cs bf | b"), None);
    }
    #[test]
    fn simplified() {
        assert_eq!(Pitch::new(3, 2, 4).simplified(), Pitch::new(4, 0, 4));
        assert_eq!(Pitch::new(2, -2, 4).simplified(), Pitch::new(1, 0, 4));
        assert_eq!(Pitch::new(0, -2, 4).simplified(), Pitch::new(6, -1, 3));
        assert_eq!(Pitch::new(3, 3, 4).simplified(), Pitch::new(4, 1, 4));
        assert_eq!(Pitch::new(6, 1, 4).simplified(), Pitch::new(6, 1, 4));
    }
    #[test]
    fn frac() {
        assert_eq!(Frac::new(1, 4) + Frac::new(1, 8), Frac::new(3, 8));
        assert!(Frac::new(1, 3) < Frac::new(1, 2));
    }
}
