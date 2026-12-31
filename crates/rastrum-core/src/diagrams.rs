//! Woodwind fingering diagrams: `#fingering-diagram("T 123 G# | 12 Ef")`.
//!
//! The text names what the player holds down: the holes of the left hand, a
//! `|`, those of the right, and any keys by name on the side of the hand that
//! presses them. The instrument decides which holes there are and which keys,
//! as it does for the rest of fingering (see [`crate::fingering`]).

use crate::instruments::{Family, Instrument};
use crate::pitch::STEP_SEMIS;

/// How a hole is covered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hole {
    Open,
    Closed,
    /// `1/`: half covered, or one of a recorder's double holes.
    Half,
    /// `1o`: the ring is down and the hole in it is open.
    Rim,
}

impl Hole {
    pub(crate) fn glyph(self) -> &'static str {
        match self {
            Hole::Open => "windOpenHole",
            Hole::Closed => "windClosedHole",
            Hole::Half => "windHalfClosedHole2",
            Hole::Rim => "windRimOnly",
        }
    }
}

/// What one hand holds down.
#[derive(Clone, Debug, Default, PartialEq, Hash)]
pub struct Hand {
    /// Every finger hole of the hand, from the top of the instrument.
    pub holes: Vec<Hole>,
    /// The labels of the keys its fingers press, and of those of its thumb.
    pub keys: Vec<String>,
    pub thumb_keys: Vec<String>,
}

/// A diagram read for its instrument.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Diagram {
    /// The left thumb's hole, on the instruments that have one.
    pub thumb: Option<Hole>,
    pub left: Hand,
    pub right: Hand,
    pub horizontal: bool,
    /// The diagram in words, for programs that have only text: `T 123 G♯|12 E♭`.
    pub text: String,
}

/// What the left thumb does when `T` is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Thumb {
    /// Covers a hole, which is always drawn.
    Hole,
    /// Presses a key, printed `T`.
    Key,
    /// Has no hole or key called `T`.
    No,
}

/// The holes and keys of an instrument.
#[derive(Clone, Copy)]
struct Fittings {
    thumb: Thumb,
    /// How the right hand's holes are numbered.
    right: &'static str,
    /// The keys of the fingers and of the thumb, for each hand.
    left_keys: &'static str,
    left_thumb: &'static str,
    right_keys: &'static str,
    right_thumb: &'static str,
    /// The keys are known, so another name is probably a mistake.
    known: bool,
    /// Drawn along the staff, as is clearest for flutes (Gould, p. 258).
    horizontal: bool,
}

fn fittings(inst: &Instrument) -> Fittings {
    let base = Fittings { thumb: Thumb::Key, right: "123", left_keys: "", left_thumb: "", right_keys: "", right_thumb: "", known: true, horizontal: false };
    let flute = Fittings { left_keys: "G#", left_thumb: "Bb", horizontal: true, ..base };
    let clarinet = Fittings { thumb: Thumb::Hole, left_keys: "A G# Eb C# E F F#", left_thumb: "R", ..base };
    let oboe = Fittings { thumb: Thumb::No, left_keys: "II III G# Eb F B Bb C# D", left_thumb: "I", right_keys: "G# D F Eb C# C banana", ..base };
    match inst.id {
        "piccolo" => Fittings { right_keys: "Bb tr1 tr2 Eb", ..flute },
        "flute" | "alto-flute" | "bass-flute" => Fittings { right_keys: "Bb tr1 tr2 Eb C# C B gizmo", ..flute },
        "oboe" => oboe,
        // These go down to a written B.
        "english-horn" | "oboe-d-amore" => Fittings { left_keys: "II III G# Eb F B C# D", ..oboe },
        "bassoon" | "contrabassoon" => Fittings {
            thumb: Thumb::No,
            left_keys: "Eb C# highE highEb",
            left_thumb: "W tC# A C D lowD lowC lowB lowBb",
            right_keys: "C# F F# G#",
            right_thumb: "E Bb tF# tG#",
            ..base
        },
        "recorder" | "alto-recorder" => Fittings { thumb: Thumb::Hole, right: "4567", ..base },
        "bass-clarinet" | "contra-alto-clarinet" | "contrabass-clarinet" => {
            Fittings { right_keys: "side1 side2 side3 side4 B E F F# G# Eb D C# C", right_thumb: "tD tC# tC", ..clarinet }
        }
        id if id.contains("clarinet") => Fittings { right_keys: "side1 side2 side3 side4 B E F F# G# Eb", ..clarinet },
        _ if inst.family == Family::Saxophone => Fittings {
            thumb: Thumb::No,
            left_keys: "D Eb F frontF bis G# C# B Bb",
            left_thumb: if inst.id == "baritone-sax" { "oct lowA" } else { "oct" },
            right_keys: "sideE sideC sideBb highF# F# Eb C",
            ..base
        },
        _ => Fittings { known: false, ..base },
    }
}

/// What a key is called before the note it is named after, and how that prints.
/// A thumb key needs no word: it stands on the thumb's side of the diagram.
const PREFIXES: &[(&str, &str)] = &[("low", "low "), ("high", "high "), ("side", "side "), ("front", "front "), ("t", "")];

/// The keys not named after a note, and how they print.
const NAMED: &[(&str, &str)] = &[
    ("r", "R"),
    ("w", "W"),
    ("i", "I"),
    ("ii", "II"),
    ("iii", "III"),
    ("oct", "Oct."),
    ("bis", "bis"),
    ("tr1", "tr. 1"),
    ("tr2", "tr. 2"),
    ("side1", "side 1"),
    ("side2", "side 2"),
    ("side3", "side 3"),
    ("side4", "side 4"),
    ("banana", "banana"),
    ("gizmo", "gizmo"),
];

/// A key's name as one string whatever its spelling (`Ab` and `G#` are the
/// same key), and its label.
fn key(word: &str) -> (String, String) {
    let low = word.to_lowercase();
    if let Some((name, label)) = NAMED.iter().find(|n| n.0 == low) {
        return (name.to_string(), label.to_string());
    }
    for (prefix, shown) in PREFIXES.iter().copied().chain([("", "")]) {
        let Some(note) = low.strip_prefix(prefix) else { continue };
        let mut cs = note.chars();
        let Some(letter @ 'a'..='g') = cs.next() else { continue };
        let step = (letter as usize - 'a' as usize + 5) % 7;
        let Some(alter) = (if cs.as_str().is_empty() { Some(0) } else { crate::pitch::parse_alter(cs.as_str()) }) else { continue };
        let sign = match alter {
            0 => "",
            1 => "♯",
            -1 => "♭",
            _ => continue,
        };
        let pc = (STEP_SEMIS[step] + alter as i32).rem_euclid(12);
        return (format!("{prefix}:{pc}"), format!("{shown}{}{sign}", letter.to_ascii_uppercase()));
    }
    (low, word.to_string())
}

/// A key that the instrument does not have in that hand: printed as written,
/// with a warning.
pub(crate) struct Unknown {
    pub msg: String,
    pub help: String,
}

/// Read a diagram for an instrument. `direction` is `vertical`, `horizontal`
/// or `auto`. An error is a message and a hint.
pub(crate) fn read(text: &str, inst: &Instrument, direction: &str) -> Result<(Diagram, Vec<Unknown>), (String, String)> {
    let fit = fittings(inst);
    let horizontal = match direction {
        "horizontal" => true,
        "vertical" => false,
        _ => fit.horizontal,
    };
    let mut d = Diagram { thumb: (fit.thumb == Thumb::Hole).then_some(Hole::Open), left: Hand::default(), right: Hand::default(), horizontal, text: String::new() };
    let mut unknown = vec![];
    let sides: Vec<&str> = text.split('|').collect();
    if sides.len() > 2 {
        return Err(("a fingering has two hands, so one `|`".into(), "write the left hand, `|`, then the right hand: `\"123 | 12\"`".into()));
    }
    let keys = |right: bool| if right { (fit.right_keys, fit.right_thumb) } else { (fit.left_keys, fit.left_thumb) };
    let has = |list: &str, name: &str| list.split(' ').any(|k| !k.is_empty() && key(k).0 == name);
    let mut thumb_down = false;
    let mut words: Vec<String> = vec![];
    for right in [false, true] {
        let numbers = if right { fit.right } else { "123" };
        let which = if right { "right" } else { "left" };
        let mut hand = Hand { holes: vec![Hole::Open; numbers.len()], ..Hand::default() };
        let mut used: Vec<String> = vec![];
        let mut shown: Vec<String> = vec![];
        for word in sides.get(usize::from(right)).unwrap_or(&"").split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()) {
            let twice = || (format!("`{word}` gives something twice"), "name each hole and key once".to_string());
            // The left thumb: `T`, `T/`, or `0` as recorder players number it.
            let (bare, how) = match word.strip_suffix('/') {
                Some(w) => (w, Hole::Half),
                None => (word, Hole::Closed),
            };
            if matches!(bare, "T" | "t" | "0") && !right && fit.thumb != Thumb::No {
                if std::mem::replace(&mut thumb_down, true) {
                    return Err(twice());
                }
                match fit.thumb {
                    Thumb::Hole => d.thumb = Some(how),
                    _ if how == Hole::Half => return Err((format!("the thumb of {} presses a key, which cannot be half closed", inst.name), "write `T`".into())),
                    _ => hand.thumb_keys.push("T".into()),
                }
                shown.push(word.to_uppercase());
                continue;
            }
            if word.starts_with(|c: char| c.is_ascii_digit()) {
                let mut cs = word.chars().peekable();
                while let Some(c) = cs.next() {
                    let Some(i) = numbers.find(c) else {
                        let (first, last) = (&numbers[..1], &numbers[numbers.len() - 1..]);
                        let msg = if c.is_ascii_digit() { format!("the {which} hand has no hole {c}") } else { format!("`{word}` is not a run of holes") };
                        return Err((msg, format!("the {which} hand's holes are {first} to {last} on {}; `/` after one half closes it, and `o` leaves the hole in its ring open", inst.name)));
                    };
                    let how = match cs.peek() {
                        Some('/') => Hole::Half,
                        Some('o') => Hole::Rim,
                        _ => Hole::Closed,
                    };
                    if how != Hole::Closed {
                        cs.next();
                    }
                    if std::mem::replace(&mut hand.holes[i], how) != Hole::Open {
                        return Err(twice());
                    }
                }
                shown.push(word.to_string());
                continue;
            }
            let (name, label) = key(word);
            if used.contains(&name) {
                return Err(twice());
            }
            let (fingers, thumb) = keys(right);
            let by_thumb = has(thumb, &name);
            if fit.known && !by_thumb && !has(fingers, &name) {
                let (f, t) = keys(!right);
                let help = if has(f, &name) || has(t, &name) {
                    format!("the {} hand presses it: write it {} the `|`", if right { "left" } else { "right" }, if right { "before" } else { "after" })
                } else {
                    let list = [fingers, thumb].iter().flat_map(|l| l.split(' ')).filter(|k| !k.is_empty()).collect::<Vec<_>>().join(", ");
                    if list.is_empty() { format!("{} has no keys to name; it is printed as written", inst.name) } else { format!("the {which} hand's keys are {list}; it is printed as written") }
                };
                unknown.push(Unknown { msg: format!("the {which} hand has no key `{word}` on {}", inst.name), help });
            }
            shown.push(label.clone());
            if by_thumb { &mut hand.thumb_keys } else { &mut hand.keys }.push(label);
            used.push(name);
        }
        words.push(shown.join(" "));
        *if right { &mut d.right } else { &mut d.left } = hand;
    }
    d.text = words.join("|");
    Ok((d, unknown))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::{lookup, INSTRUMENTS};

    fn diagram(inst: &str, text: &str) -> (Diagram, usize) {
        let (d, unknown) = read(text, lookup(inst).unwrap(), "auto").unwrap_or_else(|e| panic!("{inst} {text}: {e:?}"));
        (d, unknown.len())
    }

    #[test]
    fn holes_and_keys_of_each_hand() {
        use Hole::*;
        let (d, unknown) = diagram("flute", "T 123 G# | 12o3/ Ef");
        assert_eq!(unknown, 0);
        assert!(d.horizontal);
        assert_eq!(d.thumb, None);
        assert_eq!(d.left, Hand { holes: vec![Closed; 3], keys: vec!["G♯".into()], thumb_keys: vec!["T".into()] });
        assert_eq!(d.right, Hand { holes: vec![Closed, Rim, Half], keys: vec!["E♭".into()], thumb_keys: vec![] });
        assert_eq!(d.text, "T 123 G♯|12o3/ E♭");
    }

    #[test]
    fn the_instrument_decides() {
        // A clarinet's thumb covers a hole, which shows open too.
        assert_eq!(diagram("clarinet", "").0.thumb, Some(Hole::Open));
        let (d, _) = diagram("clarinet", "T R 1");
        assert_eq!((d.thumb, d.left.thumb_keys), (Some(Hole::Closed), vec!["R".to_string()]));
        assert!(!d.horizontal);
        // A recorder's right hand has four holes, numbered on from the left's.
        let (d, _) = diagram("recorder", "0/ 123 | 456/");
        assert_eq!(d.thumb, Some(Hole::Half));
        assert_eq!(d.right.holes, vec![Hole::Closed, Hole::Closed, Hole::Half, Hole::Open]);
        // The same note under the thumb and under a finger.
        let (d, n) = diagram("bassoon", "W 123 tC# C# | 123 tF# F#");
        assert_eq!((n, d.left.thumb_keys.len(), d.left.keys.len(), d.right.thumb_keys.len(), d.right.keys.len()), (0, 2, 1, 1, 1));
    }

    #[test]
    fn spellings_of_a_key() {
        for w in ["Ab", "af", "A♭", "G#", "gs"] {
            assert_eq!(diagram("clarinet", &format!("123 | 123 {w}")).1, 0, "{w}");
        }
        assert_eq!(diagram("alto-sax", "123 oct | sideBf").0.right.keys, ["side B♭"]);
    }

    #[test]
    fn mistakes() {
        assert_eq!(diagram("oboe", "123 banana | 1").1, 1, "the other hand's key");
        assert_eq!(diagram("oboe", "123 xyz | 1").0.left.keys, ["xyz"]);
        assert_eq!(diagram("ney", "123 xyz | 1").1, 0, "an instrument whose keys are not listed");
        for bad in ["1 | 2 | 3", "14", "11", "1x", "T T", "G# Ab"] {
            assert!(read(bad, lookup("flute").unwrap(), "auto").is_err(), "{bad}");
        }
    }

    /// Every listed key is found again, once, and has a label of its own.
    #[test]
    fn listed_keys_are_read() {
        for inst in INSTRUMENTS.iter().filter(|i| matches!(i.family, Family::Woodwind | Family::Saxophone)) {
            assert!(fittings(inst).known, "{} has no fittings", inst.id);
            let f = fittings(inst);
            for (hand, lists) in [("", [f.left_keys, f.left_thumb]), ("|", [f.right_keys, f.right_thumb])] {
                let all = format!("{hand} {} {}", lists[0], lists[1]);
                let (d, n) = diagram(inst.id, &all);
                assert_eq!(n, 0, "{}: {all}", inst.id);
                assert_eq!(d.left.keys.len() + d.left.thumb_keys.len() + d.right.keys.len() + d.right.thumb_keys.len(), lists.join(" ").split_whitespace().count());
            }
        }
    }
}
