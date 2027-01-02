//! Directions: dynamics, hairpins, texts, lines, pedals, tempo and rehearsal
//! marks, sorted out into what they are in Rastrum.

use roxmltree::Node;

use super::read::{duration, Element};
use super::Lost;
use crate::commands::DYNAMICS;
use crate::pitch::Frac;
use crate::write::{markup, string, value};

/// What a direction says.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Say {
    /// For every part: a tempo or rehearsal mark, a sign, a text over the
    /// system.
    All(String),
    /// A dynamic, by its name.
    Dynamic(String),
    /// A mark on a note, a text or a pedal: `^"dolce"`, `#ped`.
    Mark(String),
    /// A command before a note: `#pedals(…)`.
    Here(String),
    /// The start of a hairpin or of *cresc.* and its line, its options and its
    /// number; its end with the options that adds.
    Swell(&'static str, Option<String>, String),
    SwellEnd(Option<String>, String),
    /// The start of a line and its options, and its end with what the end
    /// adds to them.
    Line(Vec<String>, String),
    LineEnd(Vec<String>, String),
    /// An octave line: octaves up, its number; 0 ends it.
    Octave(i32, String),
}

/// The dynamics of a `<dynamics>` that Rastrum has.
pub(super) fn dynamics(n: Node) -> Vec<String> {
    n.children()
        .filter(Node::is_element)
        .filter_map(|d| {
            let name = match d.tag_name().name() {
                "other-dynamics" => d.text().unwrap_or("").trim(),
                name => name,
            };
            DYNAMICS.contains(&name).then(|| name.to_string())
        })
        .collect()
}

/// The words of a tempo mark, by how they begin.
const TEMPI: &[&str] = &[
    "adagi", "allegr", "andant", "largh", "largo", "lent", "moderat", "prest", "vivac", "viva", "vivo", "grave", "maestos", "tempo", "a tempo", "langsam", "schnell", "lebhaft", "massig", "mäßig", "mässig", "bewegt", "ruhig", "sehr", "rasch", "vif", "modéré",
    "animé", "swing", "slow", "fast", "medium", "ballad", "bright", "march", "waltz", "meno mosso", "più mosso", "piu mosso", "doppio",
];

/// Whether words read as a jump: they are for everyone.
fn jump(text: &str) -> bool {
    let t = text.to_lowercase();
    ["d.c.", "d.s.", "d. c.", "d. s.", "da capo", "dal segno", "to coda", "al coda"].iter().any(|j| t.starts_with(j)) || matches!(t.as_str(), "fine" | "coda" | "segno")
}

/// Words as Typst markup: italics and bold as in the file.
fn styled(text: &str, italic: bool, bold: bool) -> String {
    let mut out = markup(text);
    if italic {
        out = format!("_{out}_");
    }
    if bold {
        out = format!("*{out}*");
    }
    out
}

fn line_style(n: Node) -> Option<String> {
    match n.attribute("line-type")? {
        s @ ("dashed" | "dotted" | "wavy") => Some(s.into()),
        _ => None,
    }
}

fn hook(n: Node) -> Option<&'static str> {
    match n.attribute("line-end")? {
        "up" => Some("hook-up"),
        "down" => Some("hook-down"),
        "both" => Some("bar"),
        "arrow" => Some("arrow"),
        _ => None,
    }
}

/// Read a direction. `first`: it is of the first staff of the score.
pub(super) fn read(n: Node, first: bool, lost: &mut Lost) -> Vec<Say> {
    let types: Vec<Node> = n.all("direction-type").flat_map(|t| t.children().filter(Node::is_element)).collect();
    let above = !n.is("placement", "below") && (n.is("placement", "above") || !types.iter().any(|t| t.attribute("default-y").and_then(|y| y.parse::<f64>().ok()).is_some_and(|y| y < 0.0)));
    let sound = n.child("sound");
    let system = n.attribute("system").is_some_and(|s| s != "none");
    let words: Vec<Node> = types.iter().filter(|t| t.has_tag_name("words")).copied().collect();
    let text = words.iter().filter_map(|w| w.text()).collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    let low = text.to_lowercase();
    let has = |name: &str| types.iter().any(|t| t.has_tag_name(name) && t.attribute("type") != Some("stop"));
    let number = |t: Node| t.attribute("number").unwrap_or("1").to_string();
    let mut out = vec![];
    let mut spoken = text.is_empty();

    // Tempo: a metronome mark with its words, or words that set a tempo.
    let metronome = types.iter().find(|t| t.has_tag_name("metronome"));
    let beat = metronome.and_then(|m| {
        let beat = duration(m.value("beat-unit")?, m.all("beat-unit-dot").count())?;
        let speed: String = m.value("per-minute")?.chars().filter(|c| !c.is_whitespace()).collect();
        let speed = speed.trim_start_matches(['c', 'a', '.', '~', '=']).replace('–', "-");
        let number = !speed.is_empty() && speed.split('-').all(|s| s.parse::<f64>().is_ok());
        number.then(|| format!("{}={speed}{}", value(beat), if m.is("parentheses", "yes") { ", parens: true" } else { "" }))
    });
    if metronome.is_some() && beat.is_none() {
        lost.add("metronome mark that Rastrum cannot write", "metronome marks that Rastrum cannot write");
    }
    let tempo = sound.is_some_and(|s| s.attribute("tempo").is_some()) || TEMPI.iter().any(|t| low.starts_with(t)) && (first && above || system);
    let plain = !["dashes", "bracket", "wedge", "dynamics"].iter().any(|t| has(t));
    if beat.is_some() || tempo && !text.is_empty() && plain && !jump(&text) {
        let words = if spoken || jump(&text) { String::new() } else { format!("[{}]", markup(&text)) };
        spoken |= !words.is_empty();
        out.push(Say::All(format!("#tempo{}{words}", beat.map(|b| format!("({b})")).unwrap_or_default())));
    }
    if !spoken && plain && (jump(&text) || system) {
        out.push(Say::All(format!("{}{}", if above { "^" } else { "_" }, string(&text))));
        spoken = true;
    }
    let italic = words.first().is_some_and(|w| w.is("font-style", "italic"));
    let bold = words.first().is_some_and(|w| w.is("font-weight", "bold"));

    // Words in one direction with a dynamic, a hairpin, a pedal or the end of a
    // line are the texts before and after it.
    let owner = |t: &Node| match t.tag_name().name() {
        "dynamics" => dynamics(*t).len() == 1,
        "wedge" | "pedal" => true,
        "bracket" => t.attribute("type") == Some("stop"),
        _ => false,
    };
    let others = types.iter().filter(|t| !t.has_tag_name("words")).count();
    let at = types.iter().position(owner).filter(|_| others == 1 && !spoken);
    let side_text = |words: &[Node]| {
        let text = words.iter().filter_map(|w| w.text()).collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
        let bold = words.first().is_some_and(|w| w.is("font-weight", "bold"));
        (!text.is_empty()).then(|| if bold { format!("[{}]", styled(&text, false, true)) } else { string(&text) })
    };
    let (before, after) = at.map_or((None, None), |i| (side_text(&types[..i]), side_text(&types[i + 1..])));
    spoken |= at.is_some();
    let options = || {
        let all: Vec<String> = [("before", &before), ("after", &after)].iter().filter_map(|(k, t)| t.as_ref().map(|t| format!("{k}: {t}"))).collect();
        all.join(", ")
    };
    let with = |name: &str| if before.is_some() || after.is_some() { format!("{name}({})", options()) } else { name.to_string() };

    for t in &types {
        match t.tag_name().name() {
            "rehearsal" => {
                let label = t.text().unwrap_or("").trim();
                if !label.is_empty() {
                    let shape = match t.attribute("enclosure") {
                        Some("circle" | "oval") => "(enclosure: circle)",
                        Some("none") => "(enclosure: none)",
                        _ => "",
                    };
                    out.push(Say::All(format!("#mark{shape}[{}]", markup(label))));
                }
            }
            "segno" => out.push(Say::All("#segno".into())),
            "coda" => out.push(Say::All("#coda".into())),
            "dynamics" => {
                let found = dynamics(*t);
                if found.is_empty() {
                    lost.add("dynamic that Rastrum does not have", "dynamics that Rastrum does not have");
                }
                // Touching the dynamic, which markup does after a `#`.
                let touching = |t: &Option<String>| t.as_ref().map_or(String::new(), |t| if t.starts_with('[') { format!("#{t}") } else { t.clone() });
                out.extend(found.into_iter().map(|d| Say::Dynamic(format!("{}{d}{}", touching(&before), touching(&after)))));
            }
            "wedge" => match t.attribute("type") {
                Some(way @ ("crescendo" | "diminuendo")) => {
                    // Words after its start stand before it all the same.
                    let text = at.and_then(|_| side_text(&words)).map(|t| format!("before: {t}"));
                    out.push(Say::Swell(if way == "crescendo" { "<" } else { ">" }, text, number(*t)))
                }
                Some("stop") => out.push(Say::SwellEnd(at.and_then(|_| side_text(&words)).map(|t| format!("after: {t}")), number(*t))),
                _ => {}
            },
            name @ ("dashes" | "bracket") => match t.attribute("type") {
                Some("start") => {
                    let swell = match () {
                        _ if low.starts_with("cresc") => Some("#cresc"),
                        _ if low.starts_with("dim") => Some("#dim"),
                        _ if low.starts_with("decresc") => Some("#decresc"),
                        _ => None,
                    };
                    // Dashes and brackets are numbered apart from wedges.
                    let id = format!("{name}{}", number(*t));
                    if let (Some(s), "dashes") = (swell, name) {
                        out.push(Say::Swell(s, None, id));
                        spoken = true;
                        continue;
                    }
                    let mut args: Vec<String> = if name == "dashes" { vec!["dashed".into()] } else { line_style(*t).into_iter().collect() };
                    if let Some(h) = hook(*t) {
                        args.push(format!("start: {h}"));
                    }
                    if !spoken {
                        args.push(format!("text: {}", if italic || bold { format!("[{}]", styled(&text, italic, bold)) } else { string(&text) }));
                        spoken = true;
                    }
                    if !above {
                        args.push("placement: below".into());
                    }
                    out.push(Say::Line(args, id));
                }
                Some("stop") => {
                    let id = format!("{name}{}", number(*t));
                    let text = at.and_then(|_| side_text(&words));
                    out.push(Say::LineEnd(hook(*t).map(|h| format!("end: {h}")).into_iter().chain(text.map(|t| format!("end-text: {t}"))).collect(), id));
                }
                _ => {}
            },
            "octave-shift" => {
                let octaves = if t.attribute("size").is_some_and(|s| s.starts_with("15") || s == "16") { 2 } else { 1 };
                match t.attribute("type") {
                    // The notes are drawn lower: *8va*.
                    Some("down") => out.push(Say::Octave(octaves, number(*t))),
                    Some("up") => out.push(Say::Octave(-octaves, number(*t))),
                    Some("stop") => out.push(Say::Octave(0, number(*t))),
                    _ => {}
                }
            }
            "pedal" => match t.attribute("type") {
                Some("start" | "resume" | "sostenuto" | "change") => out.push(Say::Mark(with("#ped"))),
                Some("stop" | "discontinue") => out.push(Say::Mark(with("#pedup"))),
                _ => {}
            },
            "scordatura" => {
                let mut open: Vec<(u8, String)> = t
                    .all("accord")
                    .filter_map(|a| {
                        let alter = a.number::<f64>("tuning-alter").unwrap_or(0.0).round() as i8;
                        let acc = if alter == 0 { String::new() } else { crate::pitch::spell_alter(alter) };
                        Some((a.attribute("string")?.parse().ok()?, format!("{}{acc}{}", a.value("tuning-step")?, a.value("tuning-octave")?)))
                    })
                    .collect();
                // String 1 is the highest.
                open.sort_by_key(|o| std::cmp::Reverse(o.0));
                let text = open.iter().map(|o| o.1.clone()).collect::<Vec<_>>().join(" ");
                let whole = open.iter().rev().zip(1..).all(|(o, n)| o.0 == n);
                match crate::fretted::Tuning::parse(&text, 24) {
                    Ok(_) if whole => out.push(Say::Here(format!("#tuning(strings: \"{text}\")"))),
                    _ => lost.add("tuning that does not give every string", "tunings that do not give every string"),
                }
            }
            "harp-pedals" => {
                let pedal = |step: char| {
                    let p = t.all("pedal-tuning").find(|p| p.value("pedal-step").is_some_and(|s| s.starts_with(step)));
                    let alter = p.and_then(|p| p.number::<f64>("pedal-alter")).unwrap_or(0.0).round() as i8;
                    format!("{}{}", step.to_ascii_lowercase(), if alter == 0 { String::new() } else { crate::pitch::spell_alter(alter) })
                };
                let side = |s: &str| s.chars().map(pedal).collect::<Vec<_>>().join(" ");
                out.push(Say::Here(format!("#pedals(\"{} | {}\")", side("DCB"), side("EFGA"))));
            }
            "words" => {}
            "damp" | "damp-all" | "eyeglasses" | "string-mute" | "image" | "principal-voice" | "percussion" | "accordion-registration" | "staff-divide" | "symbol" | "other-direction" => {
                lost.add("sign or picture that Rastrum does not have", "signs and pictures that Rastrum does not have")
            }
            _ => {}
        }
    }
    if !spoken {
        let side = if above { "^" } else { "_" };
        out.push(Say::Mark(if italic || bold { format!("{side}#markup[{}]", styled(&text, italic, bold)) } else { format!("{side}{}", string(&text)) }));
    }
    out
}

/// A stretch that a hairpin, slur or line covers.
#[derive(Clone, Debug)]
pub(super) struct Span<T> {
    pub from: Frac,
    pub to: Frac,
    pub what: T,
}

/// Names for the spans that need one: those that cross another, so that an
/// end could be taken for the end of the wrong one. `clash(earlier, later)`
/// says which do.
pub(super) fn names<T>(spans: &[T], clash: impl Fn(&T, &T) -> bool) -> Vec<Option<String>> {
    let mut out: Vec<Option<usize>> = vec![None; spans.len()];
    for i in 0..spans.len() {
        let against: Vec<usize> = (0..spans.len()).filter(|&k| k != i && if k < i { clash(&spans[k], &spans[i]) } else { clash(&spans[i], &spans[k]) }).collect();
        if against.iter().any(|&k| k < i) {
            let taken: Vec<usize> = against.iter().filter_map(|&k| out[k]).collect();
            out[i] = (1..).find(|n| !taken.contains(n));
        }
    }
    out.into_iter().map(|n| n.map(|n| if n <= 26 { char::from(b'a' + n as u8 - 1).to_string() } else { format!("s{n}") })).collect()
}
