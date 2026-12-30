//! Chord symbols and figured bass, as they are written in Rastrum.

use roxmltree::Node;

use super::read::Element;
use crate::chord_symbols;
use crate::pitch::{Interval, Pitch, STEP_NAMES};
use crate::{figured_bass, numerals};

fn accidental(alter: i32) -> &'static str {
    match alter {
        ..=-2 => "bb",
        -1 => "b",
        0 => "",
        1 => "#",
        _ => "x",
    }
}

/// A note of a chord symbol at sounding pitch.
fn note(n: Node, step: &str, alter: &str, iv: Interval) -> Option<String> {
    let s = STEP_NAMES.iter().position(|c| n.value(step).is_some_and(|t| t.eq_ignore_ascii_case(&c.to_string())))?;
    let alter = n.number::<f64>(alter).unwrap_or(0.0).round() as i8;
    let p = Pitch::new(s as u8, alter.clamp(-2, 2), 4).transpose(iv).simplified();
    Some(format!("{}{}", STEP_NAMES[p.step as usize], accidental(p.alter as i32)))
}

/// What Rastrum writes after the root for a kind of chord, and whether
/// degrees of it go in parentheses as they are.
fn suffix(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "major" => "",
        "minor" => "m",
        "augmented" => "+",
        "diminished" => "dim",
        "dominant" => "7",
        "major-seventh" => "maj7",
        "minor-seventh" => "m7",
        "diminished-seventh" => "dim7",
        "augmented-seventh" => "7#5",
        "half-diminished" => "m7b5",
        "major-minor" => "m(maj7)",
        "major-sixth" => "6",
        "minor-sixth" => "m6",
        "dominant-ninth" => "9",
        "major-ninth" => "maj9",
        "minor-ninth" => "m9",
        "dominant-11th" => "11",
        "major-11th" => "maj11",
        "minor-11th" => "m11",
        "dominant-13th" => "13",
        "major-13th" => "maj13",
        "minor-13th" => "m13",
        "suspended-second" => "sus2",
        "suspended-fourth" => "sus4",
        "power" => "5",
        "pedal" => " ped",
        _ => return None,
    })
}

/// A `<harmony>` as the text of a chord symbol, or `None` if Rastrum has no
/// way to write it.
pub(super) fn chord(n: Node, iv: Interval) -> Option<String> {
    let kind = n.child("kind");
    let name = n.value("kind").unwrap_or("major");
    let printed = kind.and_then(|k| k.attribute("text")).map(str::trim).filter(|t| !t.is_empty());
    if name == "none" {
        return Some("N.C.".into());
    }
    let root = note(n.child("root")?, "root-step", "root-alter", iv)?;
    let bass = n.child("bass").and_then(|b| note(b, "bass-step", "bass-alter", iv)).map(|b| format!("/{b}")).unwrap_or_default();
    let good = |text: String| chord_symbols::parse(&text).map(|_| text);
    // As it is printed, if Rastrum reads that; else by what it is made of.
    if let Some(p) = printed {
        if let Some(text) = good(format!("{root}{p}{bass}")) {
            return Some(text);
        }
    }
    let mut text = format!("{root}{}", suffix(name)?);
    for d in n.all("degree") {
        let value: u8 = d.number("degree-value")?;
        let alter = accidental(d.number::<f64>("degree-alter").unwrap_or(0.0).round() as i32);
        match d.value("degree-type")? {
            "add" if alter.is_empty() => text.push_str(&format!("(add{value})")),
            "add" | "alter" => text.push_str(&format!("({alter}{value})")),
            "subtract" => text.push_str(&format!("(no{value})")),
            _ => return None,
        }
    }
    good(format!("{text}{bass}"))
}

fn sign(name: &str) -> &'static str {
    match name {
        "sharp" => "#",
        "flat" => "b",
        "natural" => "n",
        "double-sharp" | "sharp-sharp" => "##",
        "flat-flat" | "double-flat" => "bb",
        "cross" | "plus" => "+",
        _ => "",
    }
}

/// A `<figured-bass>` as a column of figures, or `None` if it is empty or
/// has signs Rastrum does not know.
pub(super) fn figures(n: Node) -> Option<String> {
    let parens = n.is("parentheses", "yes");
    let rows: Vec<String> = n
        .all("figure")
        .map(|f| {
            let of = |k| f.value(k).unwrap_or("");
            let number = of("figure-number");
            if number.is_empty() && f.child("extend").is_some_and(|e| !e.is("type", "start")) {
                return "-".to_string();
            }
            let stroke = |s: &str| match s {
                "backslash" => "\\",
                "slash" => "/",
                _ => "",
            };
            let (before, after) = (of("prefix"), of("suffix"));
            let stroke = [stroke(before), stroke(after)].concat();
            let row = format!("{}{number}{}{stroke}", sign(before), sign(after));
            match (row.is_empty(), parens) {
                (true, _) => "_".into(),
                (_, true) => format!("({row})"),
                _ => row,
            }
        })
        .collect();
    let text = rows.join(" ");
    figured_bass::parse(&text).filter(|_| rows.iter().any(|r| r != "_")).map(|_| format!("<{text}>"))
}

/// A Roman numeral (`<numeral>` in a `<harmony>`, or a `<function>`), as the
/// text the file prints.
pub(super) fn numeral(n: Node) -> Option<String> {
    let text = match n.child("numeral") {
        Some(numeral) => numeral.child("numeral-root").and_then(|r| r.attribute("text"))?,
        None => n.value("function")?,
    };
    let text = [text, n.child("kind").and_then(|k| k.attribute("text")).unwrap_or("")].concat();
    numerals::parse(text.trim()).map(|_| text.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with<T>(xml: &str, f: impl FnOnce(Node) -> T) -> T {
        f(roxmltree::Document::parse(xml).unwrap().root_element())
    }

    #[test]
    fn chords() {
        let c = |kind: &str, rest: &str| with(&format!("<harmony><root><root-step>B</root-step><root-alter>-1</root-alter></root>{kind}{rest}</harmony>"), |n| chord(n, Interval::UNISON));
        assert_eq!(c("<kind>minor-seventh</kind>", ""), Some("Bbm7".into()));
        assert_eq!(c("<kind text='7'>dominant</kind>", "<bass><bass-step>D</bass-step></bass>"), Some("Bb7/D".into()));
        assert_eq!(c("<kind>dominant</kind>", "<degree><degree-value>9</degree-value><degree-alter>-1</degree-alter><degree-type>add</degree-type></degree>"), Some("Bb7(b9)".into()));
        assert_eq!(c("<kind>Tristan</kind>", ""), None);
    }

    #[test]
    fn every_kind_is_a_chord() {
        for k in ["major", "minor", "augmented", "diminished", "dominant", "major-seventh", "minor-seventh", "diminished-seventh", "augmented-seventh", "half-diminished", "major-minor", "major-sixth", "minor-sixth", "dominant-ninth", "major-ninth", "minor-ninth", "dominant-11th", "major-11th", "minor-11th", "dominant-13th", "major-13th", "minor-13th", "suspended-second", "suspended-fourth", "power", "pedal"] {
            let text = format!("C{}", suffix(k).unwrap());
            assert!(chord_symbols::parse(&text).is_some(), "{text}");
        }
    }

    #[test]
    fn columns_of_figures() {
        let f = |x: &str| with(&format!("<figured-bass>{x}</figured-bass>"), figures);
        assert_eq!(f("<figure><figure-number>6</figure-number></figure><figure><prefix>sharp</prefix><figure-number>4</figure-number></figure>"), Some("<6 #4>".into()));
        assert_eq!(f("<figure><prefix>flat</prefix></figure>"), Some("<b>".into()));
        assert_eq!(f("<figure><figure-number>6</figure-number><suffix>backslash</suffix></figure>"), Some("<6\\>".into()));
        assert_eq!(f("<figure/>"), None);
    }
}
