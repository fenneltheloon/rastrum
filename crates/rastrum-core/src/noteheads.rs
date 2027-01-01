//! Notehead shapes, shape notes and note names inside noteheads.
//!
//! The settings are in the `noteheads` style group (`#set noteheads(shape:
//! diamond)`); `#notehead(x)[…]` changes one note or a passage. Every shape is a
//! SMuFL glyph, chosen by the note's value: breve, whole, half or black.

use crate::pitch::Pitch;

/// The notehead shapes, by name: glyphs for a breve, a whole note, a half
/// note and a black (quarter and shorter) note.
pub const SHAPES: &[(&str, [&str; 4])] = &[
    ("normal", ["noteheadDoubleWhole", "noteheadWhole", "noteheadHalf", "noteheadBlack"]),
    ("x", ["noteheadXWhole", "noteheadXWhole", "noteheadXHalf", "noteheadXBlack"]),
    ("circle-x", ["noteheadCircleX", "noteheadCircleX", "noteheadCircleX", "noteheadCircleX"]),
    ("diamond", ["noteheadDiamondWhole", "noteheadDiamondWhole", "noteheadDiamondHalf", "noteheadDiamondBlack"]),
    ("triangle", ["noteheadTriangleUpWhole", "noteheadTriangleUpWhole", "noteheadTriangleUpHalf", "noteheadTriangleUpBlack"]),
    ("triangle-down", ["noteheadTriangleDownWhole", "noteheadTriangleDownWhole", "noteheadTriangleDownHalf", "noteheadTriangleDownBlack"]),
    ("slash", ["noteheadSlashWhiteWhole", "noteheadSlashWhiteWhole", "noteheadSlashWhiteHalf", "noteheadSlashVerticalEnds"]),
    ("square", ["noteheadSquareWhite", "noteheadSquareWhite", "noteheadSquareWhite", "noteheadSquareBlack"]),
    ("plus", ["noteheadPlusDoubleWhole", "noteheadPlusWhole", "noteheadPlusHalf", "noteheadPlusBlack"]),
    ("circled", ["noteheadCircledDoubleWhole", "noteheadCircledWhole", "noteheadCircledHalf", "noteheadCircledBlack"]),
];

/// Other names for shapes, as musicians write them.
const SHAPE_ALIASES: &[(&str, &str)] = &[("cross", "x"), ("default", "normal"), ("harmonic", "diamond")];

/// The shape-note systems (`noteheads.shape-notes`).
pub const SHAPE_NOTE_SYSTEMS: &[&str] = &["none", "four", "aikin", "funk", "walker"];

/// Other names for shape-note systems.
const SYSTEM_ALIASES: &[(&str, &str)] = &[("4", "four"), ("fasola", "four"), ("sacred-harp", "four"), ("7", "aikin"), ("seven", "aikin")];

/// What `noteheads.names` writes in the noteheads.
pub const NAME_STYLES: &[&str] = &["none", "letters", "german", "solfege", "fixed-do"];

/// The shape's canonical name, or `None` for an unknown shape.
pub fn shape_name(s: &str) -> Option<&'static str> {
    let s = s.trim();
    let s = SHAPE_ALIASES.iter().find(|(a, _)| *a == s).map_or(s, |(_, n)| n);
    SHAPES.iter().find(|(n, _)| *n == s).map(|(n, _)| *n)
}

/// The shape-note system's canonical name, or `None` if unknown.
pub fn system_name(s: &str) -> Option<&'static str> {
    let s = s.trim();
    let s = SYSTEM_ALIASES.iter().find(|(a, _)| *a == s).map_or(s, |(_, n)| n);
    SHAPE_NOTE_SYSTEMS.iter().find(|n| **n == s).copied()
}

/// The name style's canonical name, or `None` if unknown.
pub fn names_name(s: &str) -> Option<&'static str> {
    let s = match s.trim() {
        "letter" | "names" => "letters",
        "solfa" | "movable-do" | "solfège" => "solfege",
        s => s,
    };
    NAME_STYLES.iter().find(|n| **n == s).copied()
}

/// Index into a shape's glyphs for a note value (`log`: 0 breve, 1 whole, 2 half, 3+ black).
fn value_index(log: u8) -> usize {
    (log as usize).min(3)
}

/// The glyph of a named shape for a note value.
pub fn shape_glyph(shape: &str, log: u8) -> Option<&'static str> {
    let name = shape_name(shape)?;
    SHAPES.iter().find(|(n, _)| *n == name).map(|(_, g)| g[value_index(log)])
}

/// The step of "do" in a written key of `fifths` sharps (negative: flats):
/// the tonic of its major key. Minor keys and modes share their major
/// key's do, so a minor tonic is la.
pub fn do_step(fifths: i32) -> u8 {
    (fifths * 4).rem_euclid(7) as u8
}

/// The shape of a scale degree (0 = do … 6 = ti) in a shape-note system.
fn shape_of_degree(system: &str, degree: u8, stem_up: bool) -> &'static str {
    // Fa's triangle keeps its upright edge on the stem's side.
    let fa = if stem_up { "TriangleLeft" } else { "TriangleRight" };
    match (system, degree) {
        // Four shapes: fa sol la fa sol la mi.
        ("four", 0 | 3) => fa,
        ("four", 1 | 4) => "Round",
        ("four", 2 | 5) => "Square",
        ("four", _) => "Diamond",
        // Seven shapes share mi, fa, sol and la (except Walker's la).
        (_, 2) => "Diamond",
        (_, 3) => fa,
        (_, 4) => "Round",
        (_, 5) => "Square",
        ("funk", 0) => "MoonLeft",
        ("funk", 1) => "ArrowheadLeft",
        ("funk", _) => "TriangleRoundLeft",
        ("walker", 0) => "Keystone",
        ("walker", 1) => "QuarterMoon",
        ("walker", _) => "IsoscelesTriangle",
        (_, 0) => "TriangleUp",
        (_, 1) => "Moon",
        _ => "TriangleRound",
    }
}

/// The glyph of a shape note: `written` is the note as written, `fifths` the
/// written key signature.
pub fn shape_note_glyph(system: &str, written: Pitch, fifths: i32, log: u8, stem_up: bool) -> Option<&'static str> {
    let system = system_name(system).filter(|s| *s != "none")?;
    let degree = (written.step + 7 - do_step(fifths)) % 7;
    let shape = shape_of_degree(system, degree, stem_up);
    let fill = match log {
        0 => "DoubleWhole",
        1 | 2 => "White",
        _ => "Black",
    };
    let name = format!("noteShape{shape}{fill}");
    crate::glyphs::GLYPH_NAMES.iter().find(|g| **g == name).copied()
}

/// True for a notehead with a name in it (`noteCBlack`, `noteDoHalf`).
pub fn is_named(glyph: &str) -> bool {
    glyph.starts_with("note") && !glyph.starts_with("notehead") && !glyph.starts_with("noteShape")
}

/// The glyph of a notehead with its name in it: a letter (`letters`,
/// `german`) or a syllable (`solfege` from the key's do, `fixed-do` from C).
pub fn name_glyph(style: &str, written: Pitch, fifths: i32, log: u8) -> Option<&'static str> {
    let style = names_name(style).filter(|s| *s != "none")?;
    let value = match log {
        0 | 1 => "Whole",
        2 => "Half",
        _ => "Black",
    };
    const LETTERS: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];
    let name = match style {
        "letters" | "german" => {
            let mut letter = LETTERS[written.step as usize % 7];
            let mut alter = written.alter;
            if style == "german" && written.step == 6 {
                // B♮ is H, B♭ is B, B♯ is H♯.
                if alter == -1 {
                    alter = 0;
                } else {
                    letter = "H";
                }
            }
            // Fonts have the single accidentals only, and no H♭.
            let acc = match alter {
                1 => "Sharp",
                -1 if letter != "H" => "Flat",
                _ => "",
            };
            format!("note{letter}{acc}{value}")
        }
        _ => {
            const MOVABLE: [&str; 7] = ["Do", "Re", "Mi", "Fa", "So", "La", "Ti"];
            const FIXED: [&str; 7] = ["Do", "Re", "Mi", "Fa", "So", "La", "Si"];
            let syllable = if style == "solfege" { MOVABLE[((written.step + 7 - do_step(fifths)) % 7) as usize] } else { FIXED[written.step as usize % 7] };
            format!("note{syllable}{value}")
        }
    };
    crate::glyphs::GLYPH_NAMES.iter().find(|g| **g == name).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn do_follows_the_key() {
        assert_eq!(do_step(0), 0); // C
        assert_eq!(do_step(1), 4); // G
        assert_eq!(do_step(2), 1); // D
        assert_eq!(do_step(-1), 3); // F
        assert_eq!(do_step(-3), 2); // E♭
    }

    #[test]
    fn four_shapes_in_g_major() {
        let g = |step, log| shape_note_glyph("four", Pitch::new(step, 0, 4), 1, log, true).unwrap();
        assert_eq!(g(4, 3), "noteShapeTriangleLeftBlack"); // G: fa
        assert_eq!(g(5, 3), "noteShapeRoundBlack"); // A: sol
        assert_eq!(g(6, 2), "noteShapeSquareWhite"); // B: la
        assert_eq!(g(3, 1), "noteShapeDiamondWhite"); // F♯: mi
    }

    #[test]
    fn seven_shapes() {
        let g = |sys, step| shape_note_glyph(sys, Pitch::new(step, 0, 4), 0, 3, false).unwrap();
        assert_eq!(g("aikin", 0), "noteShapeTriangleUpBlack");
        assert_eq!(g("7", 1), "noteShapeMoonBlack");
        assert_eq!(g("aikin", 3), "noteShapeTriangleRightBlack");
        assert_eq!(g("aikin", 6), "noteShapeTriangleRoundBlack");
        assert_eq!(g("walker", 0), "noteShapeKeystoneBlack");
        assert_eq!(g("funk", 6), "noteShapeTriangleRoundLeftBlack");
    }

    #[test]
    fn names_in_heads() {
        let n = |style, step, alter, fifths| name_glyph(style, Pitch::new(step, alter, 4), fifths, 3).unwrap();
        assert_eq!(n("letters", 0, 1, 0), "noteCSharpBlack");
        assert_eq!(n("german", 6, 0, 0), "noteHBlack");
        assert_eq!(n("german", 6, -1, 0), "noteBBlack");
        assert_eq!(n("solfege", 4, 0, 1), "noteDoBlack");
        assert_eq!(n("fixed-do", 6, 0, 1), "noteSiBlack");
        assert_eq!(n("letters", 2, 2, 0), "noteEBlack");
    }

    fn svg(src: &str) -> String {
        let out = crate::engrave(src, &crate::Options::default()).unwrap();
        assert!(out.diagnostics.iter().all(|d| !d.is_error()), "{:?}", out.diagnostics);
        out.systems.iter().map(|s| s.svg.clone()).collect()
    }

    #[test]
    fn shapes_are_engraved() {
        let s = svg("#key(g, major)\n#set noteheads(shape-notes: four)\n#part(soprano)[ g4 a b c ]");
        assert!(s.contains("g-noteShapeRoundBlack") && s.contains("g-noteShapeSquareBlack") && !s.contains("g-noteheadBlack\""));
        let s = svg("#part(flute)[ #notehead(x)[c4] <d #notehead(diamond)[a']> e f ]");
        assert!(s.contains("g-noteheadXBlack") && s.contains("g-noteheadDiamondBlack") && s.contains("g-noteheadBlack"));
    }

    #[test]
    fn looks_set_in_music_end_with_their_block() {
        let s = svg("#part(flute)[ c4 #voices[ #set noteheads(names: letters) d e ][ g,4 a ] f g ]");
        assert!(s.contains("g-noteDBlack") && s.contains("g-noteEBlack"));
        assert!(!s.contains("g-noteFBlack") && !s.contains("g-noteGBlack") && !s.contains("g-noteABlack"));
        let s = svg("#part(flute)[ #notehead(slash)[ c4 d ] e f ]");
        assert_eq!(s.matches("<use xlink:href=\"#g-noteheadSlashVerticalEnds\"").count(), 2);
        // Set in a part before its staves, they hold in each of them, and add
        // no staff of their own; set in one, they end with it.
        let heads = |src: &str| svg(src).matches("<use xlink:href=\"#g-noteheadSlashVerticalEnds\"").count();
        assert_eq!(heads("#part(piano)[ #set noteheads(shape: slash) #staff[ c4 d ] #staff[ c4 ] ]"), 3);
        assert_eq!(heads("#part(piano)[ #staff[ #set noteheads(shape: slash) c4 d ] #staff[ c4 ] ]"), 2);
        assert_eq!(heads("#part(soprano)[ #set noteheads(shape: slash) c4 d #lyrics[ a b c d ] e f ]\n#part(alto)[ c1 ]"), 4);
        let staves = |src: &str| svg(src).matches("#g-gClef\"").count();
        assert_eq!(staves("#part(piano)[ #set noteheads(shape: slash) #staff[ c4 d ] #staff[ c4 ] ]"), staves("#part(piano)[ #staff[ c4 d ] #staff[ c4 ] ]"));
    }

    #[test]
    fn colours_are_drawn() {
        let s = svg("#set slurs(color: rgb(\"#123456\"))\n#part(flute)[ c4( d) #notehead(color: red)[e] #set notes(color: blue) f ]");
        assert!(s.contains("fill=\"#123456\"") && s.contains("fill=\"#ff4136\"") && s.contains("fill=\"#0074d9\""));
        let diags = crate::check("#part(flute)[ #notehead(color: reddish)[c4] d ]");
        assert!(diags.iter().any(|d| d.is_error()));
        let diags = crate::check("#part(flute)[ #set noteheads(shape: blob) c4 ]");
        assert!(diags.iter().any(|d| d.is_error()));
    }
}
