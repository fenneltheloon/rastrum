//! Chord symbols as `<harmony>`.

use super::part::side;
use super::xml::{Attrs, Xml};
use crate::chord_symbols::{self, Chord, Degree, Kind, Note, Quality, Seventh, Sus, Symbol};
use crate::pitch::STEP_NAMES;

/// The kind of a chord in MusicXML's terms, and the degrees that make up what
/// the kind does not say: added, altered or left out.
fn kind(c: &Chord) -> (&'static str, Vec<(&'static str, i8, u8)>) {
    use Quality::*;
    let mut degrees: Vec<(&'static str, i8, u8)> = vec![];
    let sus = match c.sus {
        Sus::None => None,
        Sus::Two => Some("suspended-second"),
        Sus::Four | Sus::Both => Some("suspended-fourth"),
    };
    let name = if let Some(sus) = sus {
        match c.seventh {
            Seventh::Minor => degrees.push(("add", 0, 7)),
            Seventh::Major => degrees.push(("add", 1, 7)),
            _ => {}
        }
        if c.sus == Sus::Both {
            degrees.push(("add", 0, 2));
        }
        if c.six {
            degrees.push(("add", 0, 6));
        }
        // What is stacked on the seventh.
        degrees.extend([9, 11, 13].into_iter().filter(|d| *d <= c.top && c.seventh != Seventh::None).map(|d| ("add", 0, d)));
        sus
    } else {
        let stacked = |names: [&'static str; 4]| match c.top {
            13.. => names[3],
            11 | 12 => names[2],
            9 | 10 => names[1],
            _ => names[0],
        };
        let mut extended = false;
        let name = match (c.quality, c.seventh) {
            (Power, _) => "power",
            (Major, Seventh::None) if c.six => "major-sixth",
            (Minor, Seventh::None) if c.six => "minor-sixth",
            (Major, Seventh::None | Seventh::Diminished) => "major",
            (Minor, Seventh::None | Seventh::Diminished) => "minor",
            (Major, Seventh::Minor) => {
                extended = true;
                stacked(["dominant", "dominant-ninth", "dominant-11th", "dominant-13th"])
            }
            (Major, Seventh::Major) => {
                extended = true;
                stacked(["major-seventh", "major-ninth", "major-11th", "major-13th"])
            }
            (Minor, Seventh::Minor) => {
                extended = true;
                stacked(["minor-seventh", "minor-ninth", "minor-11th", "minor-13th"])
            }
            (Minor, Seventh::Major) => "major-minor",
            (Diminished, Seventh::Diminished) => "diminished-seventh",
            (Diminished, Seventh::Minor) | (HalfDiminished, _) => "half-diminished",
            (Diminished, Seventh::Major) => {
                degrees.push(("add", 1, 7));
                "diminished"
            }
            (Diminished, Seventh::None) => "diminished",
            (Augmented, Seventh::Minor) => "augmented-seventh",
            (Augmented, Seventh::Major) => {
                degrees.push(("add", 1, 7));
                "augmented"
            }
            (Augmented, _) => "augmented",
        };
        if !extended && c.seventh != Seventh::None {
            degrees.extend([9, 11, 13].into_iter().filter(|d| *d <= c.top).map(|d| ("add", 0, d)));
        }
        if matches!(name, "major-sixth" | "minor-sixth") {
            // Six-nine.
            if c.top == 9 {
                degrees.push(("add", 0, 9));
            }
        } else if c.six {
            degrees.push(("add", 0, 6));
        }
        name
    };
    // The fifth of a kind is already diminished or augmented in some.
    let has_fifth = |alter: i8| match name {
        "diminished" | "diminished-seventh" | "half-diminished" => alter == -1,
        "augmented" | "augmented-seventh" => alter == 1,
        _ => false,
    };
    for Degree { alter, degree } in c.alterations.iter().copied() {
        if degree == 5 && has_fifth(alter) {
            continue;
        }
        // A note of the chord is altered; one above it is added.
        let there = matches!(degree, 3 | 5) || degree == 7 && c.seventh != Seventh::None || degree <= c.top && c.seventh != Seventh::None;
        degrees.push((if there { "alter" } else { "add" }, alter, degree));
    }
    degrees.extend(c.adds.iter().map(|d| ("add", d.alter, d.degree)));
    degrees.extend(c.omits.iter().map(|d| ("subtract", 0, *d)));
    if c.alt && c.alterations.is_empty() {
        // `alt` names no notes: the usual ones.
        degrees.extend([("alter", -1, 5), ("add", -1, 9), ("add", 1, 9), ("add", -1, 13)]);
    }
    (name, degrees)
}

fn note(x: &mut Xml, group: &'static str, step: &str, alter: &str, n: Note) {
    x.open(group, &[]);
    x.leaf(step, &[], &STEP_NAMES[n.step as usize % 7].to_string());
    if n.alter != 0 {
        x.number(alter, n.alter as i64);
    }
    x.close();
}

/// The symbol's text after its root: `m7b5` of `F#m7b5`.
fn suffix(kind: Kind, root: Note) -> String {
    let source = |kind| chord_symbols::source(&Symbol { kind, parens: false });
    let text = source(kind);
    let root = source(Kind::Chord(Chord::major(root)));
    text.strip_prefix(root.as_str()).unwrap_or(&text).trim().to_string()
}

fn chord(x: &mut Xml, c: &Chord) {
    note(x, "root", "root-step", "root-alter", c.root);
    let (name, degrees) = kind(c);
    let text = suffix(Kind::Chord(c.without_bass()), c.root);
    let mut attrs = vec![];
    if !text.is_empty() {
        attrs.push(("text", text.as_str()));
    }
    x.leaf("kind", &attrs, name);
    if let Some(b) = c.bass {
        note(x, "bass", "bass-step", "bass-alter", b);
    }
    for (what, alter, degree) in degrees {
        // The text of the kind already shows them.
        x.open("degree", &[("print-object", "no")]);
        x.number("degree-value", degree as i64);
        x.number("degree-alter", alter as i64);
        x.leaf("degree-type", &[], what);
        x.close();
    }
}

/// Text in a line of symbols that is not one of them.
pub(super) fn words(x: &mut Xml, text: &str, attrs: Attrs, above: bool, staff: Option<&str>) {
    x.open("direction", &[("placement", side(above))]);
    x.open("direction-type", &[]);
    x.leaf("words", attrs, text);
    x.close();
    if let Some(s) = staff {
        x.leaf("staff", &[], s);
    }
    x.close();
}

/// A chord symbol, already at written pitch, for staff `staff`. Text that is
/// not a chord symbol Rastrum reads becomes a text above or below the staff.
pub(super) fn harmony(x: &mut Xml, text: &str, above: bool, staff: Option<&str>) {
    let Some(sym) = chord_symbols::parse(text) else {
        words(x, &chord_symbols::written(text), &[], above, staff);
        return;
    };
    let attrs: Attrs = &[("placement", side(above))];
    x.open("harmony", attrs);
    match &sym.kind {
        Kind::Chord(c) => chord(x, c),
        Kind::Poly(a, b) => {
            chord(x, a);
            chord(x, b);
        }
        Kind::Pedal(n) => {
            note(x, "root", "root-step", "root-alter", *n);
            x.leaf("kind", &[("text", "ped.")], "pedal");
        }
        k @ (Kind::RootOnly(n) | Kind::Modal(n, _)) => {
            note(x, "root", "root-step", "root-alter", *n);
            x.leaf("kind", &[("text", suffix(k.clone(), *n).as_str())], "other");
        }
        Kind::NoChord => {
            x.open("root", &[]);
            x.leaf("root-step", &[("text", "")], "C");
            x.close();
            x.leaf("kind", &[("text", "N.C.")], "none");
        }
    }
    if let Some(s) = staff {
        x.leaf("staff", &[], s);
    }
    x.close();
}
