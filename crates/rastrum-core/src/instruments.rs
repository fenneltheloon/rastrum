//! Instrument definitions: clefs, transpositions, staves and conventions.
//!
//! Transpositions are given as the interval from *written* to *sounding* pitch
//! (a B♭ clarinet sounds a major second lower than written: `-M2`). Rastrum
//! input is always in concert (sounding) pitch; the engraver writes transposed
//! parts unless the score is set to `transpose concert`.

use crate::pitch::{Interval, Pitch};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClefKind {
    Treble,
    Treble8vb,
    Treble8va,
    Treble15ma,
    Bass,
    Bass8vb,
    Bass8va,
    Alto,
    Tenor,
    Soprano,
    MezzoSoprano,
    Baritone,
    Percussion,
    Tab,
}

#[derive(Clone, Copy, Debug, Hash)]
pub struct ClefInfo {
    pub glyph: &'static str,
    /// Staff position (half-spaces above the middle line) of the glyph origin.
    pub glyph_pos: i32,
    /// Diatonic index (see `Pitch::diatonic`) of the written pitch on the middle line.
    pub middle: i32,
    /// Lowest position of the sharps / flats in a key signature.
    pub sharp_lo: i32,
    pub flat_lo: i32,
}

impl ClefKind {
    /// Whether the clef shows which notes the lines are, so that the first
    /// note of a staff that starts with it is placed from it.
    pub fn is_pitched(self) -> bool {
        !matches!(self, ClefKind::Percussion | ClefKind::Tab)
    }

    /// Every clef `#clef` takes, by the name the documentation uses.
    pub const NAMES: &'static [(&'static str, ClefKind)] = &[
        ("treble", ClefKind::Treble),
        ("bass", ClefKind::Bass),
        ("alto", ClefKind::Alto),
        ("tenor", ClefKind::Tenor),
        ("soprano", ClefKind::Soprano),
        ("mezzosoprano", ClefKind::MezzoSoprano),
        ("baritone", ClefKind::Baritone),
        ("treble_8", ClefKind::Treble8vb),
        ("treble^8", ClefKind::Treble8va),
        ("treble^15", ClefKind::Treble15ma),
        ("bass_8", ClefKind::Bass8vb),
        ("bass^8", ClefKind::Bass8va),
        ("percussion", ClefKind::Percussion),
        ("tab", ClefKind::Tab),
    ];

    /// The clef's name, as `#clef` takes it.
    pub fn name(self) -> &'static str {
        Self::NAMES.iter().find(|n| n.1 == self).map_or("", |n| n.0)
    }

    pub fn parse(s: &str) -> Option<ClefKind> {
        Some(match s {
            "treble" | "g" | "violin" => ClefKind::Treble,
            "treble_8" | "treble8vb" | "treble-8" | "tenor-g" | "g8vb" => ClefKind::Treble8vb,
            "treble^8" | "treble8va" | "treble+8" | "g8va" => ClefKind::Treble8va,
            "treble^15" | "treble15ma" | "treble+15" => ClefKind::Treble15ma,
            "bass" | "f" => ClefKind::Bass,
            "bass_8" | "bass8vb" | "bass-8" => ClefKind::Bass8vb,
            "bass^8" | "bass8va" | "bass+8" => ClefKind::Bass8va,
            "alto" | "c" | "viola" => ClefKind::Alto,
            "tenor" => ClefKind::Tenor,
            "soprano" => ClefKind::Soprano,
            "mezzosoprano" | "mezzo" => ClefKind::MezzoSoprano,
            "baritone" => ClefKind::Baritone,
            "percussion" | "perc" | "drums" => ClefKind::Percussion,
            "tab" => ClefKind::Tab,
            _ => return None,
        })
    }

    pub fn info(self) -> ClefInfo {
        // middle-line pitches: B4 = 34, D3 = 22, C4 = 28, A3 = 26
        let c = |glyph, glyph_pos, middle, sharp_lo, flat_lo| ClefInfo { glyph, glyph_pos, middle, sharp_lo, flat_lo };
        match self {
            ClefKind::Treble => c("gClef", -2, 34, -1, -3),
            ClefKind::Treble8vb => c("gClef8vb", -2, 27, -1, -3),
            ClefKind::Treble8va => c("gClef8va", -2, 41, -1, -3),
            ClefKind::Treble15ma => c("gClef15ma", -2, 48, -1, -3),
            ClefKind::Bass => c("fClef", 2, 22, -3, -5),
            ClefKind::Bass8vb => c("fClef8vb", 2, 15, -3, -5),
            ClefKind::Bass8va => c("fClef8va", 2, 29, -3, -5),
            ClefKind::Alto => c("cClef", 0, 28, -2, -4),
            ClefKind::Tenor => c("cClef", 2, 26, -2, -2),
            ClefKind::Soprano => c("cClef", -4, 32, -3, -3),
            ClefKind::MezzoSoprano => c("cClef", -2, 30, -2, -4),
            ClefKind::Baritone => c("fClef", 0, 24, -3, -5),
            ClefKind::Percussion => c("unpitchedPercussionClef1", 0, 34, -1, -3),
            ClefKind::Tab => c("6stringTabClef", 0, 34, -1, -3),
        }
    }

    pub fn change_glyph(self) -> &'static str {
        match self.info().glyph {
            "gClef" => "gClefChange",
            "fClef" => "fClefChange",
            "cClef" => "cClefChange",
            g => g,
        }
    }

    /// How much to scale `change_glyph` for a clef change: clefs without a
    /// SMuFL change form (percussion, octave clefs, TAB) are drawn smaller,
    /// at four fifths of a full clef.
    pub fn change_scale(self) -> f64 {
        if self.change_glyph() == self.info().glyph { 0.8 } else { 1.0 }
    }

    /// Width of the clef as drawn for a change.
    pub fn change_width(self) -> f64 {
        crate::glyphs::glyph(self.change_glyph()).width() * self.change_scale()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    Woodwind,
    Saxophone,
    Brass,
    Percussion,
    Keyboard,
    PluckedStrings,
    Voice,
    Strings,
    Rhythm,
    World,
    /// Sketch staves: a bare staff in a given clef, with no range and no name.
    Sketch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StaffGrouping {
    /// One staff.
    Single,
    /// Several staves joined by a brace (piano, harp, organ, marimba…).
    Brace,
}

#[derive(Clone, Debug, Hash)]
pub struct Instrument {
    pub id: &'static str,
    pub aliases: &'static [&'static str],
    pub name: &'static str,
    pub short: &'static str,
    pub family: Family,
    pub tradition: &'static str,
    pub clefs: &'static [ClefKind],
    /// Written → sounding interval.
    pub transposition: Interval,
    /// Usual sounding range (low, high) in MIDI note numbers. `None` for
    /// sketch staves and unpitched percussion, which are never range-checked.
    pub range: Option<(i32, i32)>,
    pub staff_lines: u8,
    pub percussion: bool,
    /// Whether this instrument conventionally uses key signatures.
    pub key_signature: bool,
    pub grouping: StaffGrouping,
    /// The clefs and octave lines its players read.
    pub reading: Reading,
}

/// What players of an instrument are used to reading, for choosing clefs and
/// octave lines (Gould, *Behind Bars*: Tables 2 and 3, and "Clefs" and
/// "Octave signs" of each chapter).
#[derive(Clone, Copy, Debug, Hash)]
pub struct Reading {
    /// The clefs besides each staff's own, the more usual first.
    pub clefs: &'static [ClefKind],
    /// Ledger lines above the highest clef before an 8va line helps; 0 for
    /// instruments that do not use one.
    pub octave_above: u8,
    /// As above, below the lowest clef, for an 8vb line.
    pub octave_below: u8,
    /// Whether 15ma and 15mb lines are used too.
    pub two_octaves: bool,
    /// Ledger lines read below the usual clef before a lower one, if not as
    /// many as elsewhere; else 0.
    pub low_ledgers: u8,
}

impl Reading {
    /// The staff's own clef, and no octave lines.
    const PLAIN: Reading = Reading { clefs: &[], octave_above: 0, octave_below: 0, two_octaves: false, low_ledgers: 0 };
}

impl Instrument {
    /// Whether this is a sketch staff (no range, no default name on the score).
    pub fn is_sketch(&self) -> bool {
        self.family == Family::Sketch
    }
    /// Sounding pitch at the middle line of the given staff; used as the
    /// starting reference for relative octave entry.
    pub fn reference_pitch(&self, staff: usize) -> Pitch {
        self.reference_in(self.clefs[staff.min(self.clefs.len() - 1)])
    }
    /// The same for a staff that starts with another clef.
    pub fn reference_in(&self, clef: ClefKind) -> Pitch {
        let written = Pitch::from_diatonic(clef.info().middle, 0);
        let p = written.transpose(self.transposition);
        Pitch::from_diatonic(p.diatonic(), 0)
    }
    /// The clefs its players read besides each staff's own.
    pub fn other_clefs(&self) -> Vec<ClefKind> {
        self.reading.clefs.iter().filter(|c| !self.clefs.contains(c)).copied().collect()
    }
    /// The octave lines its players read: `8va`, `8va, 8vb`, or empty.
    pub fn octave_lines(&self) -> String {
        let r = &self.reading;
        let mut out = vec![];
        for (used, one, two) in [(r.octave_above > 0, "8va", "15ma"), (r.octave_below > 0, "8vb", "15mb")] {
            if used {
                out.push(one);
                if r.two_octaves {
                    out.push(two);
                }
            }
        }
        out.join(", ")
    }
    pub fn transposing(&self) -> bool {
        !self.transposition.is_unison()
    }
}

// Common intervals (written → sounding)
const P1: Interval = Interval::new(0, 0);
const UP_8: Interval = Interval::new(7, 12);
const UP_15: Interval = Interval::new(14, 24);
const DOWN_8: Interval = Interval::new(-7, -12);
const DOWN_M2: Interval = Interval::new(-1, -2);
const DOWN_MIN3: Interval = Interval::new(-2, -3);
const UP_MIN3: Interval = Interval::new(2, 3);
const DOWN_P4: Interval = Interval::new(-3, -5);
const DOWN_P5: Interval = Interval::new(-4, -7);
const DOWN_M6: Interval = Interval::new(-5, -9);
const DOWN_M9: Interval = Interval::new(-8, -14);
const DOWN_M13: Interval = Interval::new(-12, -21);
const UP_MIN7: Interval = Interval::new(6, 10);
const UP_MIN2: Interval = Interval::new(1, 1);
const DOWN_M16: Interval = Interval::new(-15, -26);

/// How a transposing instrument sounds against its written pitch, for tables:
/// `—` for none, `+ 8ve` / `− 8ve ×2` for octaves, else the interval
/// (`− M2` for a B♭ clarinet).
pub fn transposition_name(t: Interval) -> String {
    if t.is_unison() {
        "—".to_string()
    } else if let Some(o) = t.octaves() {
        format!("{} 8ve{}", if o > 0 { "+" } else { "−" }, if o.abs() > 1 { format!(" ×{}", o.abs()) } else { String::new() })
    } else {
        interval_name(t)
    }
}

fn interval_name(iv: Interval) -> String {
    let down = iv.steps < 0 || (iv.steps == 0 && iv.semis < 0);
    let steps = iv.steps.abs();
    let semis = iv.semis.abs();
    let simple_steps = steps % 7;
    let simple_semis = semis - 12 * (steps / 7);
    let quality = match (simple_steps, simple_semis) {
        (0, 0) | (3, 5) | (4, 7) => "P",
        (1, 1) | (2, 3) | (5, 8) | (6, 10) => "m",
        (1, 2) | (2, 4) | (5, 9) | (6, 11) => "M",
        _ => "?",
    };
    format!("{} {}{}", if down { "−" } else { "+" }, quality, steps + 1)
}

use ClefKind::{Alto, Bass, Tenor, Treble, Treble8vb};
use Family::*;
use StaffGrouping::*;

const fn inst(
    id: &'static str,
    aliases: &'static [&'static str],
    name: &'static str,
    short: &'static str,
    family: Family,
    tradition: &'static str,
    clefs: &'static [ClefKind],
    transposition: Interval,
    range: (i32, i32),
) -> Instrument {
    Instrument {
        id,
        aliases,
        name,
        short,
        family,
        tradition,
        clefs,
        transposition,
        range: Some(range),
        staff_lines: 5,
        percussion: false,
        key_signature: true,
        grouping: if clefs.len() > 1 { Brace } else { Single },
        reading: Reading::PLAIN,
    }
}

const fn perc(id: &'static str, aliases: &'static [&'static str], name: &'static str, short: &'static str, family: Family, tradition: &'static str, lines: u8) -> Instrument {
    Instrument {
        id,
        aliases,
        name,
        short,
        family,
        tradition,
        clefs: &[ClefKind::Percussion],
        transposition: P1,
        range: None,
        staff_lines: lines,
        percussion: true,
        key_signature: false,
        grouping: Single,
        reading: Reading::PLAIN,
    }
}

/// A sketch staff: one staff in the given clef, at concert pitch, with no
/// usual range (so no range warnings) and no instrument name on the score.
const fn sketch(id: &'static str, aliases: &'static [&'static str], name: &'static str, clef: &'static [ClefKind]) -> Instrument {
    Instrument { range: None, ..inst(id, aliases, name, "", Sketch, "sketch", clef, P1, (0, 127)) }
}

/// Also read in `clefs`, the more usual first.
const fn reads(mut i: Instrument, clefs: &'static [ClefKind]) -> Instrument {
    i.reading.clefs = clefs;
    i
}

/// Uses 8va lines, past `ledgers` ledger lines above the staff.
const fn high(mut i: Instrument, ledgers: u8) -> Instrument {
    i.reading.octave_above = ledgers;
    i
}

/// Reads `ledgers` ledger lines below its usual clef before a lower one.
const fn low_ledgers(mut i: Instrument, ledgers: u8) -> Instrument {
    i.reading.low_ledgers = ledgers;
    i
}

/// Keyboards and harps: either clef on either staff, and octave lines freely.
const fn two_hands(mut i: Instrument) -> Instrument {
    i.reading = Reading { clefs: &[Treble, Bass], octave_above: 3, octave_below: 3, two_octaves: matches!(i.family, Keyboard), low_ledgers: 0 };
    i
}

const fn no_key(mut i: Instrument) -> Instrument {
    i.key_signature = false;
    i
}

pub static INSTRUMENTS: &[Instrument] = &[
    // ── Orchestral woodwinds ────────────────────────────────────────────
    high(inst("piccolo", &["picc"], "Piccolo", "Picc.", Woodwind, "orchestral", &[Treble], UP_8, (74, 108)), 4),
    high(inst("flute", &["fl"], "Flute", "Fl.", Woodwind, "orchestral", &[Treble], P1, (60, 96)), 4),
    inst("alto-flute", &[], "Alto Flute", "A. Fl.", Woodwind, "orchestral", &[Treble], DOWN_P4, (55, 91)),
    inst("bass-flute", &[], "Bass Flute", "B. Fl.", Woodwind, "orchestral", &[Treble], DOWN_8, (48, 84)),
    inst("oboe", &["ob"], "Oboe", "Ob.", Woodwind, "orchestral", &[Treble], P1, (58, 91)),
    inst("oboe-d-amore", &["oboe-damore"], "Oboe d’Amore", "Ob. d’A.", Woodwind, "orchestral", &[Treble], DOWN_MIN3, (56, 85)),
    inst("english-horn", &["cor-anglais", "eh"], "English Horn", "E. H.", Woodwind, "orchestral", &[Treble], DOWN_P5, (52, 84)),
    inst("clarinet", &["clarinet-bb", "cl"], "Clarinet in B♭", "Cl.", Woodwind, "orchestral", &[Treble], DOWN_M2, (50, 94)),
    inst("clarinet-a", &[], "Clarinet in A", "Cl.", Woodwind, "orchestral", &[Treble], DOWN_MIN3, (49, 93)),
    inst("clarinet-eb", &["eb-clarinet"], "Clarinet in E♭", "E♭ Cl.", Woodwind, "orchestral", &[Treble], UP_MIN3, (55, 98)),
    inst("alto-clarinet", &[], "Alto Clarinet", "Alto Cl.", Woodwind, "band", &[Treble], DOWN_M6, (42, 79)),
    inst("bass-clarinet", &["bcl"], "Bass Clarinet", "B. Cl.", Woodwind, "orchestral", &[Treble], DOWN_M9, (34, 77)),
    reads(inst("bassoon", &["bsn", "fagott"], "Bassoon", "Bsn.", Woodwind, "orchestral", &[Bass], P1, (34, 75)), &[Tenor]),
    reads(inst("contrabassoon", &["cbsn"], "Contrabassoon", "Cbsn.", Woodwind, "orchestral", &[Bass], DOWN_8, (22, 53)), &[Tenor]),
    inst("recorder", &["soprano-recorder"], "Recorder", "Rec.", Woodwind, "early", &[Treble], UP_8, (72, 98)),
    inst("alto-recorder", &["treble-recorder"], "Alto Recorder", "A. Rec.", Woodwind, "early", &[Treble], P1, (65, 91)),
    // ── Saxophones (jazz / concert band) ────────────────────────────────
    inst("soprano-sax", &["soprano-saxophone", "ss"], "Soprano Saxophone", "S. Sax.", Saxophone, "jazz", &[Treble], DOWN_M2, (56, 87)),
    inst("alto-sax", &["alto-saxophone", "as"], "Alto Saxophone", "A. Sax.", Saxophone, "jazz", &[Treble], DOWN_M6, (49, 81)),
    inst("tenor-sax", &["tenor-saxophone", "ts"], "Tenor Saxophone", "T. Sax.", Saxophone, "jazz", &[Treble], DOWN_M9, (44, 76)),
    inst("baritone-sax", &["bari-sax", "baritone-saxophone", "bs"], "Baritone Saxophone", "Bar. Sax.", Saxophone, "jazz", &[Treble], DOWN_M13, (36, 69)),
    inst("bass-sax", &["bass-saxophone"], "Bass Saxophone", "B. Sax.", Saxophone, "jazz", &[Treble], DOWN_M16, (32, 64)),
    // ── Brass ───────────────────────────────────────────────────────────
    no_key(low_ledgers(reads(inst("horn", &["french-horn", "horn-f", "hn"], "Horn in F", "Hn.", Brass, "orchestral", &[Treble], DOWN_P5, (34, 77)), &[Bass]), 4)),
    inst("trumpet", &["trumpet-bb", "tpt"], "Trumpet in B♭", "Tpt.", Brass, "orchestral", &[Treble], DOWN_M2, (52, 82)),
    inst("trumpet-c", &[], "Trumpet in C", "Tpt.", Brass, "orchestral", &[Treble], P1, (54, 84)),
    inst("piccolo-trumpet", &[], "Piccolo Trumpet in B♭", "Picc. Tpt.", Brass, "orchestral", &[Treble], UP_MIN7, (62, 91)),
    inst("soprano-cornet", &[], "Soprano Cornet in E♭", "Sop. Cnt.", Brass, "brass band", &[Treble], UP_MIN3, (57, 87)),
    inst("cornet", &[], "Cornet in B♭", "Cnt.", Brass, "band", &[Treble], DOWN_M2, (52, 82)),
    inst("flugelhorn", &["flugel"], "Flugelhorn", "Flgh.", Brass, "jazz", &[Treble], DOWN_M2, (52, 80)),
    inst("tenor-horn", &["alto-horn"], "Tenor Horn in E♭", "T. Hn.", Brass, "brass band", &[Treble], DOWN_M6, (45, 75)),
    reads(inst("trombone", &["tbn"], "Trombone", "Tbn.", Brass, "orchestral", &[Bass], P1, (40, 72)), &[Tenor]),
    inst("bass-trombone", &["btbn"], "Bass Trombone", "B. Tbn.", Brass, "orchestral", &[Bass], P1, (34, 67)),
    reads(inst("euphonium", &["euph", "baritone-horn"], "Euphonium", "Euph.", Brass, "band", &[Bass], P1, (34, 70)), &[Tenor]),
    inst("contrabass-trombone", &[], "Contrabass Trombone", "Cb. Tbn.", Brass, "orchestral", &[Bass], P1, (26, 60)),
    inst("tuba", &["tba"], "Tuba", "Tba.", Brass, "orchestral", &[Bass], P1, (28, 58)),
    // Brass bands write all but the bass trombone in the treble clef,
    // transposed (Gould, *Behind Bars*: Table 9).
    inst("baritone-tc", &[], "Baritone in B♭", "Bar.", Brass, "brass band", &[Treble], DOWN_M9, (40, 70)),
    inst("euphonium-tc", &[], "Euphonium in B♭", "Euph.", Brass, "brass band", &[Treble], DOWN_M9, (34, 70)),
    inst("trombone-tc", &[], "Trombone in B♭", "Tbn.", Brass, "brass band", &[Treble], DOWN_M9, (40, 72)),
    inst("tuba-eb", &["eb-bass"], "Bass in E♭", "E♭ Bass", Brass, "brass band", &[Treble], DOWN_M13, (27, 60)),
    inst("tuba-bb", &["bb-bass"], "Bass in B♭", "B♭ Bass", Brass, "brass band", &[Treble], DOWN_M16, (22, 55)),
    // ── Percussion ──────────────────────────────────────────────────────
    no_key(inst("timpani", &["timp"], "Timpani", "Timp.", Percussion, "orchestral", &[Bass], P1, (40, 57))),
    perc("snare-drum", &["snare", "sd"], "Snare Drum", "S.D.", Percussion, "orchestral", 1),
    perc("bass-drum", &["gran-cassa"], "Bass Drum", "B.D.", Percussion, "orchestral", 1),
    perc("cymbals", &["crash-cymbals"], "Cymbals", "Cym.", Percussion, "orchestral", 1),
    perc("triangle", &["tri"], "Triangle", "Tri.", Percussion, "orchestral", 1),
    perc("tambourine", &["tamb"], "Tambourine", "Tamb.", Percussion, "orchestral", 1),
    perc("percussion", &["perc"], "Percussion", "Perc.", Percussion, "orchestral", 5),
    perc("drums", &["drumset", "drum-kit", "kit"], "Drum Set", "Dr.", Rhythm, "jazz/popular", 5),
    high(inst("glockenspiel", &["glock", "orchestral-bells"], "Glockenspiel", "Glock.", Percussion, "orchestral", &[Treble], UP_15, (79, 108)), 3),
    high(inst("xylophone", &["xylo"], "Xylophone", "Xyl.", Percussion, "orchestral", &[Treble], UP_8, (65, 108)), 3),
    high(inst("vibraphone", &["vibes", "vib"], "Vibraphone", "Vib.", Percussion, "jazz", &[Treble], P1, (53, 89)), 3),
    Instrument { grouping: Brace, ..high(reads(inst("marimba", &["mar"], "Marimba", "Mar.", Percussion, "orchestral", &[Treble, Bass], P1, (45, 96)), &[Treble, Bass]), 3) },
    inst("tubular-bells", &["chimes"], "Tubular Bells", "T. Bells", Percussion, "orchestral", &[Treble], P1, (60, 77)),
    // ── Keyboards ───────────────────────────────────────────────────────
    two_hands(inst("piano", &["pno", "pf"], "Piano", "Pno.", Keyboard, "orchestral", &[Treble, Bass], P1, (21, 108))),
    reads(inst("organ", &["org"], "Organ", "Org.", Keyboard, "orchestral", &[Treble, Bass, Bass], P1, (36, 96)), &[Treble, Bass]),
    two_hands(inst("harpsichord", &["hpsd", "cembalo"], "Harpsichord", "Hpsd.", Keyboard, "early", &[Treble, Bass], P1, (29, 89))),
    two_hands(inst("celesta", &["cel"], "Celesta", "Cel.", Keyboard, "orchestral", &[Treble, Bass], UP_8, (60, 108))),
    two_hands(inst("harp", &["hp"], "Harp", "Hp.", PluckedStrings, "orchestral", &[Treble, Bass], P1, (23, 104))),
    two_hands(inst("lever-harp", &["celtic-harp", "folk-harp", "irish-harp"], "Lever Harp", "L. Hp.", PluckedStrings, "folk", &[Treble, Bass], P1, (36, 96))),
    two_hands(inst("electric-piano", &["rhodes", "epiano"], "Electric Piano", "E. Pno.", Keyboard, "jazz/popular", &[Treble, Bass], P1, (28, 103))),
    reads(inst("drawbar-organ", &["hammond-organ", "hammond", "jazz-organ"], "Drawbar Organ", "Org.", Keyboard, "jazz/popular", &[Treble, Bass], P1, (36, 96)), &[Treble, Bass]),
    two_hands(inst("keyboard", &["keys"], "Keyboard", "Kbd.", Keyboard, "popular", &[Treble, Bass], P1, (21, 108))),
    two_hands(inst("synth", &["synthesizer"], "Synthesizer", "Synth.", Keyboard, "popular", &[Treble, Bass], P1, (21, 108))),
    reads(inst("accordion", &["acc"], "Accordion", "Acc.", Keyboard, "world", &[Treble, Bass], P1, (29, 96)), &[Treble, Bass]),
    reads(inst("bandoneon", &[], "Bandoneon", "Bdn.", Keyboard, "world (tango)", &[Treble, Bass], P1, (33, 93)), &[Treble, Bass]),
    // ── Strings ─────────────────────────────────────────────────────────
    high(inst("violin", &["vln", "vn", "fiddle"], "Violin", "Vln.", Strings, "orchestral", &[Treble], P1, (55, 103)), 4),
    high(reads(inst("viola", &["vla", "va"], "Viola", "Vla.", Strings, "orchestral", &[Alto], P1, (48, 91)), &[Treble]), 4),
    high(reads(inst("cello", &["violoncello", "vc", "vlc"], "Violoncello", "Vc.", Strings, "orchestral", &[Bass], P1, (36, 81)), &[Tenor, Treble]), 4),
    high(reads(inst("double-bass", &["contrabass", "db", "cb", "upright-bass", "string-bass"], "Double Bass", "Db.", Strings, "orchestral/jazz", &[Bass], DOWN_8, (28, 67)), &[Tenor, Treble]), 4),
    // ── Guitars & plucked ───────────────────────────────────────────────
    high(inst("guitar", &["classical-guitar", "acoustic-guitar", "gtr"], "Guitar", "Gtr.", PluckedStrings, "popular", &[Treble8vb], P1, (40, 88)), 4),
    high(inst("electric-guitar", &["e-guitar", "egtr"], "Electric Guitar", "E. Gtr.", Rhythm, "popular", &[Treble8vb], P1, (40, 88)), 4),
    high(inst("jazz-guitar", &[], "Guitar", "Gtr.", Rhythm, "jazz", &[Treble8vb], P1, (40, 88)), 4),
    high(inst("bass-guitar", &["electric-bass", "e-bass", "bass-gtr"], "Bass", "Bass", Rhythm, "jazz/popular", &[Bass], DOWN_8, (28, 67)), 4),
    inst("mandolin", &["mand"], "Mandolin", "Mand.", PluckedStrings, "folk", &[Treble], P1, (55, 88)),
    inst("banjo", &["bjo"], "Banjo", "Bjo.", PluckedStrings, "folk", &[Treble8vb], P1, (48, 81)),
    inst("ukulele", &["uke"], "Ukulele", "Uke.", PluckedStrings, "popular", &[Treble], P1, (60, 81)),
    inst("lute", &[], "Lute", "Lt.", PluckedStrings, "early", &[Treble8vb], P1, (43, 77)),
    // ── Voices (choral) ─────────────────────────────────────────────────
    inst("soprano", &["s", "sop"], "Soprano", "S.", Voice, "choral", &[Treble], P1, (60, 84)),
    inst("mezzo-soprano", &["mezzo"], "Mezzo-soprano", "Mz.", Voice, "choral", &[Treble], P1, (57, 81)),
    inst("alto", &["a", "contralto"], "Alto", "A.", Voice, "choral", &[Treble], P1, (53, 77)),
    inst("countertenor", &[], "Countertenor", "Ct.", Voice, "choral", &[Treble], P1, (55, 77)),
    inst("tenor", &["t"], "Tenor", "T.", Voice, "choral", &[Treble8vb], P1, (48, 69)),
    inst("baritone", &["bar"], "Baritone", "Bar.", Voice, "choral", &[Bass], P1, (43, 65)),
    inst("bass", &["b", "bass-voice"], "Bass", "B.", Voice, "choral", &[Bass], P1, (40, 64)),
    inst("voice", &["vocals", "vox", "lead-vocal", "melody"], "Voice", "V.", Voice, "popular", &[Treble], P1, (48, 84)),
    // ── World ───────────────────────────────────────────────────────────
    inst("sitar", &[], "Sitar", "Sit.", World, "Hindustani", &[Treble8vb], P1, (48, 84)),
    inst("sarod", &[], "Sarod", "Srd.", World, "Hindustani", &[Treble8vb], P1, (45, 81)),
    inst("bansuri", &[], "Bansuri", "Bans.", World, "Hindustani", &[Treble], P1, (59, 88)),
    perc("tabla", &[], "Tabla", "Tbl.", World, "Hindustani", 2),
    inst("veena", &["vina"], "Veena", "Vna.", World, "Carnatic", &[Treble8vb], P1, (43, 84)),
    inst("oud", &["ud"], "Oud", "Oud", World, "Arabic/Turkish", &[Treble8vb], P1, (38, 77)),
    reads(inst("qanun", &["kanun"], "Qanun", "Qan.", World, "Arabic/Turkish", &[Treble, Bass], P1, (43, 89)), &[Treble, Bass]),
    inst("ney", &["nay"], "Ney", "Ney", World, "Arabic/Persian/Turkish", &[Treble], P1, (57, 88)),
    inst("santur", &["santoor"], "Santur", "Snt.", World, "Persian", &[Treble], P1, (52, 88)),
    inst("tar", &["setar"], "Tar", "Tar", World, "Persian", &[Treble8vb], P1, (48, 79)),
    inst("duduk", &[], "Duduk", "Ddk.", World, "Armenian", &[Treble], P1, (53, 77)),
    perc("darbuka", &["doumbek", "goblet-drum"], "Darbuka", "Darb.", World, "Arabic/Turkish", 1),
    perc("riq", &["daf"], "Riq", "Riq", World, "Arabic", 1),
    inst("erhu", &[], "Erhu", "Erhu", World, "Chinese", &[Treble], P1, (62, 93)),
    inst("pipa", &[], "Pipa", "Pipa", World, "Chinese", &[Treble], P1, (45, 88)),
    reads(inst("guzheng", &["zheng"], "Guzheng", "Zheng", World, "Chinese", &[Treble, Bass], P1, (38, 88)), &[Treble, Bass]),
    inst("dizi", &[], "Dizi", "Dizi", World, "Chinese", &[Treble], P1, (67, 96)),
    inst("koto", &[], "Koto", "Koto", World, "Japanese", &[Treble], P1, (50, 86)),
    inst("shakuhachi", &[], "Shakuhachi", "Shak.", World, "Japanese", &[Treble], P1, (62, 88)),
    inst("shamisen", &[], "Shamisen", "Sham.", World, "Japanese", &[Treble8vb], P1, (47, 79)),
    perc("taiko", &[], "Taiko", "Taiko", World, "Japanese", 1),
    reads(inst("gayageum", &["kayagum"], "Gayageum", "Gay.", World, "Korean", &[Treble], P1, (43, 79)), &[Bass]),
    inst("gamelan", &["saron", "gender"], "Gamelan (Saron)", "Sar.", World, "Indonesian", &[Treble], P1, (60, 84)),
    perc("djembe", &[], "Djembe", "Dj.", World, "West African", 1),
    reads(inst("kora", &[], "Kora", "Kora", World, "West African", &[Treble, Bass], P1, (41, 77)), &[Treble, Bass]),
    inst("balafon", &[], "Balafon", "Bal.", World, "West African", &[Treble], P1, (55, 84)),
    inst("mbira", &["kalimba"], "Mbira", "Mb.", World, "Southern African", &[Treble], P1, (48, 84)),
    inst("steelpan", &["steel-pan", "tenor-pan", "steel-drum"], "Steelpan", "Pan", World, "Caribbean", &[Treble], P1, (60, 88)),
    perc("congas", &["conga"], "Congas", "Cga.", World, "Afro-Cuban", 2),
    perc("bongos", &["bongo"], "Bongos", "Bgo.", World, "Afro-Cuban", 2),
    perc("timbales", &[], "Timbales", "Timb.", World, "Afro-Cuban", 2),
    perc("cajon", &[], "Cajón", "Caj.", World, "Afro-Peruvian", 1),
    inst("charango", &[], "Charango", "Chg.", World, "Andean", &[Treble], P1, (64, 88)),
    inst("quena", &[], "Quena", "Qn.", World, "Andean", &[Treble], P1, (67, 96)),
    inst("bouzouki", &[], "Bouzouki", "Bzk.", World, "Greek/Irish", &[Treble8vb], P1, (48, 84)),
    inst("balalaika", &[], "Balalaika", "Bal.", World, "Russian", &[Treble], P1, (64, 88)),
    inst("tin-whistle", &["whistle", "penny-whistle"], "Tin Whistle", "Wh.", World, "Irish", &[Treble], UP_8, (74, 98)),
    inst("uilleann-pipes", &[], "Uilleann Pipes", "U. P.", World, "Irish", &[Treble], P1, (62, 86)),
    perc("bodhran", &[], "Bodhrán", "Bodh.", World, "Irish", 1),
    no_key(inst("bagpipes", &["highland-pipes", "great-highland-bagpipe"], "Bagpipes", "Pipes", World, "Scottish", &[Treble], UP_MIN2, (68, 82))),
    high(inst("hardanger-fiddle", &["hardingfele"], "Hardanger Fiddle", "Hf.", World, "Norwegian", &[Treble], P1, (57, 96)), 4),
    reads(inst("nyckelharpa", &[], "Nyckelharpa", "Nyck.", World, "Swedish", &[Alto], P1, (48, 84)), &[Treble]),
    inst("harmonica", &["harp-blues", "mouth-organ"], "Harmonica", "Harm.", World, "blues/folk", &[Treble], P1, (60, 96)),
    inst("didgeridoo", &["didjeridu"], "Didgeridoo", "Didj.", World, "Aboriginal Australian", &[Bass], P1, (31, 55)),
    inst("concertina", &[], "Concertina", "Conc.", World, "folk", &[Treble], P1, (55, 96)),
    inst("pan-flute", &["panpipes", "nai"], "Pan Flute", "Pan Fl.", World, "Romanian/Andean", &[Treble], P1, (60, 96)),
    // ── Sketch staves (no range, no name) ───────────────────────────────
    // Music with no instrument is read like a keyboard's, in one staff.
    Instrument { reading: Reading { clefs: &[Bass], octave_above: 3, octave_below: 3, two_octaves: true, low_ledgers: 0 }, ..sketch("sketch", &[], "Sketch", &[Treble]) },
    sketch("sketch-treble", &["treble-staff"], "Sketch (treble clef)", &[Treble]),
    sketch("sketch-bass", &["bass-staff"], "Sketch (bass clef)", &[Bass]),
    sketch("sketch-alto", &["alto-staff"], "Sketch (alto clef)", &[Alto]),
    sketch("sketch-tenor", &["tenor-staff"], "Sketch (tenor clef)", &[Tenor]),
    inst("contra-alto-clarinet", &["contralto-clarinet"], "Contra-alto Clarinet", "C.-a. Cl.", Woodwind, "band", &[Treble], DOWN_M13, (30, 67)),
    inst("contrabass-clarinet", &[], "Contrabass Clarinet", "Cb. Cl.", Woodwind, "orchestral", &[Treble], Interval::new(-15, -26), (22, 65)),
];

/// The instrument id in a part label: the label without its trailing number
/// (`violin1` → `violin`, `alto-sax2` → `alto-sax`). No built-in id ends in a digit.
pub fn instrument_of_handle(handle: &str) -> &str {
    let t = handle.trim_end_matches(|c: char| c.is_ascii_digit());
    if t.is_empty() { handle } else { t }
}

/// The built-in instrument id closest to a misspelled one, for "did you mean".
pub fn suggest(id: &str) -> Option<&'static str> {
    let mut best: Option<(&'static str, usize)> = None;
    for i in INSTRUMENTS {
        for n in std::iter::once(&i.id).chain(i.aliases.iter()) {
            let d = crate::commands::distance(n, id);
            if best.map_or(true, |b| d < b.1) {
                best = Some((i.id, d));
            }
        }
    }
    best.filter(|b| b.1 <= 2.max(id.len() / 4) && id.len() > 2).map(|b| b.0)
}

pub fn lookup(id: &str) -> Option<&'static Instrument> {
    let id = id.to_ascii_lowercase().replace('_', "-");
    INSTRUMENTS
        .iter()
        .find(|i| i.id == id)
        .or_else(|| INSTRUMENTS.iter().find(|i| i.aliases.contains(&id.as_str())))
}

/// A drum/percussion instrument mapped onto a staff.
#[derive(Clone, Copy, Debug, Hash)]
pub struct DrumNote {
    pub names: &'static [&'static str],
    /// Staff position (half-spaces above the middle line) on a 5-line staff.
    pub pos: i32,
    pub head: Notehead,
    /// Default voice: 0 = hands (stems up), 1 = feet (stems down).
    pub voice: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Notehead {
    #[default]
    Normal,
    X,
    CircleX,
    Triangle,
    Diamond,
    /// An open diamond, whatever the note value: the touched note of an
    /// artificial harmonic (Gould).
    DiamondOpen,
    Slash,
}

/// Drum set map following common (PAS / Weinberg) conventions.
pub static DRUMS: &[DrumNote] = &[
    DrumNote { names: &["bd", "kick", "bass-drum"], pos: -3, head: Notehead::Normal, voice: 1 },
    DrumNote { names: &["kick2", "bdl"], pos: -4, head: Notehead::Normal, voice: 1 },
    DrumNote { names: &["sn", "snare", "sd"], pos: 1, head: Notehead::Normal, voice: 0 },
    DrumNote { names: &["ss", "sidestick", "rim"], pos: 1, head: Notehead::CircleX, voice: 0 },
    DrumNote { names: &["hh", "hihat", "hhc"], pos: 5, head: Notehead::X, voice: 0 },
    DrumNote { names: &["hho", "hihat-open"], pos: 5, head: Notehead::CircleX, voice: 0 },
    DrumNote { names: &["hhp", "hihat-pedal", "hf"], pos: -5, head: Notehead::X, voice: 1 },
    DrumNote { names: &["ride", "rd", "cymr"], pos: 4, head: Notehead::X, voice: 0 },
    DrumNote { names: &["rb", "ride-bell", "bell"], pos: 4, head: Notehead::Diamond, voice: 0 },
    DrumNote { names: &["cr", "crash", "cymc"], pos: 6, head: Notehead::X, voice: 0 },
    DrumNote { names: &["spl", "splash"], pos: 7, head: Notehead::X, voice: 0 },
    DrumNote { names: &["ch", "china"], pos: 7, head: Notehead::CircleX, voice: 0 },
    DrumNote { names: &["tomh", "hightom", "ht"], pos: 3, head: Notehead::Normal, voice: 0 },
    DrumNote { names: &["tomm", "midtom", "mt"], pos: 2, head: Notehead::Normal, voice: 0 },
    DrumNote { names: &["ft", "floortom", "toml", "lt"], pos: -1, head: Notehead::Normal, voice: 0 },
    DrumNote { names: &["ftl", "lowfloortom"], pos: -2, head: Notehead::Normal, voice: 0 },
    DrumNote { names: &["cb", "cowbell"], pos: 3, head: Notehead::Triangle, voice: 0 },
    DrumNote { names: &["tamb", "tambourine"], pos: 3, head: Notehead::X, voice: 0 },
    DrumNote { names: &["cl", "clap", "handclap"], pos: 1, head: Notehead::X, voice: 0 },
    DrumNote { names: &["ws", "woodblock", "wb"], pos: 3, head: Notehead::Triangle, voice: 0 },
];

/// Single- and two-line percussion: `hi`/`lo` (or common names) pick the line.
pub static HAND_DRUMS: &[DrumNote] = &[
    DrumNote { names: &["x", "hit", "tone", "open", "na", "ta", "tin", "dum"], pos: 0, head: Notehead::Normal, voice: 0 },
    DrumNote { names: &["hi", "slap", "high", "tek", "tak", "ka", "te", "ti"], pos: 1, head: Notehead::Normal, voice: 0 },
    DrumNote { names: &["lo", "bass", "low", "ge", "ghe", "doum", "dha"], pos: -1, head: Notehead::Normal, voice: 0 },
    DrumNote { names: &["mute", "muted", "ghost"], pos: 0, head: Notehead::X, voice: 0 },
    DrumNote { names: &["rim", "rimshot"], pos: 0, head: Notehead::CircleX, voice: 0 },
];

pub fn lookup_drum(name: &str, lines: u8) -> Option<&'static DrumNote> {
    let table = if lines >= 5 { DRUMS } else { HAND_DRUMS };
    table.iter().find(|d| d.names.contains(&name))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_id_ends_in_a_digit() {
        // Part labels drop a trailing number to find the instrument.
        for i in INSTRUMENTS {
            for n in std::iter::once(&i.id).chain(i.aliases.iter()) {
                assert!(!n.ends_with(|c: char| c.is_ascii_digit()), "{n}");
            }
        }
        assert_eq!(instrument_of_handle("violin2"), "violin");
        assert_eq!(instrument_of_handle("alto-sax12"), "alto-sax");
        assert_eq!(instrument_of_handle("horn"), "horn");
    }

    #[test]
    fn lookups() {
        assert_eq!(lookup("Clarinet").unwrap().id, "clarinet");
        assert_eq!(lookup("vln").unwrap().id, "violin");
        assert_eq!(lookup("alto-sax").unwrap().transposition, DOWN_M6);
        let ids: std::collections::HashSet<_> = INSTRUMENTS.iter().map(|i| i.id).collect();
        assert_eq!(ids.len(), INSTRUMENTS.len(), "duplicate instrument ids");
    }
    #[test]
    fn clef_names() {
        for &(n, c) in ClefKind::NAMES {
            assert_eq!((ClefKind::parse(n), c.name()), (Some(c), n));
        }
    }
    #[test]
    fn sketch_staves() {
        for (id, clef) in [("sketch-treble", ClefKind::Treble), ("sketch-bass", ClefKind::Bass), ("sketch-alto", ClefKind::Alto), ("sketch-tenor", ClefKind::Tenor)] {
            let i = lookup(id).unwrap();
            assert!(i.is_sketch() && i.range.is_none() && !i.transposing(), "{id}");
            assert_eq!(i.clefs, &[clef]);
        }
        // Bare music reads treble and bass; a sketch staff keeps the clef it names.
        assert_eq!(lookup("sketch").unwrap().reading.clefs, &[ClefKind::Bass]);
        assert!(lookup("sketch-treble").unwrap().reading.clefs.is_empty());
    }
    #[test]
    fn reference_pitches() {
        // Violin: B4 on the middle line.
        assert_eq!(lookup("violin").unwrap().reference_pitch(0).diatonic(), 34);
        // Guitar (treble 8vb): sounds B3.
        assert_eq!(lookup("guitar").unwrap().reference_pitch(0).diatonic(), 27);
        // Bb clarinet: written B4 sounds A4.
        assert_eq!(lookup("clarinet").unwrap().reference_pitch(0).diatonic(), 33);
    }
}
