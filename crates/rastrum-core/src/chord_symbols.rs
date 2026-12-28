//! Chord symbols: what the text of a `#chords[ … ]` symbol means, and how it
//! is drawn.
//!
//! A symbol is read once into a [`Symbol`] (root, quality, intervals,
//! alterations, added and omitted notes, bass note, polychord, mode, pedal,
//! root only, no chord). The `chords` style then decides how each part is
//! shown, and [`render`] lays it out as a small tree of pieces: text, music
//! font glyphs (accidentals, the diminished circle, the major seventh
//! triangle), superscripts and subscripts, stacked alterations, tall
//! parentheses and fractions. The tree becomes Typst markup that calls a few
//! helpers of the Rastrum package (`cs-raise`, `cs-stack`, `cs-tall`,
//! `cs-frac`, `cs-glyph`), so the host typesets the symbol in the chord font
//! with real typography; the engraver keeps an estimate of its size for
//! spacing and collisions.
//!
//! Text the reader does not understand is shown as it is written, with `b`
//! and `#` after a root as ♭ and ♯, as before.

use crate::ast::SymbolKind;
use crate::glyphs::glyph;
use crate::pitch::{Interval, Key, Pitch};
use crate::render::text_width;
use crate::style::ChordStyle;

// ── the symbol ──────────────────────────────────────────────────────────

/// A note name: diatonic step (0 = C … 6 = B) and alteration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub step: u8,
    pub alter: i8,
}

impl Note {
    fn pitch(self) -> Pitch {
        Pitch::new(self.step, self.alter, 4)
    }
    fn from_pitch(p: Pitch) -> Note {
        Note { step: p.step, alter: p.alter }
    }
    fn semis(self) -> i32 {
        self.pitch().semitones().rem_euclid(12)
    }
    /// The input spelling (`Bb`, `F#`).
    fn source(self) -> String {
        let acc = match self.alter {
            -2 => "bb",
            -1 => "b",
            1 => "#",
            2 => "x",
            _ => "",
        };
        format!("{}{}", crate::pitch::STEP_NAMES[self.step as usize], acc)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Major,
    Minor,
    Diminished,
    HalfDiminished,
    Augmented,
    /// Root and fifth only (`C5`).
    Power,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seventh {
    None,
    /// The minor seventh of dominant and minor seventh chords.
    Minor,
    Major,
    /// The diminished seventh (`dim7`).
    Diminished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sus {
    None,
    Four,
    Two,
    Both,
}

/// An alteration or added note: `♭9` is (-1, 9); an unaltered `9` is (0, 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Degree {
    pub alter: i8,
    pub degree: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chord {
    pub root: Note,
    pub quality: Quality,
    pub seventh: Seventh,
    /// The highest stacked interval: 7, 9, 11 or 13 (0: none).
    pub top: u8,
    pub six: bool,
    pub sus: Sus,
    pub alterations: Vec<Degree>,
    /// Notes written with `add`.
    pub adds: Vec<Degree>,
    pub omits: Vec<u8>,
    /// Written `alt`.
    pub alt: bool,
    pub bass: Option<Note>,
    /// The ♭5 of a diminished or half-diminished chord, shown as an
    /// alteration (`Abm♭5`): never in parentheses on its own.
    implied_flat5: bool,
}

impl Chord {
    /// The major triad on `root`.
    pub(crate) fn major(root: Note) -> Chord {
        Chord { root, quality: Quality::Major, seventh: Seventh::None, top: 0, six: false, sus: Sus::None, alterations: vec![], adds: vec![], omits: vec![], alt: false, bass: None, implied_flat5: false }
    }
    fn six_nine(&self) -> bool {
        self.six && self.seventh == Seventh::None && self.top == 9
    }
    /// The same chord with another bass note (or none): for "the same chord
    /// over a new bass".
    pub(crate) fn without_bass(&self) -> Chord {
        Chord { bass: None, ..self.clone() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeName {
    Ionian,
    Dorian,
    Phrygian,
    Lydian,
    Mixolydian,
    Aeolian,
    Locrian,
    LydianDominant,
    MelodicMinor,
    HarmonicMinor,
    WholeTone,
}

impl ModeName {
    /// Abbreviation in title case, and whether it is a scale (not a mode).
    fn abbreviation(self) -> (&'static str, bool) {
        match self {
            ModeName::Ionian => ("Ion.", false),
            ModeName::Dorian => ("Dor.", false),
            ModeName::Phrygian => ("Phryg.", false),
            ModeName::Lydian => ("Lyd.", false),
            ModeName::Mixolydian => ("Mixo.", false),
            ModeName::Aeolian => ("Aeol.", false),
            ModeName::Locrian => ("Loc.", false),
            ModeName::LydianDominant => ("Lyd. Dom.", false),
            ModeName::MelodicMinor => ("Mel. Min.", true),
            ModeName::HarmonicMinor => ("Harm. Min.", true),
            ModeName::WholeTone => ("Wh. Tone", true),
        }
    }
    fn parse(s: &str) -> Option<ModeName> {
        let k: String = s.chars().filter(|c| !matches!(c, ' ' | '.' | '-' | '_')).flat_map(char::to_lowercase).collect();
        Some(match k.as_str() {
            "ionian" | "ion" => ModeName::Ionian,
            "dorian" | "dor" => ModeName::Dorian,
            "phrygian" | "phryg" | "phr" => ModeName::Phrygian,
            "lydian" | "lyd" => ModeName::Lydian,
            "mixolydian" | "mixo" | "mix" => ModeName::Mixolydian,
            "aeolian" | "aeol" => ModeName::Aeolian,
            "locrian" | "loc" => ModeName::Locrian,
            "lydiandominant" | "lyddom" => ModeName::LydianDominant,
            "melodicminor" | "melmin" => ModeName::MelodicMinor,
            "harmonicminor" | "harmmin" | "harmin" => ModeName::HarmonicMinor,
            "wholetone" | "whtone" => ModeName::WholeTone,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Chord(Chord),
    /// One chord over another (`D|C`).
    Poly(Chord, Chord),
    /// A pedal note (`F ped`).
    Pedal(Note),
    /// A root without a chord (`G bass`).
    RootOnly(Note),
    /// A mode or scale (`C dorian`).
    Modal(Note, ModeName),
    /// `N.C.`
    NoChord,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    pub kind: Kind,
    /// Written in parentheses: an optional chord.
    pub parens: bool,
}

// ── reading ─────────────────────────────────────────────────────────────

fn parse_note(c: &[char], i: &mut usize) -> Option<Note> {
    let step = match c.get(*i)? {
        'C' => 0,
        'D' => 1,
        'E' => 2,
        'F' => 3,
        'G' => 4,
        'A' => 5,
        'B' => 6,
        _ => return None,
    };
    *i += 1;
    let mut alter = 0i8;
    loop {
        let rest: String = c[*i..].iter().collect();
        // `Cbass`: the word, not a flat.
        if rest.starts_with("bass") {
            break;
        }
        match c.get(*i) {
            Some('b' | '♭') => alter -= 1,
            Some('#' | '♯') => alter += 1,
            Some('x' | '𝄪') => alter += 2,
            Some('𝄫') => alter -= 2,
            _ => break,
        }
        *i += 1;
    }
    (alter.abs() <= 2).then_some(Note { step, alter })
}

/// A whole note name and nothing else.
fn note_only(s: &str) -> Option<Note> {
    let c: Vec<char> = s.trim().chars().collect();
    let mut i = 0;
    let n = parse_note(&c, &mut i)?;
    (i == c.len()).then_some(n)
}

/// Read a chord symbol. `None`: not a chord symbol Rastrum understands (it
/// is then shown as written).
pub fn parse(text: &str) -> Option<Symbol> {
    let t = text.trim();
    let (inner, parens) = match t.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        Some(r) if balanced(r) => (r.trim(), true),
        _ => (t, false),
    };
    let kind = parse_kind(inner)?;
    Some(Symbol { kind, parens })
}

fn balanced(s: &str) -> bool {
    let mut d = 0i32;
    for c in s.chars() {
        match c {
            '(' => d += 1,
            ')' => {
                d -= 1;
                if d < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    d == 0
}

fn parse_kind(s: &str) -> Option<Kind> {
    if matches!(s, "N.C." | "N.C" | "NC" | "n.c.") {
        return Some(Kind::NoChord);
    }
    if let Some((a, b)) = s.split_once('|') {
        return Some(Kind::Poly(parse_chord(a.trim())?, parse_chord(b.trim())?));
    }
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let root = parse_note(&c, &mut i)?;
    let rest: String = c[i..].iter().collect();
    let word = rest.trim().to_lowercase();
    match word.as_str() {
        "ped" | "ped." | "pedal" => return Some(Kind::Pedal(root)),
        "bass" | "only" | "root" => return Some(Kind::RootOnly(root)),
        _ => {}
    }
    if !word.is_empty() {
        if let Some(m) = ModeName::parse(&word) {
            return Some(Kind::Modal(root, m));
        }
    }
    Some(Kind::Chord(parse_chord(s)?))
}

fn parse_chord(s: &str) -> Option<Chord> {
    // A bass note after the last `/` that names a note (`6/9` does not).
    let (body, bass) = match s.rfind('/') {
        Some(at) => match note_only(&s[at + 1..]) {
            Some(n) => (&s[..at], Some(n)),
            None => (s, None),
        },
        None => (s, None),
    };
    let c: Vec<char> = body.trim().chars().collect();
    let mut i = 0;
    let root = parse_note(&c, &mut i)?;
    let mut ch = Chord::major(root);
    ch.bass = bass;
    let mut p = Reader { c, i, depth: 0 };
    let mut first = true;
    let mut seen_quality = false;
    while p.skip() {
        if p.eat("(") {
            p.depth += 1;
            continue;
        }
        if p.eat(")") {
            p.depth -= 1;
            continue;
        }
        if p.eat_ci("alt") {
            p.eat(".");
            ch.alt = true;
        } else if p.eat_ci("omit") || p.eat_ci("no") {
            ch.omits.push(p.number()?);
        } else if p.eat_ci("add") {
            let d = p.degree()?;
            ch.adds.push(d);
        } else if p.eat_ci("sus") {
            ch.sus = if p.eat("24") || p.eat("42") {
                Sus::Both
            } else if p.eat("2") {
                Sus::Two
            } else {
                p.eat("4");
                Sus::Four
            };
        } else if p.eat_ci("dim") || p.eat("°") || p.eat("º") || (p.peek() == Some('o') && p.eat("o")) {
            p.eat(".");
            ch.quality = Quality::Diminished;
            if p.eat("7") {
                ch.seventh = Seventh::Diminished;
                ch.top = 7;
            }
            seen_quality = true;
        } else if p.eat("ø") || p.eat("Ø") || (first && p.eat("h")) {
            ch.quality = Quality::HalfDiminished;
            ch.seventh = Seventh::Minor;
            ch.top = 7;
            p.eat("7");
            seen_quality = true;
        } else if p.eat_ci("aug") {
            ch.quality = Quality::Augmented;
            seen_quality = true;
        } else if p.eat("MI") || p.eat("min") || p.eat("mi") || (p.peek() == Some('m') && !p.at("maj") && !p.at("ma") && p.eat("m")) {
            ch.quality = Quality::Minor;
            seen_quality = true;
        } else if let Some(triangle) = p.major_mark() {
            match p.peek_number() {
                Some(n @ (7 | 9 | 11 | 13)) => {
                    p.number();
                    ch.seventh = Seventh::Major;
                    ch.top = ch.top.max(n);
                }
                _ if triangle => {
                    ch.seventh = Seventh::Major;
                    ch.top = ch.top.max(7);
                }
                _ => {}
            }
        } else if first && !seen_quality && (p.eat("-") || p.eat("−") || p.eat("–")) {
            ch.quality = Quality::Minor;
            seen_quality = true;
        } else if first && p.at("+") && !matches!(p.peek_number_after(1), Some(9 | 11 | 13)) {
            p.eat("+");
            p.eat("5");
            ch.quality = Quality::Augmented;
            seen_quality = true;
        } else if p.eat("6/9") || p.eat("69") {
            ch.six = true;
            ch.top = ch.top.max(9);
        } else if p.at_accidental() {
            let d = p.degree()?;
            ch.alterations.push(d);
        } else if let Some(n) = p.number() {
            match n {
                5 if ch.quality == Quality::Major && ch.seventh == Seventh::None && !ch.six && p.done() => ch.quality = Quality::Power,
                6 => {
                    ch.six = true;
                    if p.eat("/9") {
                        ch.top = 9;
                    }
                }
                7 => {
                    if ch.seventh == Seventh::None {
                        ch.seventh = if ch.quality == Quality::Diminished { Seventh::Diminished } else { Seventh::Minor };
                    }
                    ch.top = ch.top.max(7);
                }
                9 | 11 | 13 if p.depth > 0 && ch.seventh != Seventh::None => ch.alterations.push(Degree { alter: 0, degree: n }),
                9 | 11 | 13 => {
                    if ch.seventh == Seventh::None && !ch.six {
                        ch.seventh = if ch.quality == Quality::Diminished { Seventh::Diminished } else { Seventh::Minor };
                    }
                    ch.top = ch.top.max(n);
                }
                2 => ch.sus = Sus::Two,
                4 => ch.sus = Sus::Four,
                _ => return None,
            }
        } else {
            return None;
        }
        first = false;
    }
    normalize(&mut ch);
    Some(ch)
}

struct Reader {
    c: Vec<char>,
    i: usize,
    depth: i32,
}

impl Reader {
    /// Skip separators; false at the end.
    fn skip(&mut self) -> bool {
        while matches!(self.c.get(self.i), Some(' ' | ',')) {
            self.i += 1;
        }
        self.i < self.c.len()
    }
    fn done(&self) -> bool {
        self.c[self.i..].iter().all(|c| matches!(c, ' ' | ',' | ')'))
    }
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn at(&self, w: &str) -> bool {
        let w: Vec<char> = w.chars().collect();
        self.c[self.i..].starts_with(&w)
    }
    fn eat(&mut self, w: &str) -> bool {
        if self.at(w) {
            self.i += w.chars().count();
            true
        } else {
            false
        }
    }
    fn eat_ci(&mut self, w: &str) -> bool {
        let n = w.chars().count();
        let got: String = self.c[self.i..].iter().take(n).collect();
        if got.to_lowercase() == w {
            self.i += n;
            true
        } else {
            false
        }
    }
    /// A major-seventh mark (`maj`, `Maj`, `MA`, `ma`, `M`, `Δ`, `^`):
    /// whether it was a triangle (which means maj7 on its own).
    fn major_mark(&mut self) -> Option<bool> {
        for w in ["Δ", "△", "∆", "^"] {
            if self.eat(w) {
                return Some(true);
            }
        }
        for w in ["maj", "Maj", "MAJ", "MA", "Ma", "ma", "M"] {
            if self.eat(w) {
                return Some(false);
            }
        }
        None
    }
    fn at_accidental(&self) -> bool {
        matches!(self.peek(), Some('b' | '♭' | '#' | '♯' | '+' | '-' | '−' | '♮')) && self.peek_number_after(1).is_some()
    }
    fn peek_number_after(&self, k: usize) -> Option<u8> {
        let mut r = Reader { c: self.c.clone(), i: self.i + k, depth: 0 };
        r.number()
    }
    fn peek_number(&self) -> Option<u8> {
        self.peek_number_after(0)
    }
    /// An interval number: 2 … 13.
    fn number(&mut self) -> Option<u8> {
        for (w, n) in [("13", 13), ("11", 11), ("9", 9), ("7", 7), ("6", 6), ("5", 5), ("4", 4), ("3", 3), ("2", 2)] {
            if self.eat(w) {
                return Some(n);
            }
        }
        None
    }
    /// An optional accidental and an interval number.
    fn degree(&mut self) -> Option<Degree> {
        let alter = match self.peek() {
            Some('b' | '♭' | '-' | '−') => -1,
            Some('#' | '♯' | '+') => 1,
            Some('♮') => 0,
            _ => 2,
        };
        if alter != 2 {
            self.i += 1;
        }
        let degree = self.number()?;
        Some(Degree { alter: if alter == 2 { 0 } else { alter }, degree })
    }
}

/// Recognise qualities spelled as alterations: `m7b5` is half-diminished,
/// `mb5` diminished, `C7#5` augmented; `6add9` is a 6/9 chord.
fn normalize(ch: &mut Chord) {
    let flat5 = Degree { alter: -1, degree: 5 };
    let sharp5 = Degree { alter: 1, degree: 5 };
    if ch.quality == Quality::Minor && ch.alterations.contains(&flat5) {
        if ch.seventh == Seventh::Minor {
            ch.quality = Quality::HalfDiminished;
            ch.alterations.retain(|d| *d != flat5);
        } else if ch.seventh == Seventh::None && !ch.six {
            ch.quality = Quality::Diminished;
            ch.alterations.retain(|d| *d != flat5);
        }
    }
    if ch.quality == Quality::Major && ch.alterations == [sharp5] {
        ch.quality = Quality::Augmented;
        ch.alterations.clear();
    }
    if ch.quality == Quality::Augmented {
        ch.alterations.retain(|d| *d != sharp5);
    }
    let add9 = Degree { alter: 0, degree: 9 };
    if ch.six && ch.seventh == Seventh::None && ch.adds.contains(&add9) {
        ch.adds.retain(|d| *d != add9);
        ch.top = 9;
    }
    if ch.quality == Quality::HalfDiminished && ch.top < 7 {
        ch.top = 7;
    }
    ch.alterations.sort_by_key(|d| (d.degree, d.alter));
    ch.alterations.dedup();
}

// ── transposition ───────────────────────────────────────────────────────

/// Is a single accidental uncommon on this letter (B♯, C♭, E♯, F♭)?
fn uncommon(n: Note) -> bool {
    matches!((n.step, n.alter), (6, 1) | (0, -1) | (2, 1) | (3, -1))
}

fn respell(n: Note, spelling: &str) -> Note {
    let mut p = n.pitch();
    if spelling != "all" && p.alter.abs() >= 2 {
        p = p.simplified();
    }
    let mut n = Note::from_pitch(p);
    if spelling == "no-double-uncommon" && uncommon(n) {
        n = Note::from_pitch(Pitch::from_diatonic(n.pitch().diatonic() + n.alter as i32, 0));
    }
    n
}

/// The other spelling of a note with one accidental (D♯ ↔ E♭).
fn enharmonic(n: Note) -> Option<Note> {
    if n.alter == 0 {
        return None;
    }
    let p = n.pitch();
    let other = Pitch::from_diatonic(p.diatonic() + n.alter as i32, 0);
    let alter = p.semitones() - other.semitones();
    (alter.abs() <= 1).then(|| Note { step: other.step, alter: alter as i8 })
}

/// A simple interval from root up to bass: perfect, major or minor.
fn simple_interval(root: Note, bass: Note) -> bool {
    let steps = (bass.step as i32 - root.step as i32).rem_euclid(7);
    let semis = (bass.semis() - root.semis()).rem_euclid(12);
    const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let d = semis - MAJOR[steps as usize];
    let d = if d > 6 { d - 12 } else if d < -6 { d + 12 } else { d };
    if matches!(steps, 0 | 3 | 4) { d == 0 } else { d == 0 || d == -1 }
}

fn transpose_chord(ch: &Chord, iv: Interval, st: &ChordStyle) -> Chord {
    let t = |n: Note| respell(Note::from_pitch(n.pitch().transpose(iv)), &st.transposed_roots);
    let mut out = ch.clone();
    out.root = t(ch.root);
    out.bass = ch.bass.map(t);
    if let (Some(b), true) = (out.bass, st.bass_interval == "simpler" && st.transposed_roots != "all") {
        if !simple_interval(out.root, b) {
            if let Some(r) = enharmonic(out.root).filter(|r| simple_interval(*r, b)) {
                out.root = r;
            } else if let Some(nb) = enharmonic(b).filter(|nb| simple_interval(out.root, *nb)) {
                out.bass = Some(nb);
            }
        }
    }
    out
}

/// Transpose a chord symbol's text by `iv` (to written pitch, or to a capo's
/// shapes). Text that is not a chord symbol is returned unchanged.
pub fn transpose(text: &str, iv: Interval, st: &ChordStyle) -> String {
    if iv.semis.rem_euclid(12) == 0 && iv.steps.rem_euclid(7) == 0 {
        return text.to_string();
    }
    let Some(sym) = parse(text) else { return text.to_string() };
    let t = |n: Note| respell(Note::from_pitch(n.pitch().transpose(iv)), &st.transposed_roots);
    let kind = match &sym.kind {
        Kind::Chord(c) => Kind::Chord(transpose_chord(c, iv, st)),
        Kind::Poly(a, b) => Kind::Poly(transpose_chord(a, iv, st), transpose_chord(b, iv, st)),
        Kind::Pedal(n) => Kind::Pedal(t(*n)),
        Kind::RootOnly(n) => Kind::RootOnly(t(*n)),
        Kind::Modal(n, m) => Kind::Modal(t(*n), *m),
        Kind::NoChord => Kind::NoChord,
    };
    source(&Symbol { kind, parens: sym.parens })
}

/// A symbol written back as input text, in Rastrum's own spelling.
pub fn source(sym: &Symbol) -> String {
    let body = match &sym.kind {
        Kind::Chord(c) => chord_source(c),
        Kind::Poly(a, b) => format!("{}|{}", chord_source(a), chord_source(b)),
        Kind::Pedal(n) => format!("{} ped", n.source()),
        Kind::RootOnly(n) => format!("{} bass", n.source()),
        Kind::Modal(n, m) => format!("{} {}", n.source(), m.abbreviation().0.replace(['.', ' '], "").to_lowercase()),
        Kind::NoChord => "N.C.".into(),
    };
    if sym.parens { format!("({body})") } else { body }
}

fn degree_source(d: Degree) -> String {
    let a = match d.alter {
        -1 => "b",
        1 => "#",
        _ => "",
    };
    format!("{a}{}", d.degree)
}

fn chord_source(c: &Chord) -> String {
    let mut s = c.root.source();
    match c.quality {
        Quality::Minor => s.push('m'),
        Quality::Diminished => s.push_str("dim"),
        Quality::HalfDiminished => s.push('ø'),
        Quality::Augmented => s.push_str("aug"),
        Quality::Power => s.push('5'),
        Quality::Major => {}
    }
    if c.six {
        s.push('6');
        if c.six_nine() {
            s.push_str("/9");
        }
    }
    match c.seventh {
        Seventh::None => {}
        Seventh::Major => s.push_str(&format!("maj{}", c.top.max(7))),
        Seventh::Minor if c.quality == Quality::HalfDiminished => {
            if c.top > 7 {
                s.push_str(&c.top.to_string());
            }
        }
        _ => s.push_str(&c.top.max(7).to_string()),
    }
    match c.sus {
        Sus::None => {}
        Sus::Four => s.push_str("sus4"),
        Sus::Two => s.push_str("sus2"),
        Sus::Both => s.push_str("sus24"),
    }
    if c.alt {
        s.push_str("alt");
    }
    if !c.alterations.is_empty() {
        s.push('(');
        s.push_str(&c.alterations.iter().map(|d| degree_source(*d)).collect::<Vec<_>>().join(","));
        s.push(')');
    }
    for a in &c.adds {
        s.push_str(&format!("add{}", degree_source(*a)));
    }
    for o in &c.omits {
        s.push_str(&format!("omit{o}"));
    }
    if let Some(b) = c.bass {
        s.push('/');
        s.push_str(&b.source());
    }
    s
}

/// The chord of `text` without its bass note, if it has one: for showing
/// only the new bass of a repeated chord.
pub fn same_but_bass(a: &str, b: &str) -> bool {
    match (parse(a), parse(b)) {
        (Some(Symbol { kind: Kind::Chord(x), .. }), Some(Symbol { kind: Kind::Chord(y), .. })) => y.bass.is_some() && x.without_bass() == y.without_bass() && x.bass != y.bass,
        _ => false,
    }
}

// ── drawing ─────────────────────────────────────────────────────────────

/// Cap height of the chord font, in em (Noto Serif's; most text fonts are
/// within a few percent).
pub(crate) const CAP: f64 = 0.714;
/// Music font staff spaces per em of text: SMuFL's chord symbol glyphs
/// are drawn for a text of the same point size, one em being four spaces.
const GLYPH_EM: f64 = 0.25;

/// A piece of a drawn chord symbol. Lengths are in em of the chord size.
#[derive(Clone, Debug)]
pub(crate) enum Node {
    Text(String),
    /// Upper case letters drawn smaller: small capitals in any font.
    Caps(String),
    Italic(Vec<Node>),
    Glyph(&'static str),
    /// Pieces raised by `dy` (negative: lowered) at `scale`.
    Raise { dy: f64, scale: f64, body: Vec<Node> },
    /// Lines stacked from the top down at `scale`, the lowest baseline at
    /// `bottom`, `gap` apart, left aligned or centred.
    Stack { bottom: f64, gap: f64, scale: f64, center: bool, lines: Vec<Vec<Node>> },
    /// A parenthesis or slash stretched from `bottom` to `top`.
    Tall { ch: char, bottom: f64, top: f64 },
    Space(f64),
    /// Pieces drawn from here with their baseline `dy` lower, taking no width.
    Under { dy: f64, body: Vec<Node> },
    /// One part over another, centred, with a rule of `rule` thickness
    /// (0: none), the lower part's baseline at `base`.
    Frac { top: Vec<Node>, bottom: Vec<Node>, rule: f64, gap: f64, base: f64 },
}

/// Width, top and bottom of pieces, in em of the chord size (y up).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Box3 {
    pub w: f64,
    pub top: f64,
    pub bottom: f64,
}

pub(crate) fn measure(nodes: &[Node], scale: f64) -> Box3 {
    let mut b = Box3 { w: 0.0, top: 0.0, bottom: 0.0 };
    let mut grow = |w: f64, top: f64, bottom: f64| {
        b.w += w;
        b.top = b.top.max(top);
        b.bottom = b.bottom.min(bottom);
    };
    for n in nodes {
        match n {
            Node::Text(s) => grow(text_width(s, scale, false), CAP * scale, 0.0),
            Node::Caps(s) => grow(text_width(s, scale * 0.8, false), CAP * scale * 0.8, 0.0),
            Node::Italic(body) => {
                let m = measure(body, scale);
                grow(m.w, m.top, m.bottom);
            }
            Node::Glyph(g) => {
                let d = glyph(g);
                grow(d.advance * GLYPH_EM * scale, d.bbox[3] * GLYPH_EM * scale, (d.bbox[1] * GLYPH_EM * scale).min(0.0));
            }
            Node::Raise { dy, scale: s, body } => {
                let m = measure(body, scale * s);
                grow(m.w, dy + m.top, dy + m.bottom);
            }
            Node::Stack { bottom, gap, scale: s, lines, .. } => {
                let w = lines.iter().map(|l| measure(l, scale * s).w).fold(0.0, f64::max);
                let h = lines.len() as f64 * CAP * scale * s + (lines.len() as f64 - 1.0).max(0.0) * gap;
                grow(w, bottom + h, *bottom);
            }
            Node::Tall { ch, bottom, top } => grow(if *ch == '/' { 0.3 } else { 0.35 }, *top, *bottom),
            Node::Space(w) => grow(*w, 0.0, 0.0),
            Node::Under { dy, body } => {
                let m = measure(body, scale);
                grow(0.0, m.top - dy, m.bottom - dy);
            }
            Node::Frac { top, bottom, rule, gap, base } => {
                let (t, l) = (measure(top, scale), measure(bottom, scale));
                let h = t.top - t.bottom + l.top - l.bottom + 2.0 * gap + rule;
                grow(t.w.max(l.w) + 0.1, base + l.bottom + h, base + l.bottom);
            }
        }
    }
    b
}

fn quote(s: &str) -> String {
    format!("#\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn num(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { "0".into() } else { format!("{r}") }
}

/// Typst markup for pieces drawn at `scale` (spaces are in em of the
/// chord size, so they are divided by the scale they are drawn at).
pub(crate) fn emit(nodes: &[Node], scale: f64, out: &mut String) {
    for n in nodes {
        match n {
            Node::Text(s) => out.push_str(&quote(s)),
            Node::Caps(s) => {
                out.push_str("#text(size: 0.8em)[");
                out.push_str(&quote(&s.to_uppercase()));
                out.push(']');
            }
            Node::Italic(body) => {
                out.push_str("#text(style: \"italic\")[");
                emit(body, scale, out);
                out.push(']');
            }
            Node::Glyph(g) => out.push_str(&format!("#cs-glyph(\"{g}\")")),
            Node::Raise { dy, scale: s, body } => {
                out.push_str(&format!("#cs-raise({}, {})[", num(*dy), num(*s)));
                emit(body, scale * s, out);
                out.push(']');
            }
            Node::Stack { bottom, gap, scale: s, center, lines } => {
                out.push_str(&format!("#cs-stack({}, {}, {}, {})", num(*bottom), num(*gap), num(*s), if *center { "center" } else { "left" }));
                for l in lines {
                    out.push('[');
                    emit(l, scale * s, out);
                    out.push(']');
                }
            }
            Node::Tall { ch, bottom, top } => out.push_str(&format!("#cs-tall(\"{ch}\", {}, {})", num(*bottom), num(*top))),
            Node::Space(w) => out.push_str(&format!("#h({}em)", num(w / scale))),
            Node::Under { dy, body } => {
                out.push_str(&format!("#cs-under({})[", num(dy / scale)));
                emit(body, scale, out);
                out.push(']');
            }
            Node::Frac { top, bottom, rule, gap, base } => {
                out.push_str(&format!("#cs-frac({}, {}, {})[", num(*rule), num(*gap), num(*base)));
                emit(top, scale, out);
                out.push_str("][");
                emit(bottom, scale, out);
                out.push(']');
            }
        }
    }
}

/// The text of pieces, for plain output (standalone SVG).
pub(crate) fn plain(nodes: &[Node], out: &mut String) {
    let mut under = vec![];
    for n in nodes {
        match n {
            Node::Text(s) => out.push_str(s),
            Node::Caps(s) => out.push_str(&s.to_uppercase()),
            Node::Italic(b) | Node::Raise { body: b, .. } => plain(b, out),
            Node::Glyph(g) => out.push_str(match *g {
                "csymAccidentalFlat" => "♭",
                "csymAccidentalSharp" => "♯",
                "csymAccidentalNatural" => "♮",
                "csymAccidentalDoubleFlat" => "𝄫",
                "csymAccidentalDoubleSharp" => "𝄪",
                "csymDiminished" => "°",
                "csymHalfDiminished" => "ø",
                "csymAugmented" => "+",
                "csymMajorSeventh" => "Δ",
                "csymMinor" => "−",
                _ => "",
            }),
            Node::Stack { lines, .. } => {
                for (i, l) in lines.iter().rev().enumerate() {
                    // Lowest first: in reading order.
                    if i > 0 {
                        out.push(' ');
                    }
                    plain(l, out);
                }
            }
            Node::Tall { ch, .. } => out.push(*ch),
            Node::Space(w) if *w >= 0.1 => out.push(' '),
            Node::Space(_) => {}
            Node::Under { body, .. } => {
                // In reading order it comes after what it is under.
                let mut below = String::new();
                plain(body, &mut below);
                under.push(below);
            }
            Node::Frac { top, bottom, .. } => {
                plain(top, out);
                out.push('/');
                plain(bottom, out);
            }
        }
    }
    for u in under {
        out.push(' ');
        out.push_str(&u);
    }
}

pub(crate) fn glyphs_used(nodes: &[Node], out: &mut Vec<&'static str>) {
    for n in nodes {
        match n {
            Node::Glyph(g) => {
                if !out.contains(g) {
                    out.push(g)
                }
            }
            Node::Italic(b) | Node::Raise { body: b, .. } | Node::Under { body: b, .. } => glyphs_used(b, out),
            Node::Stack { lines, .. } => lines.iter().for_each(|l| glyphs_used(l, out)),
            Node::Frac { top, bottom, .. } => {
                glyphs_used(top, out);
                glyphs_used(bottom, out);
            }
            _ => {}
        }
    }
}

/// A drawn chord symbol, Roman numeral or column of figured bass: Typst markup, its plain text, and its estimated
/// size in em of the chord size (width; top and bottom from the baseline,
/// y up).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub markup: String,
    pub plain: String,
    pub width: f64,
    pub top: f64,
    pub bottom: f64,
    /// The music font glyphs the markup uses (`cs-glyph`).
    pub glyphs: Vec<&'static str>,
    /// The width of the root alone, for centring a symbol above another; of a
    /// numeral or figures, that of what stands at the note.
    pub root_width: f64,
    pub kind: SymbolKind,
    /// What hangs left of the note: a numeral's key, a figure's accidental.
    pub lead: f64,
    /// The rows of figured bass, which are drawn as glyphs rather than text.
    pub rows: Vec<crate::figured_bass::Row>,
}

impl Drawn {
    /// Pieces of a numeral or figured bass that are only text.
    pub(crate) fn of(kind: SymbolKind, nodes: &[Node]) -> Drawn {
        let m = measure(nodes, 1.0);
        let (mut markup, mut text) = (String::new(), String::new());
        emit(nodes, 1.0, &mut markup);
        plain(nodes, &mut text);
        Drawn { markup, plain: text, width: m.w, top: m.top, bottom: m.bottom, root_width: m.w, kind, ..Drawn::default() }
    }
}

/// What the symbol needs to know about where it is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
    /// The key, for Nashville numbers.
    pub key: Option<Key>,
    /// The same chord as the one before, over a new bass: show only the bass.
    pub bass_only: bool,
    /// A capo chord symbol (italics, parentheses or smaller).
    pub capo: bool,
}

/// Where a piece sits: on the baseline, raised or lowered.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pos {
    Base,
    Sup,
    Sub,
}

fn pos(s: &str) -> Pos {
    match s {
        "superscript" => Pos::Sup,
        "subscript" => Pos::Sub,
        _ => Pos::Base,
    }
}

struct Ink<'a> {
    st: &'a ChordStyle,
    /// The chord size in staff spaces, to turn the style's spaces into em.
    size: f64,
}

/// The pieces of a chord in order, each with its position.
type Segs = Vec<(Pos, Vec<Node>)>;

impl Ink<'_> {
    fn em(&self, spaces: f64) -> f64 {
        spaces / self.size
    }

    fn accidental(&self, alter: i8) -> Vec<Node> {
        let g = match alter {
            -2 => "csymAccidentalDoubleFlat",
            -1 => "csymAccidentalFlat",
            1 => "csymAccidentalSharp",
            2 => "csymAccidentalDoubleSharp",
            _ => return vec![],
        };
        vec![Node::Glyph(g)]
    }

    /// The root (or bass) note's name, with its accidental at its position.
    fn root(&self, n: Note, key: Option<Key>) -> Segs {
        let st = self.st;
        match st.root.as_str() {
            "solfege" => {
                const NAMES: [&str; 7] = ["Do", "Re", "Mi", "Fa", "So", "La", "Ti"];
                let name = match n.step {
                    0 if st.solfege_c == "ut" => "Ut",
                    1 if st.solfege_d == "re-acute" => "Ré",
                    4 if st.solfege_g == "sol" => "Sol",
                    6 if st.solfege_b == "si" => "Si",
                    s => NAMES[s as usize],
                };
                let mut v = vec![(Pos::Base, vec![Node::Text(name.into())])];
                if n.alter != 0 {
                    v.push((pos(&st.root_accidental), self.accidental(n.alter)));
                }
                v
            }
            "nashville" => {
                let tonic = key.map(|k| k.tonic).unwrap_or(Pitch::new(0, 0, 4));
                let deg = (n.step as i32 - tonic.step as i32).rem_euclid(7);
                const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
                let mut alter = (n.semis() - tonic.semitones() - MAJOR[deg as usize]).rem_euclid(12);
                if alter > 6 {
                    alter -= 12;
                }
                let acc: Vec<Node> = if st.nashville_accidentals == "plus-minus" {
                    match alter {
                        a if a < 0 => vec![Node::Text("−".repeat((-a) as usize))],
                        a if a > 0 => vec![Node::Text("+".repeat(a as usize))],
                        _ => vec![],
                    }
                } else {
                    self.accidental(alter as i8)
                };
                let number = (Pos::Base, vec![Node::Text((deg + 1).to_string())]);
                let acc = (pos(&st.root_accidental), acc);
                match (alter, st.nashville_accidental.as_str()) {
                    (0, _) => vec![number],
                    (_, "after") => vec![number, acc],
                    _ => vec![acc, number],
                }
            }
            _ => {
                let mut letter = crate::pitch::STEP_NAMES[n.step as usize].to_string();
                let mut alter = n.alter;
                if n.step == 6 {
                    match (st.b_names.as_str(), alter) {
                        ("h" | "h-b", 0) => letter = "H".into(),
                        ("h-b", -1) => alter = 0,
                        ("natural", 0) => return vec![(Pos::Base, vec![Node::Text(letter)]), (pos(&st.root_accidental), vec![Node::Glyph("csymAccidentalNatural")])],
                        _ => {}
                    }
                }
                if st.accidentals == "german" && alter != 0 {
                    let suffix = if alter > 0 {
                        "is".repeat(alter as usize)
                    } else {
                        let es = "es".repeat((-alter) as usize);
                        if matches!(n.step, 2 | 5) { es[1..].to_string() } else { es }
                    };
                    // B flat in German is B (with H for B natural): `Bes` otherwise.
                    return vec![(Pos::Base, vec![Node::Text(format!("{letter}{suffix}"))])];
                }
                let mut v = vec![(Pos::Base, vec![Node::Text(letter)])];
                if alter != 0 {
                    v.push((pos(&st.root_accidental), self.accidental(alter)));
                }
                v
            }
        }
    }

    /// An alteration: `♭9`, `+9`, `9♭`, with an optional word (`add`).
    fn degree(&self, d: Degree, word: Option<&str>) -> Vec<Node> {
        let st = self.st;
        let mut v = vec![];
        if let Some(w) = word {
            v.push(self.word(w, &st.add_case));
        }
        let acc: Vec<Node> = match (st.alteration_accidentals.as_str(), d.alter) {
            (_, 0) => vec![],
            ("plus-minus", a) if a < 0 => vec![Node::Text("−".into())],
            ("plus-minus" | "plus-flat", _) if d.alter > 0 => vec![Node::Text("+".into())],
            _ => self.accidental(d.alter),
        };
        let n = Node::Text(d.degree.to_string());
        if st.alteration_accidental == "after" {
            v.push(n);
            v.extend(acc);
        } else {
            v.extend(acc);
            v.push(n);
        }
        v
    }

    /// A word in lower case or small capitals.
    fn word(&self, w: &str, case: &str) -> Node {
        if case == "upper" { Node::Caps(w.into()) } else { Node::Text(w.into()) }
    }

    fn major_seventh(&self, choice: &str, number: u8, show_seven: bool, number_pos: &str, base: Pos) -> Segs {
        let digits = |v: &mut Segs| {
            if number != 7 || show_seven {
                let p = if number_pos == "superscript" { Pos::Sup } else { base };
                v.push((p, vec![Node::Text(number.to_string())]));
            }
        };
        let mut v: Segs = vec![];
        match choice {
            "triangle" => {
                v.push((base, vec![Node::Glyph("csymMajorSeventh")]));
                digits(&mut v);
            }
            "sharp-7" => {
                let mut b = vec![Node::Text("(".into())];
                b.extend(self.accidental(1));
                b.push(Node::Text("7)".into()));
                if number != 7 {
                    v.push((base, vec![Node::Text(number.to_string())]));
                }
                v.push((base, b));
                return v;
            }
            "M7" => {
                v.push((base, vec![Node::Caps("m".into())]));
                v.push((base, vec![Node::Text(number.to_string())]));
                return v;
            }
            _ => {
                let w = match choice {
                    "Maj7" => "Maj",
                    "MA7" => "MA",
                    _ => "maj",
                };
                v.push((base, vec![Node::Text(w.into())]));
                let p = if number_pos == "superscript" { Pos::Sup } else { base };
                v.push((p, vec![Node::Text(number.to_string())]));
            }
        }
        v
    }

    /// The pieces of a chord, without its bass: quality, intervals,
    /// suspensions, alterations and omitted notes. `parens_suppressed`:
    /// leave out the parentheses round the alterations (the whole symbol is
    /// in parentheses that close right after them).
    fn chord_body(&self, ch: &Chord, suppress_alt_parens: bool) -> Segs {
        let st = self.st;
        let mut v: Segs = vec![];
        let qpos = pos(&st.quality_position);
        let ipos = pos(&st.interval_position);
        let mut alterations: Vec<(Degree, Option<&str>)> = vec![];
        let mut implied_flat5 = ch.implied_flat5;
        let mut alt = ch.alt;
        let mut chord_alts: Vec<Degree> = ch.alterations.clone();
        // Altered dominants.
        let dominant = ch.quality == Quality::Major && ch.seventh == Seventh::Minor && ch.sus == Sus::None;
        if dominant && !alt {
            let has = |a: i8, d: u8| chord_alts.contains(&Degree { alter: a, degree: d });
            let (f5, s5, f9, s9) = (has(-1, 5), has(1, 5), has(-1, 9), has(1, 9));
            let fifths = f5 as u8 + s5 as u8;
            let ninths = f9 as u8 + s9 as u8;
            alt = match st.alt.as_str() {
                "double-both" => fifths == 2 && ninths == 2,
                "double-either" => (fifths == 2 && ninths >= 1) || (ninths == 2 && fifths >= 1),
                "single-both" => fifths >= 1 && ninths >= 1,
                _ => false,
            };
        }
        if alt {
            chord_alts.retain(|d| !(matches!(d.degree, 5 | 9) && d.alter != 0));
        }
        let interval = |v: &mut Segs, n: u8, p: Pos| v.push((p, vec![Node::Text(n.to_string())]));
        let minor_text = |v: &mut Segs| {
            let n = match st.minor.as_str() {
                "min" => Node::Text("min".into()),
                "mi" => Node::Text("mi".into()),
                "minus" => Node::Glyph("csymMinor"),
                "MI" => Node::Caps("mi".into()),
                _ => Node::Text("m".into()),
            };
            v.push((qpos, vec![n]));
        };
        let aug_before = st.augmented_order != "after";
        let aug_text = |v: &mut Segs, alterations: &mut Vec<(Degree, Option<&str>)>| {
            let ap = pos(&st.augmented_position);
            match st.augmented.as_str() {
                "plus" => v.push((ap, vec![Node::Glyph("csymAugmented")])),
                "plus-5" => v.push((ap, vec![Node::Glyph("csymAugmented"), Node::Text("5".into())])),
                "sharp-5" => alterations.push((Degree { alter: 1, degree: 5 }, None)),
                _ => v.push((ap, vec![self.word("aug", &st.sus_case)])),
            }
        };
        // Quality.
        match ch.quality {
            Quality::Major => {
                let plain_triad = ch.seventh == Seventh::None && !ch.six && ch.sus == Sus::None;
                if plain_triad {
                    match st.major.as_str() {
                        "triangle" => v.push((qpos, vec![Node::Glyph("csymMajorSeventh")])),
                        "M" => v.push((qpos, vec![Node::Text("M".into())])),
                        "ma" => v.push((qpos, vec![Node::Text("ma".into())])),
                        "maj" => v.push((qpos, vec![Node::Text("maj".into())])),
                        _ => {}
                    }
                }
            }
            Quality::Minor => minor_text(&mut v),
            Quality::Diminished => {
                let dpos = pos(&st.diminished_position);
                let cpos = pos(&st.circle_position);
                if ch.seventh == Seventh::Diminished {
                    match st.diminished_seventh.as_str() {
                        "dim" => v.push((dpos, vec![Node::Text("dim".into())])),
                        "dim-dot" => v.push((dpos, vec![Node::Text("dim.".into())])),
                        "circle" => v.push((cpos, vec![Node::Glyph("csymDiminished")])),
                        "circle-7" => v.push((cpos, vec![Node::Glyph("csymDiminished"), Node::Text("7".into())])),
                        _ => v.push((dpos, vec![Node::Text("dim7".into())])),
                    }
                    if ch.top > 7 {
                        interval(&mut v, ch.top, ipos);
                    }
                } else {
                    match st.diminished.as_str() {
                        "dim" => v.push((dpos, vec![Node::Text("dim".into())])),
                        "dim-dot" => v.push((dpos, vec![Node::Text("dim.".into())])),
                        "circle" => v.push((cpos, vec![Node::Glyph("csymDiminished")])),
                        _ => {
                            minor_text(&mut v);
                            implied_flat5 = true;
                        }
                    }
                }
            }
            Quality::HalfDiminished => match st.half_diminished.as_str() {
                "slashed-circle" | "slashed-circle-7" => {
                    let hp = pos(&st.half_diminished_position);
                    let mut b = vec![Node::Glyph("csymHalfDiminished")];
                    if st.half_diminished == "slashed-circle-7" || ch.top > 7 {
                        b.push(Node::Text(ch.top.max(7).to_string()));
                    }
                    v.push((hp, b));
                }
                _ => {
                    minor_text(&mut v);
                    interval(&mut v, ch.top.max(7), ipos);
                    implied_flat5 = true;
                }
            },
            Quality::Augmented => {
                if aug_before {
                    aug_text(&mut v, &mut alterations);
                }
            }
            Quality::Power => {}
        }
        // Sixths and sevenths.
        if ch.six_nine() && (st.six_nine_altered || (chord_alts.is_empty() && ch.adds.is_empty())) {
            let s = st.stack_scale;
            let (six, nine) = (vec![Node::Text("6".into())], vec![Node::Text("9".into())]);
            let stacked = |upper: Vec<Node>, lower: Vec<Node>, rule: bool| {
                let h = 2.0 * CAP * s + 0.12;
                let base = CAP / 2.0 - h / 2.0;
                Node::Frac { top: vec![Node::Raise { dy: 0.0, scale: s, body: upper }], bottom: vec![Node::Raise { dy: 0.0, scale: s, body: lower }], rule: if rule { self.em(st.separator_thickness) * 0.6 } else { 0.0 }, gap: 0.04, base }
            };
            match st.six_nine.as_str() {
                "linear" => v.push((pos(&st.alterations_position), vec![Node::Text("6/9".into())])),
                "diagonal" => v.push((
                    Pos::Base,
                    vec![
                        Node::Raise { dy: CAP * 0.45, scale: s, body: six },
                        Node::Tall { ch: '/', bottom: -0.05, top: CAP + 0.05 },
                        Node::Raise { dy: -0.05, scale: s, body: nine },
                    ],
                )),
                "six-over-nine-line" => v.push((Pos::Base, vec![stacked(six, nine, true)])),
                "six-over-nine" => v.push((Pos::Base, vec![stacked(six, nine, false)])),
                "nine-over-six-line" => v.push((Pos::Base, vec![stacked(nine, six, true)])),
                "nine-over-six" => v.push((Pos::Base, vec![stacked(nine, six, false)])),
                _ => {
                    interval(&mut v, 6, ipos);
                    v.push((pos(&st.alterations_position), vec![self.word("add", &st.add_case), Node::Text("9".into())]));
                }
            }
        } else {
            if ch.six {
                interval(&mut v, 6, ipos);
                if ch.six_nine() {
                    alterations.push((Degree { alter: 0, degree: 9 }, Some("add")));
                }
            }
            let minor_like = matches!(ch.quality, Quality::Minor | Quality::Augmented);
            match ch.seventh {
                Seventh::Minor if ch.quality != Quality::HalfDiminished => interval(&mut v, ch.top.max(7), ipos),
                Seventh::Major => {
                    let (choice, mpos, seven, ext, parens) = if minor_like {
                        (&st.minor_major, pos(&st.minor_major_position), st.minor_triangle_seven, &st.minor_major_extended, st.minor_major_parentheses)
                    } else {
                        (&st.major_seventh, pos(&st.major_seventh_position), st.triangle_seven, &st.major_extended, false)
                    };
                    let number_pos = if mpos == Pos::Sub { &st.interval_number_subscript } else { &st.interval_number };
                    let top = ch.top.max(7);
                    let explicit = ext == "explicit" && top > 7;
                    if explicit {
                        interval(&mut v, top, ipos);
                    }
                    let mut m = self.major_seventh(choice, if explicit { 7 } else { top }, seven, number_pos, mpos);
                    if parens && choice != "sharp-7" {
                        // `Cm(maj7)`: the parentheses take the position of the mark.
                        if let Some(first) = m.first_mut() {
                            first.1.insert(0, Node::Text("(".into()));
                        }
                        if let Some(last) = m.last_mut() {
                            last.1.push(Node::Text(")".into()));
                        }
                    }
                    v.extend(m);
                }
                _ => {}
            }
        }
        if ch.quality == Quality::Augmented && !aug_before {
            aug_text(&mut v, &mut alterations);
        }
        // Suspensions.
        if ch.sus != Sus::None {
            let spos = pos(&st.sus_position);
            let (text, choice) = match ch.sus {
                Sus::Two => ("2", &st.sus2),
                Sus::Both => ("24", &st.sus4),
                _ => ("4", &st.sus4),
            };
            let mut b = vec![];
            if !(choice == "4" || choice == "2") {
                b.push(self.word("sus", &st.sus_case));
            }
            if !(choice == "sus") || ch.sus == Sus::Both {
                b.push(Node::Text(text.into()));
            }
            v.push((spos, b));
        }
        if alt {
            let mut t = vec![Node::Text(st.alt_text.clone())];
            if st.alt_parentheses {
                t.insert(0, Node::Text("(".into()));
                t.push(Node::Text(")".into()));
            }
            v.push((pos(&st.alt_position), t));
        }
        // Alterations and added notes.
        if implied_flat5 {
            alterations.push((Degree { alter: -1, degree: 5 }, None));
        }
        alterations.extend(chord_alts.iter().map(|d| (*d, None)));
        let add_word = match st.add.as_str() {
            "never" => false,
            "implicit" => !(ch.six || ch.seventh != Seventh::None),
            _ => true,
        };
        alterations.extend(ch.adds.iter().map(|d| (*d, add_word.then_some("add"))));
        alterations.sort_by_key(|(d, _)| (d.degree, d.alter));
        if ch.quality == Quality::Power && st.open_fifth == "5" {
            interval(&mut v, 5, ipos);
        }
        if !alterations.is_empty() {
            let only_implied = implied_flat5 && alterations.len() == 1;
            let parens = !suppress_alt_parens
                && !only_implied
                && match st.alteration_parentheses.as_str() {
                    "never" => false,
                    "multiple" => alterations.len() > 1,
                    _ => true,
                };
            v.extend(self.alterations(&alterations, parens));
        }
        // Omitted notes.
        let mut omits: Vec<u8> = ch.omits.clone();
        if ch.quality == Quality::Power && st.open_fifth != "5" && !omits.contains(&3) {
            omits.insert(0, 3);
        }
        if !omits.is_empty() {
            let mut b = vec![];
            for (i, o) in omits.iter().enumerate() {
                if i > 0 {
                    b.push(Node::Space(self.em(st.alteration_gap)));
                }
                b.push(self.word(&st.omit_text, &st.add_case));
                b.push(Node::Text(o.to_string()));
            }
            let ap = pos(&st.alterations_position);
            v.push((ap, b));
        }
        v
    }

    /// The alterations: stacked (highest at the top) or in a row, in
    /// parentheses or not.
    fn alterations(&self, items: &[(Degree, Option<&str>)], parens: bool) -> Segs {
        let st = self.st;
        let ap = pos(&st.alterations_position);
        let mut out: Segs = vec![(Pos::Base, vec![Node::Space(self.em(st.alteration_before_gap))])];
        let pieces: Vec<Vec<Node>> = items.iter().map(|(d, w)| self.degree(*d, *w)).collect();
        if st.alterations == "stacked" && items.len() > 1 {
            let s = st.stack_scale;
            let gap = self.em(st.stack_gap) * s;
            let h = items.len() as f64 * CAP * s + (items.len() - 1) as f64 * gap;
            let bottom = if st.alterations_stack == "bottom" { 0.0 } else { CAP / 2.0 - h / 2.0 };
            let pad = 0.06;
            let pg = self.em(st.alteration_paren_gap);
            let mut b = vec![];
            if parens {
                b.push(Node::Tall { ch: '(', bottom: bottom - pad, top: bottom + h + pad });
                b.push(Node::Space(pg));
            }
            b.push(Node::Stack { bottom, gap, scale: s, center: st.alterations_align == "center", lines: pieces.into_iter().rev().collect() });
            if parens {
                b.push(Node::Space(pg));
                b.push(Node::Tall { ch: ')', bottom: bottom - pad, top: bottom + h + pad });
            }
            out.push((Pos::Base, b));
            return out;
        }
        let comma = match st.alteration_separator.as_str() {
            "comma" => true,
            "comma-unaltered" => items.iter().any(|(d, w)| d.alter == 0 && w.is_none()),
            "comma-additions" => items.iter().any(|(d, w)| d.alter == 0 || w.is_some()),
            _ => false,
        };
        let s = if ap == Pos::Base { 1.0 } else { st.script_scale };
        let mut b = vec![];
        let pg = self.em(st.alteration_paren_gap);
        if parens {
            b.push(Node::Text("(".into()));
            b.push(Node::Space(pg));
        }
        for (i, p) in pieces.into_iter().enumerate() {
            if i > 0 {
                if comma {
                    b.push(Node::Text(",".into()));
                    b.push(Node::Space(self.em(st.separator_gap) * s));
                } else {
                    b.push(Node::Space(self.em(st.alteration_gap) * s));
                }
            }
            b.extend(p);
        }
        if parens {
            b.push(Node::Space(pg));
            b.push(Node::Text(")".into()));
        }
        out.push((ap, b));
        out
    }

    /// Pieces in their positions, raised and lowered.
    fn place(&self, segs: Segs) -> Vec<Node> {
        let st = self.st;
        let mut out: Vec<Node> = vec![];
        let mut run: Option<(Pos, Vec<Node>)> = None;
        let flush = |run: &mut Option<(Pos, Vec<Node>)>, out: &mut Vec<Node>| {
            if let Some((p, body)) = run.take() {
                match p {
                    Pos::Base => out.extend(body),
                    Pos::Sup => out.push(Node::Raise { dy: self.em(st.superscript_offset), scale: st.script_scale, body }),
                    Pos::Sub => out.push(Node::Raise { dy: -self.em(st.subscript_offset), scale: st.script_scale, body }),
                }
            }
        };
        for (p, body) in segs {
            if body.is_empty() {
                continue;
            }
            match &mut run {
                Some((rp, b)) if *rp == p => b.extend(body),
                _ => {
                    flush(&mut run, &mut out);
                    run = Some((p, body));
                }
            }
        }
        flush(&mut run, &mut out);
        out
    }

    fn chord(&self, ch: &Chord, cx: &Context, suppress: bool) -> Vec<Node> {
        let st = self.st;
        let bass_follows = ch.bass.is_some();
        let suppress = suppress && !(bass_follows && st.paren_bass_alterations);
        if cx.bass_only {
            if let Some(b) = ch.bass {
                let mut segs = vec![(Pos::Base, vec![Node::Text("/".into())])];
                segs.extend(self.root(b, cx.key));
                return self.place(segs);
            }
        }
        let mut segs = self.root(ch.root, cx.key);
        segs.extend(self.chord_body(ch, suppress));
        let upper = self.place(segs);
        let Some(b) = ch.bass else { return upper };
        let lower = self.place(self.root(b, cx.key));
        if st.bass_separator == "text" {
            let mut v = upper;
            v.push(Node::Space(0.22));
            v.push(Node::Italic(vec![Node::Text(st.bass_text.clone())]));
            v.push(Node::Space(0.22));
            v.extend(lower);
            return v;
        }
        self.arrange(upper, lower, &st.bass_arrangement)
    }

    /// One part over another: `linear` (`C/E`), `stacked` or `diagonal`.
    fn arrange(&self, upper: Vec<Node>, lower: Vec<Node>, how: &str) -> Vec<Node> {
        let st = self.st;
        match how {
            "stacked" => {
                let gap = self.em(st.separator_padding);
                let rule = self.em(st.separator_thickness);
                let l = measure(&lower, 1.0);
                let t = measure(&upper, 1.0);
                let h = (t.top - t.bottom) + (l.top - l.bottom) + 2.0 * gap + rule;
                let base = match st.stacked_align.as_str() {
                    "top" => CAP - h - l.bottom,
                    "middle" => CAP / 2.0 - h / 2.0 - l.bottom,
                    _ => -l.bottom,
                };
                vec![Node::Frac { top: upper, bottom: lower, rule, gap, base }]
            }
            "diagonal" => {
                let mut v = vec![Node::Raise { dy: CAP * 0.4, scale: 1.0, body: upper }];
                v.push(Node::Tall { ch: '/', bottom: -CAP * 0.45, top: CAP * 1.35 });
                v.push(Node::Raise { dy: -CAP * 0.4, scale: 1.0, body: lower });
                v
            }
            _ => {
                let mut v = upper;
                v.push(Node::Text("/".into()));
                v.extend(lower);
                v
            }
        }
    }

    fn symbol(&self, sym: &Symbol, cx: &Context) -> (Vec<Node>, f64) {
        let st = self.st;
        let suppress_final = sym.parens && matches!(st.paren_suppress.as_str(), "final" | "final-closing" | "all" | "all-closing");
        let suppress_all = sym.parens && matches!(st.paren_suppress.as_str(), "all" | "all-closing");
        let closing = st.paren_suppress.ends_with("-closing");
        let root_only = |n: Note, word: &str| {
            let mut segs = self.root(n, cx.key);
            segs.push((Pos::Base, vec![Node::Space(0.18), Node::Text(word.into())]));
            self.place(segs)
        };
        let nodes = match &sym.kind {
            Kind::NoChord => vec![Node::Text("N.C.".into())],
            Kind::Pedal(n) => root_only(*n, &st.pedal_text),
            Kind::RootOnly(n) => root_only(*n, &st.root_only_text),
            Kind::Modal(n, m) => {
                let mut segs = self.root(*n, cx.key);
                let (abbr, scale) = m.abbreviation();
                let mut t = abbr.to_string();
                let lower = match st.mode_case.as_str() {
                    "lower" => true,
                    "title" => false,
                    _ => scale,
                };
                if lower {
                    t = t.to_lowercase();
                }
                if !st.mode_period {
                    t = t.replace('.', "");
                }
                segs.push((Pos::Base, vec![Node::Space(self.em(st.mode_gap))]));
                segs.push((pos(&st.mode_position), vec![Node::Text(t)]));
                self.place(segs)
            }
            Kind::Chord(c) => {
                let s = suppress_final && (!closing || c.bass.is_none() && c.omits.is_empty());
                self.chord(c, cx, s)
            }
            Kind::Poly(a, b) => {
                let sa = suppress_all && (!closing || a.bass.is_none());
                let sb = suppress_final && (!closing || b.bass.is_none());
                let upper = self.chord(a, cx, sa);
                let lower = self.chord(b, cx, sb);
                self.arrange(upper, lower, &st.polychords)
            }
        };
        let root_w = match &sym.kind {
            Kind::Chord(c) | Kind::Poly(c, _) => measure(&self.place(self.root(c.root, cx.key)), 1.0).w,
            Kind::Pedal(n) | Kind::RootOnly(n) | Kind::Modal(n, _) => measure(&self.place(self.root(*n, cx.key)), 1.0).w,
            Kind::NoChord => measure(&nodes, 1.0).w,
        };
        if !sym.parens {
            return (nodes, root_w);
        }
        // The whole symbol in parentheses, as tall as the symbol.
        let m = measure(&nodes, 1.0);
        let tall = st.paren_scale_linear || matches!(&sym.kind, Kind::Chord(c) if c.alterations.len() > 1 && st.alterations == "stacked");
        let (b, t) = if tall { (m.bottom.min(0.0), m.top.max(CAP)) } else { (0.0, CAP) };
        let h = (t - b) * st.paren_height;
        let mid = (t + b) / 2.0;
        let gap = self.em(st.paren_gap);
        let mut v = vec![Node::Tall { ch: '(', bottom: mid - h / 2.0, top: mid + h / 2.0 }, Node::Space(gap)];
        v.extend(nodes);
        v.push(Node::Space(gap));
        v.push(Node::Tall { ch: ')', bottom: mid - h / 2.0, top: mid + h / 2.0 });
        (v, root_w)
    }
}

/// Draw a chord symbol. `size` is the chord size in staff spaces (the
/// style's distances are in spaces). Text that is not a chord symbol is
/// drawn as written.
pub fn render(text: &str, st: &ChordStyle, size: f64, cx: &Context) -> Drawn {
    let ink = Ink { st, size: size.max(0.1) };
    let (mut nodes, root_w) = match parse(text) {
        Some(sym) => ink.symbol(&sym, cx),
        None => {
            let t = written(text);
            let w = text_width(&t, 1.0, false);
            (vec![Node::Text(t)], w)
        }
    };
    if cx.capo {
        match st.capo_style.as_str() {
            "normal" => {}
            "parentheses" => {
                nodes.insert(0, Node::Text("(".into()));
                nodes.push(Node::Text(")".into()));
            }
            _ => nodes = vec![Node::Italic(nodes)],
        }
        if (st.capo_scale - 1.0).abs() > 1e-6 {
            nodes = vec![Node::Raise { dy: 0.0, scale: st.capo_scale, body: nodes }];
        }
    }
    let m = measure(&nodes, 1.0);
    let mut markup = String::new();
    emit(&nodes, 1.0, &mut markup);
    let mut p = String::new();
    plain(&nodes, &mut p);
    let mut glyphs = vec![];
    glyphs_used(&nodes, &mut glyphs);
    Drawn { markup, plain: p, width: m.w, top: m.top, bottom: m.bottom, glyphs, root_width: root_w, ..Drawn::default() }
}

/// Text that is not a chord symbol Rastrum reads: `b` and `#` after a root
/// become ♭ and ♯.
pub fn written(s: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        let after_root = i > 0 && matches!(chars[i - 1], 'A'..='G');
        match ch {
            'b' if after_root => out.push('♭'),
            '#' => out.push('♯'),
            _ => out.push(ch),
        }
    }
    out
}

/// The music font glyphs chord symbols may draw (added to the glyph list).
pub const GLYPHS: &[&str] = &[
    "csymAccidentalFlat",
    "csymAccidentalSharp",
    "csymAccidentalNatural",
    "csymAccidentalDoubleFlat",
    "csymAccidentalDoubleSharp",
    "csymDiminished",
    "csymHalfDiminished",
    "csymAugmented",
    "csymMajorSeventh",
    "csymMinor",
];

// ── presets ─────────────────────────────────────────────────────────────

/// The chord symbol presets (`chords.preset`), each a list of settings of
/// the `chords` group. `default` is every setting's default.
pub const PRESETS: &[(&str, &str, &[(&str, &str)])] = &[
    ("default", "Rastrum's defaults: `C`, `Cm`, `Cmaj7`, `Cm7♭5`, `Cdim7`, `Caug`, `C7sus4`, alterations stacked in parentheses.", &[]),
    (
        "boston",
        "As taught at Berklee: `C–7`, `CMaj7`, `C–7(♭5)`, `C°7`, `C+`; alterations in a row, in parentheses.",
        &[("minor", "minus"), ("major-seventh", "Maj7"), ("minor-major", "Maj7"), ("diminished", "circle"), ("diminished-seventh", "circle-7"), ("augmented", "plus"), ("alterations-position", "baseline"), ("alterations", "linear"), ("alteration-parentheses", "always"), ("alteration-separator", "comma"), ("half-diminished", "m7-flat-5")],
    ),
    (
        "brandt-roemer",
        "After Brandt and Roemer's Standardized Chord Symbol Notation: `Cmi7`, `CMA7`, `Cmi7(♭5)`, `C°7`, `C+`; alterations stacked in parentheses.",
        &[("minor", "mi"), ("major", "none"), ("major-seventh", "MA7"), ("minor-major", "MA7"), ("diminished", "circle"), ("diminished-seventh", "circle-7"), ("circle-position", "baseline"), ("augmented", "plus"), ("half-diminished", "m7-flat-5"), ("alteration-parentheses", "always"), ("alterations", "stacked"), ("six-nine", "six-over-nine")],
    ),
    (
        "indiana",
        "As in Jamey Aebersold's play-alongs: `C–7`, `CΔ`, `Cø`, `C°`, `C+`, and alterations with plus and minus: `C7+9`.",
        &[("minor", "minus"), ("major-seventh", "triangle"), ("triangle-seven", "false"), ("minor-major", "triangle"), ("minor-triangle-seven", "false"), ("half-diminished", "slashed-circle"), ("diminished", "circle"), ("diminished-seventh", "circle"), ("augmented", "plus"), ("alteration-accidentals", "plus-minus"), ("alteration-parentheses", "never"), ("alterations", "linear"), ("alterations-position", "baseline")],
    ),
    (
        "new-york",
        "In the style of Jazz at Lincoln Center: `C–7`, `CΔ7`, `Cø7`, `C°7`, `C+7`, `C7sus`; alterations in a row, in parentheses.",
        &[("minor", "minus"), ("major-seventh", "triangle"), ("minor-major", "triangle"), ("half-diminished", "slashed-circle-7"), ("diminished", "circle"), ("diminished-seventh", "circle-7"), ("augmented", "plus"), ("sus4", "sus"), ("alterations", "linear"), ("alteration-parentheses", "always")],
    ),
    (
        "nashville",
        "Nashville numbers: the root as a scale degree of the key (`1`, `4`, `♭7`), `6–`, `5Δ7`, `7ø`.",
        &[("root", "nashville"), ("minor", "minus"), ("major-seventh", "triangle"), ("minor-major", "triangle"), ("half-diminished", "slashed-circle"), ("diminished", "circle"), ("diminished-seventh", "circle-7"), ("augmented", "plus"), ("alterations", "linear")],
    ),
    (
        "jazz-standards",
        "As in the Real Book: `C–7`, `CΔ7`, `Cø7`, `C°7`, `C+7`; alterations raised, in a row, in parentheses.",
        &[("minor", "minus"), ("major-seventh", "triangle"), ("minor-major", "triangle"), ("half-diminished", "slashed-circle-7"), ("diminished", "circle"), ("diminished-seventh", "circle-7"), ("augmented", "plus"), ("augmented-order", "before"), ("alterations", "linear"), ("alteration-parentheses", "always"), ("six-nine", "linear")],
    ),
    (
        "ross",
        "After the appendix of Ted Ross's engraving book: everything on the baseline: `Cm7`, `Cmaj7`, `Cm7(♭5)`, `Cdim7`, `Caug`, `C7(♭9)`.",
        &[("half-diminished", "m7-flat-5"), ("diminished", "dim"), ("diminished-seventh", "dim7"), ("augmented", "aug"), ("alterations-position", "baseline"), ("alterations", "linear"), ("alteration-parentheses", "always"), ("half-diminished-position", "baseline"), ("circle-position", "baseline"), ("six-nine", "linear")],
    ),
    (
        "japanese",
        "As in Japanese publications: `CM7`, `Cm7(−5)`, `C7(−9)`, `C on E`.",
        &[("major-seventh", "M7"), ("minor-major", "M7"), ("half-diminished", "m7-flat-5"), ("diminished", "dim"), ("diminished-seventh", "dim7"), ("alteration-accidentals", "plus-minus"), ("alterations", "linear"), ("alterations-position", "baseline"), ("alteration-parentheses", "always"), ("bass-separator", "text"), ("bass-text", "on")],
    ),
];

/// The settings of a preset, as `chords.…` keys and JSON values.
pub fn preset(name: &str) -> Option<Vec<(String, serde_json::Value)>> {
    let (_, _, settings) = PRESETS.iter().find(|p| p.0 == name)?;
    let defaults = serde_json::to_value(ChordStyle::default()).ok()?;
    let mut out: Vec<(String, serde_json::Value)> = vec![];
    // Every setting a preset leaves alone goes back to its default, so that
    // presets do not mix.
    for k in PRESET_KEYS {
        out.push((format!("chords.{k}"), defaults[k].clone()));
    }
    for (k, v) in settings.iter() {
        let value = match *v {
            "true" => serde_json::Value::Bool(true),
            "false" => serde_json::Value::Bool(false),
            v => serde_json::Value::String(v.into()),
        };
        if let Some(slot) = out.iter_mut().find(|(key, _)| key == &format!("chords.{k}")) {
            slot.1 = value;
        }
    }
    Some(out)
}

/// The settings presets choose between: what symbols look like, not where
/// they go or how big they are.
pub const PRESET_KEYS: &[&str] = &[
    "root", "major", "minor", "quality-position", "diminished", "diminished-seventh", "diminished-position", "circle-position",
    "half-diminished", "half-diminished-position", "augmented", "augmented-position", "augmented-order", "sus4", "sus2",
    "sus-position", "sus-case", "interval-position", "six-nine", "major-seventh", "major-seventh-position", "triangle-seven",
    "major-extended", "minor-major", "minor-major-position", "minor-triangle-seven", "minor-major-extended",
    "minor-major-parentheses", "alterations-position", "alterations", "alteration-accidental", "alteration-accidentals",
    "alteration-parentheses", "alteration-separator", "bass-separator", "bass-text", "bass-arrangement", "polychords",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(s: &str) -> Chord {
        match parse(s).unwrap().kind {
            Kind::Chord(c) => c,
            k => panic!("{s}: {k:?}"),
        }
    }

    fn shown(s: &str, st: &ChordStyle) -> String {
        render(s, st, 2.4, &Context::default()).plain
    }

    #[test]
    fn reads_qualities() {
        assert_eq!(chord("Cm7b5").quality, Quality::HalfDiminished);
        assert_eq!(chord("Cø7").quality, Quality::HalfDiminished);
        assert_eq!(chord("Cmb5").quality, Quality::Diminished);
        let d = chord("Co7");
        assert_eq!((d.quality, d.seventh), (Quality::Diminished, Seventh::Diminished));
        assert_eq!(chord("C7#5").quality, Quality::Augmented);
        assert_eq!(chord("C+").quality, Quality::Augmented);
        assert_eq!(chord("C-7").quality, Quality::Minor);
        let mm = chord("Cm(maj7)");
        assert_eq!((mm.quality, mm.seventh), (Quality::Minor, Seventh::Major));
        assert_eq!(chord("CΔ").seventh, Seventh::Major);
        assert_eq!(chord("Cmaj9").top, 9);
        assert!(chord("C6/9").six_nine());
        assert!(chord("C6add9").six_nine());
        assert_eq!(chord("C5").quality, Quality::Power);
        assert_eq!(chord("C7sus4").sus, Sus::Four);
        let a = chord("C7(b9,#11)");
        assert_eq!(a.alterations, vec![Degree { alter: -1, degree: 9 }, Degree { alter: 1, degree: 11 }]);
        assert_eq!(chord("C7(9 11)").alterations.len(), 2);
        assert_eq!(chord("Cadd9").adds, vec![Degree { alter: 0, degree: 9 }]);
        assert_eq!(chord("C(no3)").omits, vec![3]);
        assert_eq!(chord("C/E").bass, Some(Note { step: 2, alter: 0 }));
        assert_eq!(chord("Bb7/Ab").root, Note { step: 6, alter: -1 });
        assert!(chord("C7alt").alt);
        assert!(matches!(parse("Ab|Eb").unwrap().kind, Kind::Poly(..)));
        assert!(matches!(parse("F ped").unwrap().kind, Kind::Pedal(_)));
        assert!(matches!(parse("G bass").unwrap().kind, Kind::RootOnly(_)));
        assert!(matches!(parse("C dorian").unwrap().kind, Kind::Modal(_, ModeName::Dorian)));
        assert!(matches!(parse("F mixo").unwrap().kind, Kind::Modal(_, ModeName::Mixolydian)));
        assert!(matches!(parse("C mel. min.").unwrap().kind, Kind::Modal(_, ModeName::MelodicMinor)));
        assert!(parse("(C7)").unwrap().parens);
        assert_eq!(parse("N.C.").unwrap().kind, Kind::NoChord);
        assert!(parse("hello").is_none());
    }

    #[test]
    fn draws_with_the_defaults() {
        let st = ChordStyle::default();
        assert_eq!(shown("Bbmaj7(#9,#11)/F", &st), "B♭maj7(♯9 ♯11)/F");
        assert_eq!(shown("Abdim", &st), "A♭m♭5");
        assert_eq!(shown("Abm7b5", &st), "A♭m7♭5");
        assert_eq!(shown("Abdim7", &st), "A♭dim7");
        assert_eq!(shown("Dbaug", &st), "D♭aug");
        assert_eq!(shown("Caug7", &st), "Caug7");
        assert_eq!(shown("C7#5", &st), "Caug7");
        assert_eq!(shown("Cmaj9", &st), "Cmaj9");
        assert_eq!(shown("Cm(maj9)", &st), "Cm(maj9)");
        assert_eq!(shown("C6/9", &st), "C6add9");
        assert_eq!(shown("C5", &st), "Comit3");
        assert_eq!(shown("C7(b9)", &st), "C7(♭9)");
        assert_eq!(shown("C7(b5,b9,#5,#9)", &st), "C7Alt.");
        assert_eq!(shown("G7(b9,#9)", &st), "G7(♭9 ♯9)");
        assert_eq!(shown("F ped", &st), "F ped.");
        assert_eq!(shown("G bass", &st), "G bass");
        assert_eq!(shown("F mixolydian", &st), "F Mixo.");
        assert_eq!(shown("C mel min", &st), "C mel. min.");
        assert_eq!(shown("hello", &st), "hello");
        assert_eq!(shown("Fb7", &st), "F♭7");
    }

    #[test]
    fn options_change_the_drawing() {
        let mut st = ChordStyle::default();
        st.minor = "minus".into();
        st.major_seventh = "triangle".into();
        st.half_diminished = "slashed-circle-7".into();
        assert_eq!(shown("Cm7", &st), "C−7");
        assert_eq!(shown("Cmaj7", &st), "CΔ7");
        assert_eq!(shown("Cm7b5", &st), "Cø7");
        st.triangle_seven = false;
        assert_eq!(shown("Cmaj7", &st), "CΔ");
        st.alterations = "linear".into();
        st.alteration_separator = "comma".into();
        assert_eq!(shown("C7(b9,#11)", &st), "C7(♭9, ♯11)");
        st.alteration_accidentals = "plus-minus".into();
        assert_eq!(shown("C7(b9,#11)", &st), "C7(−9, +11)");
        st.bass_separator = "text".into();
        assert_eq!(shown("C/E", &st), "C on E");
        st.b_names = "h-b".into();
        assert_eq!(shown("B", &st), "H");
        assert_eq!(shown("Bb", &st), "B");
        st.accidentals = "german".into();
        assert_eq!(shown("C#", &st), "Cis");
        assert_eq!(shown("Eb", &st), "Es");
        assert_eq!(shown("Ab", &st), "As");
        st.root = "solfege".into();
        assert_eq!(shown("G", &st), "So");
        st.root = "nashville".into();
        let key = Key { tonic: Pitch::new(4, 0, 4), mode: crate::pitch::Mode::Major };
        assert_eq!(render("Eb", &st, 2.4, &Context { key: Some(key), ..Default::default() }).plain, "♭6");
        assert_eq!(render("Em", &st, 2.4, &Context { key: Some(key), ..Default::default() }).plain, "6−");
    }

    #[test]
    fn transposes_with_spelling() {
        let st = ChordStyle::default();
        let up_m2 = Interval::new(1, 1);
        assert_eq!(transpose("C7/E", up_m2, &st), "Db7/F");
        assert_eq!(transpose("hello", up_m2, &st), "hello");
        let mut st = ChordStyle::default();
        st.transposed_roots = "no-double-uncommon".into();
        assert_eq!(transpose("B7", Interval::new(0, 1), &st), "C7");
        assert_eq!(transpose("Cm7b5", Interval::new(1, 2), &st), "Dø");
    }

    #[test]
    fn repeated_bass() {
        assert!(same_but_bass("C", "C/B"));
        assert!(same_but_bass("C/B", "C/Bb"));
        assert!(!same_but_bass("C/B", "F/A"));
        assert!(!same_but_bass("C/B", "C"));
    }

    #[test]
    fn presets_cover_their_settings() {
        for (name, _, settings) in PRESETS {
            let p = preset(name).unwrap();
            for (k, _) in settings.iter() {
                assert!(PRESET_KEYS.contains(k), "{name}: {k} is not a preset key");
                assert!(p.iter().any(|(key, _)| key == &format!("chords.{k}")));
            }
        }
    }

    #[test]
    fn presets_resolve_under_explicit_settings() {
        use crate::style::Style;
        let (st, problems) = Style::resolve(&[&serde_json::json!({ "chords.preset": "indiana", "chords.alteration-parentheses": "always" })]);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!((st.chords.minor.as_str(), st.chords.alteration_parentheses.as_str()), ("minus", "always"));
        // A later preset resets what an earlier one chose.
        let a = serde_json::json!({ "chords.preset": "japanese" });
        let b = serde_json::json!({ "chords.preset": "default" });
        let (st, _) = Style::resolve(&[&a, &b]);
        assert_eq!(st.chords.major_seventh, "maj7");
        let (st, problems) = Style::resolve(&[&serde_json::json!({ "chords.open-fifth": 5 })]);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(st.chords.open_fifth, "5");
    }
}
