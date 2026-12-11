//! Registry of `\commands`: names, arguments and documentation. The parser
//! uses it for suggestions on typos; the documentation's command reference is
//! generated from it, and a test checks that every example in it parses.

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct CommandDoc {
    /// Canonical name first, then aliases.
    pub names: &'static [&'static str],
    pub args: &'static str,
    pub category: &'static str,
    pub doc: &'static str,
    /// A short music example (inside a part) using the command.
    pub example: &'static str,
}

const fn c(names: &'static [&'static str], args: &'static str, category: &'static str, doc: &'static str, example: &'static str) -> CommandDoc {
    CommandDoc { names, args, category, doc, example }
}

pub const COMMANDS: &[CommandDoc] = &[
    // Dynamics
    c(&["p", "pp", "ppp", "mp", "mf", "f", "ff", "fff", "fp", "sf", "sfz", "sffz", "sfp", "fz", "rf", "rfz", "n", "…"], "", "Dynamics",
      "A dynamic under the preceding note (above it on vocal staves). Any combination from pppppp to ffffff, plus sf, sfz, sffz, sfp, sfpp, fp, fz, rf, rfz, sfzp, n (niente) and pf. A dynamic also ends an unnamed hairpin.",
      "c4\\p d e\\mf f\\sfz"),
    c(&["<", "cresc"], "[@name]", "Dynamics", "Start a crescendo hairpin at the preceding note. A name (`\\<@a`) lets several hairpins overlap.", "c4\\< d e f\\f"),
    c(&[">", "dim", "decresc"], "[@name]", "Dynamics", "Start a diminuendo hairpin at the preceding note.", "c4\\> d e f\\p"),
    c(&["!"], "[@name]", "Dynamics", "End the hairpin (unnamed, or the one with this name) at the preceding note.", "c4\\< d e\\! f"),
    // Articulations
    c(&["staccato"], "", "Articulations", "Staccato dot (shorthand: `*` after the note).", "c4\\staccato d*"),
    c(&["tenuto"], "", "Articulations", "Tenuto line (shorthand: `_`).", "c4\\tenuto d_"),
    c(&["accent"], "", "Articulations", "Accent (shorthand: `>`).", "c4\\accent d>"),
    c(&["marcato"], "", "Articulations", "Marcato (shorthand: `^`).", "c4\\marcato d^"),
    c(&["staccatissimo"], "", "Articulations", "Staccatissimo wedge.", "c4\\staccatissimo d"),
    c(&["fermata"], "", "Articulations", "Fermata over the note or rest.", "c2 d\\fermata"),
    c(&["trill", "tr"], "", "Ornaments", "Trill sign.", "c2\\trill d"),
    c(&["turn"], "", "Ornaments", "Turn.", "c2\\turn d"),
    c(&["mordent"], "", "Ornaments", "Mordent.", "c2\\mordent d"),
    c(&["prall"], "", "Ornaments", "Short trill (pralltriller).", "c2\\prall d"),
    c(&["upbow"], "", "Techniques", "Up-bow.", "c4\\upbow d\\downbow"),
    c(&["downbow"], "", "Techniques", "Down-bow.", "c4\\downbow d"),
    c(&["harmonic", "flageolet"], "", "Techniques", "Harmonic circle.", "c4\\harmonic d"),
    c(&["open"], "", "Techniques", "Open (brass).", "c4\\open d\\stopped"),
    c(&["stopped"], "", "Techniques", "Stopped (+).", "c4\\stopped d"),
    c(&["snap", "snappizz"], "", "Techniques", "Snap (Bartók) pizzicato.", "c4\\snap d"),
    c(&["breath", "breathe"], "", "Techniques", "Breath mark after the note.", "c2\\breath d"),
    c(&["caesura"], "", "Techniques", "Caesura after the note.", "c2\\caesura d"),
    // Text
    c(&["text", "markup", "above"], "\"text\"", "Text", "Italic text above the preceding note.", "c4\\text \"dolce\" d e f"),
    c(&["textbelow", "below", "expr"], "\"text\"", "Text", "Italic text below the preceding note.", "c4\\textbelow \"pizz.\" d e f"),
    c(&["ped", "pedal", "sustainOn"], "", "Text", "Sustain pedal down at the preceding note.", "c2\\ped d\\pedup"),
    c(&["pedup", "unped", "sustainOff"], "", "Text", "Sustain pedal up.", "c2\\ped d\\pedup"),
    // Structure
    c(&["key"], "<tonic> [mode] | none", "Structure", "Key signature from this point. Inside a part it affects that part only; at the top level or in `global { }` it affects every part. Modes: major, minor, dorian, phrygian, lydian, mixolydian, locrian.", "c4 d e f | \\key d major d e f# g"),
    c(&["time"], "<n>/<d> | <a>+<b>/<d> | common | cut", "Structure", "Time signature from this point. Inside a part it affects that part only (staves may have different meters); at the top level or in `global { }` it affects every part.", "\\time 3/4 c4 d e | \\time 6/8 c8 d e f g a"),
    c(&["clef"], "<name>", "Structure", "Clef change: treble, bass, alto, tenor, soprano, mezzosoprano, baritone, treble_8, treble^8, treble^15, bass_8, bass^8, percussion.", "c4 d e f | \\clef bass c,4 b a g"),
    c(&["tempo"], "[\"text\"] [<dur>=<bpm> | (<dur>=<bpm>)]", "Structure", "Tempo mark. The metronome mark is printed in parentheses only when written in parentheses: `\\tempo \"Allegro\" (4=120)`.", "\\tempo \"Andante\" 4=72 c4 d e f"),
    c(&["partial", "pickup", "anacrusis"], "<duration>", "Structure", "Pickup bar of the given length (at the very start).", "\\partial 4 g4 | c d e f"),
    c(&["mark", "rehearsal"], "[\"label\"]", "Structure", "Rehearsal mark: automatic (A, B, C…) or with the given label.", "\\mark c1 | \\mark \"X\" d1"),
    c(&["segno"], "", "Structure", "Segno sign.", "\\segno c1"),
    c(&["coda"], "", "Structure", "Coda sign.", "\\coda c1"),
    c(&["volta", "ending"], "<n> | \"label\"", "Structure", "Volta bracket (first/second ending) starting at this bar.", "|: c1 | \\volta 1 d1 :| \\volta 2 e1 |."),
    c(&["break", "linebreak"], "", "Structure", "Force a system break at the next barline.", "c1 | \\break d1"),
    c(&["ottava", "8va", "8vb", "15ma", "loco"], "<n>", "Structure", "Ottava line: `\\ottava 1` (8va), `-1` (8vb), `2` (15ma), `0` ends it. Pitches stay as written in the input; the notes are drawn an octave lower under the line.", "\\ottava 1 c''4 d e f \\ottava 0 g1"),
    c(&["transpose"], "written | concert", "Structure", "Top level only: engrave transposing instruments at written pitch (default) or concert pitch.", ""),
    // Voices & beams
    c(&["stemup", "voiceOne"], "", "Voices and beams", "Force stems up.", "\\stemup c4 d e f"),
    c(&["stemdown", "voiceTwo"], "", "Voices and beams", "Force stems down.", "\\stemdown c4 d e f"),
    c(&["stemauto", "oneVoice"], "", "Voices and beams", "Automatic stem direction again.", "\\stemup c4 d \\stemauto e f"),
    c(&["nobeam"], "", "Voices and beams", "Keep the preceding note out of automatic beams.", "c8 d\\nobeam e f g a b c"),
    c(&["autobeam"], "on | off", "Voices and beams", "Switch automatic beaming for this voice. With it off, only `[ ]` beams are drawn.", "\\autobeam off c8 d [e f g] a b c"),
    c(&["beamgroups"], "<a>+<b>+… | default", "Voices and beams", "Beat grouping for automatic beams in this voice, in units of the time signature's denominator: `\\beamgroups 3+3+2` in 8/8.", "\\time 8/8 \\beamgroups 3+3+2 c8 d e f g a b c"),
    c(&["grace"], "{ notes } | note", "Voices and beams", "Grace notes before the next note (consecutive eighths are beamed).", "c4 \\grace { d16 e } f4 g a"),
    c(&["acciaccatura", "slashed-grace"], "{ notes } | note", "Voices and beams", "Slashed grace note(s).", "c4 \\acciaccatura d8 e4 f g"),
    c(&["appoggiatura"], "{ notes } | note", "Voices and beams", "Unslashed grace note(s).", "c4 \\appoggiatura d8 e4 f g"),
    c(&["tuplet", "times"], "<n>/<m> { notes }", "Voices and beams", "Tuplet: n notes in the time of m (shorthand `3{ … }`, `5:4{ … }`).", "\\tuplet 3/2 { c8 d e } f4 g a"),
];

/// All command names (including aliases).
pub fn all_names() -> impl Iterator<Item = &'static str> {
    COMMANDS.iter().flat_map(|c| c.names.iter().copied()).filter(|n| *n != "…")
}

/// Suggest the closest known command for a misspelled one.
pub fn suggest(name: &str) -> Option<&'static str> {
    let mut best: Option<(&'static str, usize)> = None;
    for n in all_names() {
        let d = distance(n, name);
        if best.map_or(true, |b| d < b.1) {
            best = Some((n, d));
        }
    }
    best.filter(|b| b.1 <= 2 && name.len() > 2).map(|b| b.0)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push((prev[j] + (ca != *cb) as usize).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}
