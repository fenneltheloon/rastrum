//! What is written on notes: articulations, ornaments, techniques,
//! fingerings, noteheads.

use roxmltree::Node;

use super::read::Element;
use super::voices::notations;
use super::Lost;
use crate::write::{string, Sign, Tone};

/// An accidental as an option (`upper: flat`).
fn accidental(name: &str) -> Option<&'static str> {
    Some(match name {
        "flat" => "flat",
        "sharp" => "sharp",
        "natural" => "natural",
        "double-sharp" | "sharp-sharp" => "double-sharp",
        "flat-flat" | "double-flat" => "double-flat",
        _ => return None,
    })
}

/// A command with its options: `trill`, `#trill(upper: flat)`. Those of one
/// word that read as marks need no `#`.
fn command(name: &str, args: &[String]) -> String {
    if args.is_empty() { name.into() } else { format!("#{name}({})", args.join(", ")) }
}

/// How the accidental of a note is asked for by the file.
pub(super) fn sign(n: Node) -> Sign {
    match n.child("accidental") {
        Some(a) if ["cautionary", "parentheses", "editorial", "bracket"].iter().any(|k| a.is(k, "yes")) => Sign::Cautionary,
        _ => Sign::Auto,
    }
}

/// The options of `#notehead` for a note's head.
pub(super) fn head(n: Node, lost: &mut Lost) -> Option<String> {
    let h = n.child("notehead")?;
    let shape = match h.text().unwrap_or("").trim() {
        "normal" | "" => None,
        "x" => Some("x"),
        "circle-x" => Some("circle-x"),
        "circled" => Some("circled"),
        "diamond" => Some("diamond"),
        "triangle" => Some("triangle"),
        "inverted triangle" => Some("triangle-down"),
        "slash" => Some("slash"),
        "square" | "rectangle" => Some("square"),
        "cross" => Some("plus"),
        _ => {
            lost.add("notehead shape that Rastrum chooses for a whole part", "notehead shapes that Rastrum chooses for a whole part");
            None
        }
    };
    let parens = h.is("parentheses", "yes").then_some("parentheses: true");
    let args: Vec<&str> = shape.into_iter().chain(parens).collect();
    (!args.is_empty()).then(|| args.join(", "))
}

/// Fingerings and strings of one note of a chord.
pub(super) fn fingers(n: Node, fretted: bool, tone: &mut Tone) {
    for t in notations(n).filter(|x| x.has_tag_name("technical")).flat_map(|x| x.children().filter(Node::is_element)) {
        let text = t.text().unwrap_or("").trim();
        match t.tag_name().name() {
            "fingering" if text.len() == 1 && text.as_bytes()[0].is_ascii_digit() => match tone.fingering.last_mut().filter(|_| t.is("substitution", "yes")) {
                Some(f) if f.starts_with('-') && !f.contains('#') => f.push_str(&format!("-{text}")),
                _ => tone.fingering.push(format!("-{text}")),
            },
            // An extension, `x2`.
            "fingering" if !fretted && matches!(text.as_bytes(), [b'x', b'1'..=b'4']) => tone.fingering.push(format!("-{text}")),
            "fingering" if !text.is_empty() => tone.fingering.push(format!("-#finger[{}]", crate::write::markup(text))),
            "thumb-position" => tone.fingering.push("-t".into()),
            "pluck" if !text.is_empty() && text.chars().all(|c| "pimac".contains(c)) => tone.fingering.push(format!("+{text}")),
            "string" if fretted => tone.string = text.parse().ok().filter(|s| (1..=12).contains(s)),
            _ => {}
        }
    }
}

/// The marks of a note, chord or rest, from the notations of its notes.
/// `chord`: it has several notes.
pub(super) fn on(nodes: &[Node], out: &mut Vec<String>, lost: &mut Lost) {
    let chord = nodes.len() > 1;
    let mut put = |m: String| {
        if !out.contains(&m) {
            out.push(m);
        }
    };
    let all = || nodes.iter().flat_map(|n| notations(*n));
    for n in all() {
        match n.tag_name().name() {
            "fermata" => {
                let shape = match n.text().unwrap_or("").trim() {
                    "angled" => "short",
                    "square" => "long",
                    "double-angled" => "very-short",
                    "double-square" => "very-long",
                    "half-curve" => "short-henze",
                    "double-dot" => "long-henze",
                    _ => "",
                };
                put(command("fermata", &if shape.is_empty() { vec![] } else { vec![shape.into()] }));
            }
            "arpeggiate" if chord => put(match n.attribute("direction") {
                Some("up") => "#vline(wavy, start: arrow)".into(),
                Some("down") => "#vline(wavy, end: arrow)".into(),
                _ => "#vline(wavy)".into(),
            }),
            "non-arpeggiate" if chord => put("#vline(start: hook, end: hook)".into()),
            "tied" if n.is("type", "let-ring") => put("lv".into()),
            "dynamics" => super::directions::dynamics(n).into_iter().for_each(|d| put(format!("-{d}"))),
            name @ ("glissando" | "slide") if n.is("type", "start") => {
                let mut args = vec![];
                if n.is("line-type", "wavy") {
                    args.push("wavy".to_string());
                }
                if let Some(t) = n.text().map(str::trim).filter(|t| !t.is_empty()) {
                    args.push(format!("text: {}", string(t)));
                }
                let name = if name == "slide" { "slide" } else { "gliss" };
                put(if args.is_empty() { format!("#{name}") } else { command(name, &args) });
            }
            "ornaments" => ornaments(n, &mut put, lost),
            "articulations" => n.children().filter(Node::is_element).for_each(|a| articulation(a, &mut put, lost)),
            "technical" => n.children().filter(Node::is_element).for_each(|t| technique(t, &mut put, lost)),
            _ => {}
        }
    }
}

fn articulation(a: Node, put: &mut dyn FnMut(String), lost: &mut Lost) {
    let text = a.text().unwrap_or("").trim();
    let mark = match a.tag_name().name() {
        "staccato" => "*".into(),
        "tenuto" => "_".into(),
        "accent" => ">".into(),
        "strong-accent" => "^".into(),
        "staccatissimo" | "spiccato" => "staccatissimo".into(),
        "detached-legato" => {
            put("*".into());
            "_".into()
        }
        "breath-mark" => match text {
            "tick" | "upbow" | "salzedo" => format!("#breath({text})"),
            _ => "breath".into(),
        },
        "caesura" => match text {
            "short" | "thick" | "curved" | "single" => format!("#caesura({text})"),
            _ => "caesura".into(),
        },
        "scoop" => "#slide(in: below)".into(),
        "plop" => "#slide(in: above)".into(),
        "doit" => "#slide(out: up)".into(),
        "falloff" => "#slide(out: down)".into(),
        "stress" | "unstress" | "soft-accent" | "other-articulation" => return lost.add("articulation that Rastrum does not have", "articulations that Rastrum does not have"),
        _ => return,
    };
    put(mark);
}

fn ornaments(n: Node, put: &mut dyn FnMut(String), lost: &mut Lost) {
    let signs: Vec<Node> = n.children().filter(Node::is_element).collect();
    let trills = signs.iter().any(|s| s.has_tag_name("trill-mark"));
    for (i, s) in signs.iter().enumerate() {
        // The accidentals that follow a sign are its own.
        let marks = || signs[i + 1..].iter().take_while(|m| m.has_tag_name("accidental-mark"));
        let mut args: Vec<String> = vec![];
        let accidentals = |args: &mut Vec<String>, sides: &[&str]| {
            for m in marks() {
                let side = if m.is("placement", "below") && sides.contains(&"lower") || !sides.contains(&"upper") { "lower" } else { "upper" };
                if let Some(a) = accidental(m.text().unwrap_or("").trim()) {
                    args.push(format!("{side}: {a}"));
                }
            }
        };
        let name = match s.tag_name().name() {
            "trill-mark" => {
                accidentals(&mut args, &["upper"]);
                "trill"
            }
            name @ ("turn" | "delayed-turn" | "vertical-turn" | "inverted-turn" | "delayed-inverted-turn" | "inverted-vertical-turn") => {
                if s.is("slash", "yes") {
                    args.push("slashed".into());
                } else if name.contains("inverted") {
                    args.push("inverted".into());
                }
                accidentals(&mut args, &["upper", "lower"]);
                "turn"
            }
            "mordent" => {
                accidentals(&mut args, &["lower"]);
                "mordent"
            }
            "inverted-mordent" => {
                accidentals(&mut args, &["upper"]);
                "prall"
            }
            // The line after a trill comes with it.
            "wavy-line" if !trills && s.is("type", "start") => "vibrato",
            "tremolo" => {
                lost.add("tremolo", "tremolos");
                continue;
            }
            "shake" | "schleifer" | "haydn" | "other-ornament" => {
                lost.add("ornament that Rastrum does not have", "ornaments that Rastrum does not have");
                continue;
            }
            _ => continue,
        };
        put(command(name, &args));
    }
}

fn technique(t: Node, put: &mut dyn FnMut(String), lost: &mut Lost) {
    put(match t.tag_name().name() {
        "up-bow" => "-u".into(),
        "down-bow" => "-d".into(),
        "open" | "open-string" => "open".into(),
        "stopped" => "stopped".into(),
        "snap-pizzicato" => "snap".into(),
        // The diamond of an artificial harmonic is a note of the chord.
        "harmonic" if t.child("artificial").is_none() && t.child("touching-pitch").is_some() => "#harmonic(natural, note: touched)".into(),
        "harmonic" if t.child("artificial").is_none() && t.child("base-pitch").is_some() => "#harmonic(natural, note: stopped)".into(),
        "harmonic" if t.child("artificial").is_none() && !t.is("print-object", "no") => "#harmonic(natural)".into(),
        "harmonic" => return,
        "bend" => {
            let quarters = (t.number::<f64>("bend-alter").unwrap_or(2.0).abs() * 2.0).round() as i64;
            if quarters == 0 || quarters > 12 {
                return;
            }
            let amount = match (quarters / 4, quarters % 4) {
                (w, 0) => w.to_string(),
                (0, q) => fraction(q),
                (w, q) => format!("{w} {}", fraction(q)),
            };
            // A release belongs to the bend before it.
            match (t.child("pre-bend"), t.child("release")) {
                (Some(_), _) => format!("#prebend({amount})"),
                (_, Some(_)) => return,
                _ => format!("#bend({amount})"),
            }
        }
        "double-tongue" | "triple-tongue" | "hole" | "arrow" | "handbell" | "brass-bend" | "flip" | "smear" | "half-muted" | "harmon-mute" | "golpe" | "tap" | "fingernails" | "heel" | "toe" => {
            return lost.add("playing technique that Rastrum does not have", "playing techniques that Rastrum does not have")
        }
        _ => return,
    });
}

fn fraction(quarters: i64) -> String {
    if quarters == 2 { "1/2".into() } else { format!("{quarters}/4") }
}
