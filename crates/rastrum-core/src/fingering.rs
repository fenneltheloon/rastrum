//! Fingering: what a written fingering means for the instrument playing it.
//!
//! The shorthand is the same for every instrument (`c4-3`, `c4^3`, `<c e
//! g>4-135`, `e4+i`), and the instrument decides how it is read, checked,
//! placed and printed: a finger on piano, a finger or open string on violin, a
//! left-hand finger on guitar, a valve combination on trumpet, a slide position
//! on trombone. See [`Kind`].

use crate::diagrams::Diagram;
use crate::ast::{FingerSign, Fingering, Markup, Placement, Span};
use crate::instruments::{Family, Instrument, StaffGrouping};
use crate::style::Style;

/// How an instrument reads fingerings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Fingers 1–5; `t` and `h` are organ pedal toe and heel.
    Keyboard,
    /// The left hand of an accordion: fingers 1–5, with a `c` on the
    /// counter-bass row, and the chord buttons `M m 7 dim`.
    Buttons,
    /// Holes 1–16, blown (`b`) or drawn (`d`).
    Harmonica,
    /// Fingers 0–4; `t` is thumb position (cello and double bass only).
    Bowed { thumb: bool },
    /// Left-hand fingers 0–4 and `t`; right-hand `+p i m a c` or `+1`–`+5`.
    Fretted,
    /// Fingers 1–4.
    Harp,
    /// Valve combinations (`13` is valves 1 and 3), `t` a thumb valve.
    Valves,
    /// Slide positions 1–7, `t` the F attachment.
    Slide,
    /// Anything written, as text.
    Woodwind,
    /// Mallet numbers 1–4 and sticking R, L.
    Mallets,
    /// Sticking R, L.
    Sticking,
    /// Anything written, unchecked.
    Other,
}

impl Kind {
    /// The kind for an instrument; `fretted` when the part has strings and frets.
    pub fn of(inst: &Instrument, fretted: bool) -> Kind {
        if fretted {
            return Kind::Fretted;
        }
        let id = inst.id;
        if id == "harmonica" {
            return Kind::Harmonica;
        }
        match inst.family {
            Family::Keyboard => Kind::Keyboard,
            Family::Strings => Kind::Bowed { thumb: matches!(id, "cello" | "double-bass") },
            Family::PluckedStrings if matches!(id, "harp" | crate::levers::LEVER_HARP) => Kind::Harp,
            Family::Brass if id.contains("trombone") => Kind::Slide,
            Family::Brass => Kind::Valves,
            Family::Woodwind | Family::Saxophone => Kind::Woodwind,
            Family::Percussion | Family::Rhythm | Family::World if inst.percussion => Kind::Sticking,
            Family::Percussion => Kind::Mallets,
            Family::Rhythm if inst.grouping == StaffGrouping::Brace => Kind::Keyboard,
            _ => Kind::Other,
        }
    }

    /// The kind that `fingering.kind` names; none for `auto`.
    pub(crate) fn named(name: &str) -> Option<Kind> {
        Some(match name {
            "keyboard" => Kind::Keyboard,
            "accordion-bass" => Kind::Buttons,
            "harmonica" => Kind::Harmonica,
            "bowed" => Kind::Bowed { thumb: true },
            "fretted" => Kind::Fretted,
            "harp" => Kind::Harp,
            "valves" => Kind::Valves,
            "slide" => Kind::Slide,
            "woodwind" => Kind::Woodwind,
            "mallets" => Kind::Mallets,
            "sticking" => Kind::Sticking,
            "any" => Kind::Other,
            _ => return None,
        })
    }

    /// The kind set for a note, in the music or for the score, if one is.
    pub(crate) fn chosen(look: &crate::ast::Look, style: &Style) -> Option<Kind> {
        Kind::named(look.fingering.as_deref().unwrap_or(&style.fingering.kind))
    }

    /// What a message calls a kind that was chosen.
    pub(crate) fn chosen_name(self) -> &'static str {
        match self {
            Kind::Keyboard => "keyboard fingering",
            Kind::Buttons => "accordion bass fingering",
            Kind::Harmonica => "harmonica fingering",
            Kind::Bowed { .. } => "bowed string fingering",
            Kind::Fretted => "fretted fingering",
            Kind::Harp => "harp fingering",
            Kind::Valves => "valve fingering",
            Kind::Slide => "slide positions",
            Kind::Woodwind => "woodwind fingering",
            Kind::Mallets => "mallet numbers",
            Kind::Sticking => "sticking",
            Kind::Other => "this fingering",
        }
    }

    /// The kind on staff `staff` of the instrument's `staves`: an accordion's
    /// left hand plays buttons.
    pub(crate) fn on_staff(self, inst: &Instrument, staff: usize, staves: usize) -> Kind {
        if inst.id == "accordion" && staves > 1 && staff + 1 == staves { Kind::Buttons } else { self }
    }

    /// The fingers this kind reads one digit at a time: every kind but valves
    /// and holes.
    fn digit_by_digit(self) -> bool {
        !matches!(self, Kind::Valves | Kind::Harmonica)
    }

    /// The highest finger (or position), if the kind has one.
    fn max_digit(self) -> Option<u32> {
        match self {
            Kind::Keyboard | Kind::Buttons => Some(5),
            Kind::Harmonica => Some(16),
            Kind::Bowed { .. } | Kind::Fretted => Some(4),
            Kind::Harp | Kind::Mallets => Some(4),
            Kind::Slide => Some(7),
            Kind::Valves => Some(6),
            _ => None,
        }
    }

    fn min_digit(self) -> u32 {
        match self {
            Kind::Keyboard | Kind::Buttons | Kind::Harmonica | Kind::Harp | Kind::Mallets | Kind::Slide => 1,
            _ => 0,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Keyboard => "keyboard",
            Kind::Buttons => "accordion bass",
            Kind::Harmonica => "harmonica",
            Kind::Bowed { .. } => "bowed string",
            Kind::Fretted => "fretted",
            Kind::Harp => "harp",
            Kind::Valves => "valved brass",
            Kind::Slide => "trombone",
            Kind::Woodwind => "woodwind",
            Kind::Mallets => "mallet",
            Kind::Sticking => "percussion",
            Kind::Other => "this",
        }
    }
}

/// Where a fingering is drawn, relative to its note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Above,
    Below,
    Left,
    Right,
}

/// One printed piece of a fingering.
#[derive(Clone, Debug, PartialEq, Hash)]
pub enum Part {
    /// Text set in the fingering's font: `3`, `T1`, `1–3`, `p`.
    Text(String),
    /// A SMuFL glyph: thumb position, organ toe and heel.
    Glyph(&'static str),
    /// Text with a line under it: a finger on the counter-bass row.
    Ruled(String),
    /// Text in a ring: a harmonica's hole with the slide in.
    Ringed(String),
}

impl Default for Part {
    fn default() -> Part {
        Part::Text(String::new())
    }
}

/// The shift to a finger, drawn as a line before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Shift {
    /// Which way the pitch goes: 1 up, -1 down, 0 neither.
    pub rise: i8,
    /// The notehead and the fingering on the event before that it comes from,
    /// if that has one.
    pub from: Option<(usize, usize)>,
}

/// A fingering as it is drawn on one notehead.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Finger {
    /// What is printed, in order: one part, or several for a substitution
    /// (4–3) or a stacked valve combination.
    pub parts: Vec<Part>,
    /// The parts stand one above the other (stacked valves), not in a row.
    pub stacked: bool,
    /// The parts are one sign, close together: a harmonica's hole and breath.
    pub tight: bool,
    /// The element: `fingering`, `pluck` or `string-number`.
    pub role: &'static str,
    pub side: Side,
    /// The side was written (`^`, `_`, `placement:`); otherwise the layout may
    /// move it to the stem side of a voice that shares the staff.
    pub forced: bool,
    /// In parentheses.
    pub editorial: bool,
    /// Drawn in a circle (string numbers on fretted instruments).
    pub circled: bool,
    /// `-/1`: a line shows the shift to it.
    pub shift: Option<Shift>,
    /// `#fingering[…]`: Typst markup and its options, instead of `parts`.
    pub markup: Option<Markup>,
    /// `#fingering-diagram(…)`: a woodwind's holes and keys, instead of `parts`.
    pub diagram: Option<Box<Diagram>>,
    /// The rules in music it is under.
    pub scope: u32,
    pub tweak: crate::tweak::Tw,
}

/// A problem found while reading a fingering.
pub(crate) struct Problem {
    pub span: Span,
    pub error: bool,
    pub msg: String,
    pub help: String,
}

/// Where a staff's fingerings go by default.
pub(crate) struct Context<'a> {
    pub kind: Kind,
    pub style: &'a Style,
    /// The staff's index in its part and the part's number of notation staves.
    pub staff: usize,
    pub staves: usize,
    /// The part shows a tab staff, which already tells the string.
    pub has_tab: bool,
    /// The staff is a tab staff without notation.
    pub on_tab: bool,
    pub instrument: &'static str,
    /// The instrument itself, for its holes and keys.
    pub inst: &'a Instrument,
}

impl Context<'_> {
    fn default_side(&self, pluck: bool) -> Side {
        let st = self.style;
        if self.on_tab && !pluck {
            return match st.fingering.tab.as_str() {
                "above" => Side::Above,
                "below" => Side::Below,
                _ => Side::Left,
            };
        }
        let written = if pluck { st.pluck.placement.as_str() } else { st.fingering.placement.as_str() };
        match written {
            "above" => return Side::Above,
            "below" => return Side::Below,
            "left" => return Side::Left,
            _ => {}
        }
        if pluck {
            return Side::Above;
        }
        match self.kind {
            Kind::Keyboard | Kind::Harp => {
                if self.staves > 1 && self.staff + 1 == self.staves {
                    Side::Below
                } else {
                    Side::Above
                }
            }
            Kind::Fretted => Side::Left,
            Kind::Mallets | Kind::Harmonica | Kind::Buttons => Side::Below,
            _ => Side::Above,
        }
    }

    fn side(&self, f: &Fingering, pluck: bool) -> (Side, bool) {
        match (f.side, f.placement) {
            (Some("left"), _) => (Side::Left, true),
            (Some("right"), _) => (Side::Right, true),
            (_, Placement::Above) => (Side::Above, true),
            (_, Placement::Below) => (Side::Below, true),
            _ => (self.default_side(pluck), false),
        }
    }
}

/// One finger read from the signs: what it prints and whether it is an organ
/// pedal mark.
#[derive(Default)]
struct Read {
    part: Part,
    /// The rest of the sign: a hole's breath.
    more: Vec<Part>,
    /// A chord button of an accordion, which goes above the staff.
    button: bool,
    pedal: bool,
    /// A shift leads to it.
    shift: bool,
}

/// The signs of a fingering, read for the instrument: one entry per finger
/// (a chord's fingers, or the fingers of a substitution).
fn read_signs(f: &Fingering, cx: &Context, problems: &mut Vec<Problem>) -> Vec<Read> {
    let kind = cx.kind;
    let mut out = vec![];
    let warn = |problems: &mut Vec<Problem>, msg: String, help: String| problems.push(Problem { span: f.span, error: false, msg, help });
    if f.pluck {
        if !matches!(kind, Kind::Fretted | Kind::Other) {
            warn(problems, format!("right-hand fingers (`+`) are for fretted instruments, not {}", cx.instrument), "write a fingering with `-`, e.g. `c4-3`".into());
        }
        for s in &f.signs {
            let shown = match s {
                FingerSign::Letter(c) => pluck_letter(*c, cx.style),
                FingerSign::Digits(d) => pluck_digit(d, cx.style),
                FingerSign::Thumb(_) => "p".to_string(),
                FingerSign::Word(w) => w.clone(),
            };
            out.push(Read { part: Part::Text(shown), ..Read::default() });
        }
        return out;
    }
    if !f.shifts.is_empty() && !matches!(kind, Kind::Bowed { .. } | Kind::Fretted | Kind::Other) {
        warn(problems, format!("shift lines (`/`) are for string instruments, not {}", cx.instrument), "write the finger without `/`, e.g. `c4-1`".into());
    }
    if !f.extended.is_empty() && !matches!(kind, Kind::Bowed { .. } | Kind::Other) {
        warn(problems, format!("extensions (`x`) are for bowed string instruments, not {}", cx.instrument), "write the finger without `x`, e.g. `c4-2`".into());
    }
    for (i, s) in f.signs.iter().enumerate() {
        let first = out.len();
        match s {
            FingerSign::Digits(d) => {
                let digits: Vec<String> = if kind.digit_by_digit() { d.chars().map(|c| c.to_string()).collect() } else { vec![d.clone()] };
                for g in digits {
                    if kind == Kind::Buttons && g == "7" {
                        out.push(Read { part: Part::Text(g), button: true, ..Read::default() });
                        continue;
                    }
                    if let (Some(max), Kind::Valves) = (kind.max_digit(), kind) {
                        if g.chars().any(|c| c.to_digit(10).unwrap_or(0) > max) {
                            warn(problems, format!("valve {g} is past the valves of {}", cx.instrument), format!("valves are numbered 1–{max}, and 0 is open"));
                        }
                    } else if let Some(max) = kind.max_digit() {
                        let n = g.parse::<u32>().unwrap_or(0);
                        if n > max || n < kind.min_digit() {
                            let what = match kind {
                                Kind::Slide => "positions",
                                Kind::Harmonica => "holes",
                                _ => "fingers",
                            };
                            warn(problems, format!("{} {what} are {}–{max}, but this one is {n}", kind.name(), kind.min_digit()), "it is printed as written".into());
                        }
                    }
                    out.push(Read { part: Part::Text(if kind == Kind::Valves { valve_text(&g, cx.style) } else { g }), ..Read::default() });
                }
            }
            FingerSign::Thumb(d) => match kind {
                Kind::Keyboard => out.push(Read { part: Part::Glyph(if f.placement == Placement::Below { "keyboardPedalToe2" } else { "keyboardPedalToe1" }), pedal: true, ..Read::default() }),
                Kind::Bowed { thumb } => {
                    if !thumb {
                        warn(problems, format!("{} has no thumb position", cx.instrument), "thumb position (`t`) is for cello and double bass".into());
                    }
                    out.push(Read {
                        part: match cx.style.fingering.thumb.as_str() {
                            "T" => Part::Text("T".into()),
                            "+" => Part::Text("+".into()),
                            _ => Part::Glyph("stringsThumbPosition"),
                        },
                        ..Read::default()
                    });
                    for c in d.chars() {
                        out.push(Read { part: Part::Text(c.to_string()), ..Read::default() });
                    }
                }
                Kind::Valves => out.push(Read { part: Part::Text(format!("T{}", if d.is_empty() { String::new() } else { valve_text(d, cx.style) })), ..Read::default() }),
                _ => out.push(Read { part: Part::Text(format!("T{d}")), ..Read::default() }),
            },
            FingerSign::Word(w) if w.starts_with(|c: char| c.is_ascii_digit()) => {
                let hole: String = w.chars().take_while(char::is_ascii_digit).collect();
                if kind != Kind::Harmonica {
                    warn(problems, format!("`{w}` is a hole of a harmonica, and this is {}", cx.instrument), "it is printed as written; a finger is a number alone, e.g. `c4-4`".into());
                } else if !hole.parse::<u32>().is_ok_and(|n| (1..=16).contains(&n)) {
                    warn(problems, format!("a harmonica has no hole {hole}"), "holes are numbered from 1, at the low end, to 10, 12 or 16".into());
                }
                out.push(breath(hole.clone(), &w[hole.len()..], cx.style));
            }
            FingerSign::Word(w) => {
                let button = !w.starts_with('c');
                let shown = match w.as_str() {
                    "dim" => "d",
                    w => w.trim_start_matches('c'),
                };
                if kind != Kind::Buttons {
                    let what = if button { "a chord button" } else { "a finger on the counter-bass row" };
                    warn(problems, format!("`{w}` is {what} of an accordion's left hand, and this is {}", cx.instrument), "write it on the lower staff of `#part(accordion)`".into());
                }
                let shown = shown.to_string();
                out.push(Read { part: if button { Part::Text(shown) } else { Part::Ruled(shown) }, button, ..Read::default() });
            }
            FingerSign::Letter('h') => {
                if kind != Kind::Keyboard {
                    warn(problems, format!("`h` (heel) is an organ pedal mark, not a {} fingering", kind.name()), "it is printed as written".into());
                    out.push(Read { part: Part::Text("h".into()), ..Read::default() });
                } else {
                    out.push(Read { part: Part::Glyph(if f.placement == Placement::Below { "keyboardPedalHeel2" } else { "keyboardPedalHeel1" }), pedal: true, ..Read::default() });
                }
            }
            FingerSign::Letter(c) => {
                if !matches!(kind, Kind::Mallets | Kind::Sticking | Kind::Other) {
                    warn(problems, format!("sticking (`{c}`) is for percussion, not {}", cx.instrument), "it is printed as written".into());
                }
                out.push(Read { part: Part::Text(c.to_string()), ..Read::default() });
            }
        }
        if let Some(r) = out.get_mut(first).filter(|_| f.shifts.contains(&i)) {
            r.shift = true;
        }
        if let Some(Read { part: Part::Text(t), .. }) = out.get_mut(first).filter(|_| f.extended.contains(&i)) {
            let mark = &cx.style.fingering.extension;
            // `x2`, but `ext. 2`.
            let gap = if mark.chars().count() > 1 && !mark.ends_with(' ') { "\u{a0}" } else { "" };
            t.insert_str(0, &format!("{mark}{gap}"));
        }
    }
    out
}

/// A harmonica's hole with its breath, `4` and `d''`, as printed
/// (`fingering.harmonica`): the direction, the bends, `o` for an overblow or
/// overdraw and `s` for the slide, which puts the hole in a ring.
fn breath(hole: String, signs: &str, st: &Style) -> Read {
    let blow = signs.starts_with('b');
    let slide = signs.ends_with('s');
    let mut after: String = "'".repeat(signs.matches('\'').count());
    if signs.contains('o') {
        after.push('°');
    }
    let ringed = |t: String| if slide { Part::Ringed(t) } else { Part::Text(t) };
    let (part, mut more) = match st.fingering.harmonica.as_str() {
        "signs" => (Part::Text(if blow { "+" } else { "−" }.into()), vec![ringed(hole)]),
        "letters" => (ringed(hole), vec![Part::Text(if blow { "B" } else { "D" }.into())]),
        _ => (ringed(hole), vec![Part::Glyph(if blow { "arrowBlackUp" } else { "arrowBlackDown" })]),
    };
    if !after.is_empty() {
        more.push(Part::Text(after));
    }
    Read { part, more, ..Read::default() }
}

/// A plucking finger as printed: as written, or converted by `pluck.style`.
fn pluck_letter(c: char, st: &Style) -> String {
    let pinky = || st.pluck.pinky.clone();
    let letter = if matches!(c, 'c' | 'e' | 'x') { pinky() } else { c.to_string() };
    if st.pluck.style == "numbers" {
        let n = match c {
            'p' => 1,
            'i' => 2,
            'm' => 3,
            'a' => 4,
            _ => 5,
        };
        return n.to_string();
    }
    letter
}

fn pluck_digit(d: &str, st: &Style) -> String {
    if st.pluck.style == "letters" {
        return match d {
            "1" => "p".into(),
            "2" => "i".into(),
            "3" => "m".into(),
            "4" => "a".into(),
            _ => st.pluck.pinky.clone(),
        };
    }
    d.to_string()
}

/// A valve combination as printed (`valves` setting): `1–3`, `13`, `1+3`;
/// stacked combinations are split by the layout.
fn valve_text(d: &str, st: &Style) -> String {
    let digits: Vec<String> = d.chars().map(|c| c.to_string()).collect();
    match st.fingering.valves.as_str() {
        "inline" | "stacked" => digits.concat(),
        "plus" => digits.join("+"),
        _ => digits.join("–"),
    }
}

/// Read the fingerings of one event: those written on each pitch (in
/// `pitch_src`, by head) and those written after the note or chord. Returns
/// the fingers of each head.
pub(crate) fn resolve(pitch_src: &[Vec<Fingering>], event_src: &[Fingering], pitch: Option<i32>, cx: &Context, problems: &mut Vec<Problem>) -> Vec<Vec<Finger>> {
    let n = pitch_src.len();
    let mut out: Vec<Vec<Finger>> = vec![vec![]; n];
    if n == 0 {
        return out;
    }
    let make = |f: &Fingering, reads: Vec<Read>, cx: &Context| -> Finger {
        let shift = (reads.first().is_some_and(|r| r.shift) || (f.text.is_some() && !f.shifts.is_empty())).then(Shift::default);
        // Holes one after another on a note stay one row.
        let tight = reads.iter().any(|r| !r.more.is_empty());
        let button = reads.first().is_some_and(|r| r.button);
        let parts = reads.into_iter().flat_map(|r| std::iter::once(r.part).chain(r.more)).collect();
        let (side, forced) = match cx.side(f, f.pluck) {
            (_, false) if button => (Side::Above, true),
            s => s,
        };
        let stacked = cx.kind == Kind::Valves && cx.style.fingering.valves == "stacked";
        Finger { parts, stacked, tight, role: if f.pluck { "pluck" } else { "fingering" }, side, forced, editorial: f.editorial, circled: false, shift, markup: None, diagram: None, scope: f.scope, tweak: f.tweak.clone() }
    };
    let pedal_check = |reads: &[Read], f: &Fingering, problems: &mut Vec<Problem>| {
        if reads.iter().any(|r| r.pedal) && f.placement == Placement::Auto {
            problems.push(Problem { span: f.span, error: true, msg: "an organ pedal mark needs a side".into(), help: "write `^t` above the note for the right foot, `_t` below it for the left".into() });
        }
    };
    // The later fingers of a substitution take over without a shift.
    let shift_check = |reads: &[Read], f: &Fingering, problems: &mut Vec<Problem>| {
        if reads.iter().skip(1).any(|r| r.shift) {
            problems.push(Problem { span: f.span, error: true, msg: "a shift line goes before the first finger of a note".into(), help: "write `-/1`, or `-/4-3` for a shift to a finger that another takes over from".into() });
        }
    };
    // On each pitch: the signs are a substitution on that note.
    for (hi, list) in pitch_src.iter().enumerate() {
        for f in list {
            let (buttons, reads): (Vec<_>, Vec<_>) = read_signs(f, cx, problems).into_iter().partition(|r| r.button);
            out[hi].extend(buttons.into_iter().map(|b| make(f, vec![b], cx)));
            pedal_check(&reads, f, problems);
            if !reads.is_empty() {
                shift_check(&reads, f, problems);
                out[hi].push(make(f, reads, cx));
            }
        }
    }
    for f in event_src {
        if let Some((text, direction)) = &f.diagram {
            let st = &cx.style.fingering_diagram;
            if !matches!(cx.kind, Kind::Woodwind | Kind::Other) {
                problems.push(Problem { span: f.span, error: false, msg: format!("fingering diagrams are for woodwinds, not {}", cx.instrument), help: "it is drawn as three holes for each hand".into() });
            }
            let direction = if direction.is_empty() { &st.direction } else { direction };
            // Without a text, the note's basic fingering.
            let text = match (text.as_deref(), pitch.and_then(|p| crate::diagrams::basic(cx.inst, p))) {
                (Some(t), _) => t,
                (None, Some(t)) => t,
                (None, None) => {
                    problems.push(Problem { span: f.span, error: true, msg: format!("no basic fingering is known for this note on {}", cx.instrument), help: "write what is held down, left hand, `|`, right hand: `#fingering-diagram(\"123 | 12\")`".into() });
                    continue;
                }
            };
            match crate::diagrams::read(text, cx.inst, direction) {
                Ok((d, unknown)) => {
                    problems.extend(unknown.into_iter().map(|u| Problem { span: f.span, error: false, msg: u.msg, help: u.help }));
                    let mut fin = make(f, vec![], cx);
                    fin.role = "fingering-diagram";
                    fin.side = match f.placement {
                        Placement::Above => Side::Above,
                        Placement::Below => Side::Below,
                        _ if st.placement == "below" => Side::Below,
                        _ => Side::Above,
                    };
                    fin.diagram = Some(Box::new(d));
                    out[n - 1].push(fin);
                }
                Err((msg, help)) => problems.push(Problem { span: f.span, error: true, msg, help }),
            }
            continue;
        }
        if let Some(m) = &f.text {
            // Text goes on the note at the side it is printed on.
            let mut fin = make(f, vec![], cx);
            fin.markup = Some(m.clone());
            let hi = if fin.side == Side::Below { 0 } else { n - 1 };
            out[hi].push(fin);
            continue;
        }
        // The letter of a chord button belongs to the whole event.
        let (buttons, reads): (Vec<_>, Vec<_>) = read_signs(f, cx, problems).into_iter().partition(|r| r.button);
        out[n - 1].extend(buttons.into_iter().map(|b| make(f, vec![b], cx)));
        pedal_check(&reads, f, problems);
        if reads.is_empty() {
            continue;
        }
        if n == 1 && !(f.chord && reads.len() > 1) {
            shift_check(&reads, f, problems);
            out[0].push(make(f, reads, cx));
        } else if reads.len() == n {
            // One per note, lowest first (heads are sorted from the lowest).
            for (hi, r) in reads.into_iter().enumerate() {
                out[hi].push(make(f, vec![r], cx));
            }
        } else {
            problems.push(Problem {
                span: f.span,
                error: true,
                msg: format!("{} fingers for a chord of {n} notes", reads.len()),
                help: "after a chord, give one finger per note from the lowest; write a substitution on its pitch, `<c-4-3 e g>`".into(),
            });
        }
    }
    out
}

/// Find where the shifts of a voice come from. On a fretted instrument the
/// line belongs to a finger that stays on its string, so it is the last note
/// that finger played, if there was one; otherwise it is the note before.
pub(crate) fn resolve_shifts(events: &mut [crate::model::Event], fretted: impl Fn(&crate::model::Event) -> bool) {
    use crate::model::EvKind;
    for ei in 0..events.len() {
        let (before, now) = events.split_at_mut(ei);
        let e = &mut now[0];
        if !e.heads.iter().any(|h| h.fingers.iter().any(|f| f.shift.is_some())) {
            continue;
        }
        let guide = fretted(e);
        let n = e.heads.len();
        for (hi, h) in e.heads.iter_mut().enumerate() {
            let pitch = h.pitch.semitones();
            for f in h.fingers.iter_mut().filter(|f| f.shift.is_some()) {
                let finger = f.parts.first();
                let played = |e: &crate::model::Event| {
                    let all = e.heads.iter().enumerate().flat_map(|(hi, h)| h.fingers.iter().enumerate().map(move |(fi, f)| (hi, fi, f)));
                    all.filter(|(_, _, f)| f.role == "fingering" && f.diagram.is_none()).find(|(_, _, f)| finger.is_some() && f.parts.last() == finger).map(|(hi, fi, _)| (hi, fi))
                };
                let notes = || before.iter().enumerate().rev().filter(|(_, e)| e.kind == EvKind::Note && !e.heads.is_empty());
                let same = notes().take(if guide { usize::MAX } else { 1 }).find_map(|(i, e)| Some((i, played(e)?)));
                let (i, from_head, from) = match (same, notes().next()) {
                    (Some((i, at)), _) => (i, at.0, Some(at)),
                    // Another finger, or none: the note in the same place of
                    // the chord.
                    (None, Some((i, p))) => {
                        let hi = if n == p.heads.len() { hi } else { p.heads.len() - 1 };
                        (i, hi, p.heads[hi].fingers.iter().position(|f| f.role == "fingering" && f.diagram.is_none()).map(|fi| (hi, fi)))
                    }
                    (None, None) => continue,
                };
                let rise = (pitch - before[i].heads[from_head].pitch.semitones()).signum() as i8;
                f.shift = Some(Shift { rise, from: from.filter(|_| i + 1 == ei) });
            }
        }
    }
}

/// The string number shown for a note played on `string`, if it is shown.
pub(crate) fn string_number(string: u8, cx: &Context) -> Option<Finger> {
    let st = &cx.style.string_number;
    let show = match st.show.as_str() {
        "always" => true,
        "never" => false,
        _ => !cx.has_tab,
    };
    if !show || !matches!(cx.kind, Kind::Fretted | Kind::Bowed { .. }) {
        return None;
    }
    let style = match st.style.as_str() {
        "auto" => {
            if cx.kind == Kind::Fretted {
                "circled"
            } else {
                "roman"
            }
        }
        s => s,
    };
    let text = if style == "roman" { roman(string as u32) } else { string.to_string() };
    let side = match cx.style.string_number.placement.as_str() {
        "above" => Side::Above,
        "below" => Side::Below,
        _ => {
            if cx.kind == Kind::Fretted {
                Side::Below
            } else {
                Side::Above
            }
        }
    };
    Some(Finger { parts: vec![Part::Text(text)], stacked: false, tight: false, role: "string-number", side, forced: false, editorial: false, circled: style == "circled", shift: None, markup: None, diagram: None, scope: 0, tweak: None })
}

/// The open strings of a bowed instrument, from the highest.
pub(crate) fn bowed_strings(instrument: &str) -> &'static [&'static str] {
    match instrument {
        "violin" => &["e", "a", "d", "g"],
        "viola" | "cello" => &["a", "d", "g", "c"],
        "double-bass" => &["g", "d", "a", "e"],
        _ => &[],
    }
}

/// `sul G` or `IV`: the label of a `#sul` line.
pub(crate) fn sul_label(written: &str, instrument: &str, st: &Style) -> String {
    if let Ok(n) = written.parse::<u32>() {
        return roman(n);
    }
    let number = bowed_strings(instrument).iter().position(|s| *s == written).map(|i| i as u32 + 1);
    match (st.sul.style.as_str(), number) {
        ("roman", Some(n)) => roman(n),
        _ => format!("sul {}", written.to_uppercase()),
    }
}

/// The label of a position mark: `III`, `3rd pos.`, `½ pos.`, `thumb pos.`.
pub(crate) fn position_label(written: &str, st: &Style) -> String {
    match written {
        "half" => "½ pos.".into(),
        "thumb" => "thumb pos.".into(),
        n => {
            let n: u32 = n.parse().unwrap_or(1);
            if st.position.style == "ordinal" {
                let suffix = match (n % 10, n % 100) {
                    (1, x) if x != 11 => "st",
                    (2, x) if x != 12 => "nd",
                    (3, x) if x != 13 => "rd",
                    _ => "th",
                };
                format!("{n}{suffix} pos.")
            } else {
                roman(n)
            }
        }
    }
}

/// The label of a barré: `C V`, `½C V` (`barre.label`).
pub(crate) fn barre_label(written: &str, st: &Style) -> String {
    let (half, fret) = match written.strip_prefix('½') {
        Some(f) => ("½", f),
        None => ("", written),
    };
    let fret: u32 = fret.parse().unwrap_or(1);
    format!("{half}{} {}", st.barre.label, roman(fret))
}

/// The label of a hand mark (`hand.labels`).
pub(crate) fn hand_label(right: bool, st: &Style) -> String {
    let (r, l) = match st.hand.labels.as_str() {
        "italian" => ("m.d.", "m.s."),
        "french" => ("m.d.", "m.g."),
        "german" => ("r.H.", "l.H."),
        _ => ("r.h.", "l.h."),
    };
    (if right { r } else { l }).to_string()
}

pub fn roman(n: u32) -> String {
    const R: [(u32, &str); 9] = [(40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I"), (0, ""), (0, ""), (0, "")];
    let mut n = n;
    let mut s = String::new();
    for (v, r) in R {
        if v == 0 {
            break;
        }
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EvKind;
    use crate::{Diagnostic, Options};

    fn build(src: &str) -> (crate::model::Built, Vec<Diagnostic>) {
        let (doc, mut diags, sources) = crate::parser::parse(src);
        let opts = Options::default();
        let (doc, opts) = crate::for_output(&doc, &sources, &opts, &mut diags).expect("output");
        let style = crate::resolve_style(&doc, &sources, &opts, &mut diags);
        let score = crate::model::build(&sources, &doc, &opts, &style, &mut diags);
        (score, diags)
    }

    /// The fingers of every note of the first staff, as printed text, one
    /// list per note from the lowest head.
    fn fingers(src: &str) -> Vec<Vec<String>> {
        let (s, d) = build(src);
        assert!(d.iter().all(|d| !d.is_error()), "{:?}", d.iter().map(|d| d.full_text()).collect::<Vec<_>>());
        s.staves[0].voices[0]
            .events
            .iter()
            .filter(|e| e.kind == EvKind::Note)
            .map(|e| {
                e.heads
                    .iter()
                    .flat_map(|h| h.fingers.iter())
                    .map(|f| {
                        f.parts
                            .iter()
                            .map(|p| match p {
                                Part::Text(t) => t.clone(),
                                Part::Glyph(g) => format!("<{g}>"),
                                Part::Ruled(t) => format!("_{t}"),
                                Part::Ringed(t) => format!("({t})"),
                            })
                            .collect::<Vec<_>>()
                            .join("/")
                    })
                    .collect()
            })
            .collect()
    }

    fn codes(src: &str) -> Vec<String> {
        build(src).1.iter().map(|d| d.code.to_string()).filter(|c| !c.is_empty()).collect()
    }

    #[test]
    fn keyboard_reads_digits_one_by_one() {
        assert_eq!(fingers("#part(piano)[ c4-1 <c e g>-135 <c e g>-1-3-5 c-43 <c-4-3 e g>2 ]"), vec![
            vec!["1".to_string()],
            vec!["1".into(), "3".into(), "5".into()],
            vec!["1".into(), "3".into(), "5".into()],
            vec!["4/3".into()],
            vec!["4/3".into()],
        ]);
    }

    #[test]
    fn chord_needs_one_finger_per_note() {
        assert!(codes("#part(piano)[ <c e g>4-13 ]").contains(&"E0207".to_string()));
        assert!(codes("#part(piano)[ <c>1-4-3 ]").contains(&"E0207".to_string()));
        assert!(codes("#part(piano)[ <c-4-3>1 ]").is_empty());
    }

    #[test]
    fn valves_are_combinations() {
        assert_eq!(fingers("#part(trumpet)[ c4-0 d-13 e-t1 ]"), vec![vec!["0".to_string()], vec!["1–3".into()], vec!["T1".into()]]);
        assert_eq!(fingers("#set fingering(valves: plus)\n#part(trumpet)[ d4-13 ]"), vec![vec!["1+3".to_string()]]);
    }

    #[test]
    fn instrument_changes_change_the_reading() {
        let f = fingers("#part(player, instrument: flute)[ c4-13 r2. | #instrument-change(trumpet) c4-13 r2. ]");
        // On flute `-13` is fingers 1 and 3 (a substitution on one note); on trumpet, one valve combination.
        assert_eq!(f, vec![vec!["1/3".to_string()], vec!["1–3".into()]]);
    }

    #[test]
    fn out_of_range_warns() {
        assert!(codes("#part(piano)[ c4-6 ]").contains(&"W0013".to_string()));
        assert!(codes("#part(violin)[ c4-5 ]").contains(&"W0013".to_string()));
        assert!(codes("#part(violin)[ c4-t ]").contains(&"W0013".to_string()));
        assert!(codes("#part(cello)[ c4-t ]").is_empty());
        assert!(codes("#part(harp)[ c4-5 ]").contains(&"W0013".to_string()));
    }

    #[test]
    fn thumb_sign_is_a_setting() {
        assert_eq!(fingers("#set fingering(thumb: \"T\")\n#part(cello)[ a4-t ]"), vec![vec!["T".to_string()]]);
        assert_eq!(fingers("#set fingering(thumb: \"+\")\n#part(cello)[ <a e'>2-t3 ]"), vec![vec!["+".to_string(), "3".into()]]);
    }

    #[test]
    fn thumb_position_and_pedal_marks() {
        assert_eq!(fingers("#part(cello)[ a4-t <a e'>2-t3 ]"), vec![vec!["<stringsThumbPosition>".to_string()], vec!["<stringsThumbPosition>".into(), "3".into()]]);
        assert_eq!(fingers("#part(organ)[ #staff[ c1 ] #staff[ c1 ] #staff[ c4^t d_h e^t-h f ] ]").len(), 1);
        assert!(codes("#part(piano)[ c4-t ]").contains(&"E0207".to_string()));
    }

    #[test]
    fn shifts_go_by_the_note_before_or_the_same_finger() {
        let rises = |src: &str| {
            let (s, d) = build(src);
            assert!(d.is_empty(), "{:?}", d.iter().map(|d| d.full_text()).collect::<Vec<_>>());
            s.staves[0].voices[0].events.iter().flat_map(|e| e.heads.iter()).flat_map(|h| h.fingers.iter()).map(|f| f.shift.map(|s| s.rise)).collect::<Vec<_>>()
        };
        assert_eq!(rises("#part(violin)[ c4-1 d-/1 c^/3 e_/2 ]"), vec![None, Some(1), Some(-1), Some(1)]);
        assert_eq!(rises("#part(violin)[ <c e>4-1/3 <c e>-/1/3 d-#fingering(shift: true)[2] r ]").iter().flatten().count(), 4);
        // The first finger of the guitar came from the A above.
        assert_eq!(rises("#part(guitar)[ a'4-1 c,-3 d-/1 r ]"), vec![None, None, Some(-1)]);
        assert!(codes("#part(violin)[ c4-1-/3 r r2 ]").contains(&"E0207".to_string()));
        assert!(codes("#part(piano)[ c4-1 d-/1 r2 ]").contains(&"W0013".to_string()));
    }

    #[test]
    fn harmonica_holes_and_breath() {
        let h = |set: &str, m: &str| fingers(&format!("{set}\n#part(harmonica)[ {m} ]")).concat();
        assert_eq!(h("", "c4-4b d-4d d-10d'' e-6bo"), ["4/<arrowBlackUp>", "4/<arrowBlackDown>", "10/<arrowBlackDown>/''", "6/<arrowBlackUp>/°"]);
        assert_eq!(h("#set fingering(harmonica: signs)", "c4-4b d-4ds r2"), ["+/4", "−/(4)"]);
        assert_eq!(h("#set fingering(harmonica: letters)", "<c e g>2-4b-5b-6b d2-4d'"), ["4/B", "5/B", "6/B", "4/D/'"]);
        assert_eq!(h("", "c4-12 r r2"), ["12"]);
        assert!(codes("#part(harmonica)[ c4-17d r r2 ]").contains(&"W0013".to_string()));
        assert!(codes("#part(violin)[ c4-4b r r2 ]").contains(&"W0013".to_string()));
    }

    #[test]
    fn accordion_buttons() {
        let left = |m: &str| {
            let (s, d) = build(&format!("#part(accordion)[ #staff[ R1 ] #staff[ {m} ] ]"));
            assert!(d.is_empty(), "{:?}", d.iter().map(|d| d.full_text()).collect::<Vec<_>>());
            s.staves[1].voices[0].events.iter().flat_map(|e| &e.heads).flat_map(|h| &h.fingers).map(|f| (f.parts.clone(), f.side)).collect::<Vec<_>>()
        };
        let text = |t: &str| vec![Part::Text(t.into())];
        assert_eq!(left("c4-c3 g-M-2 g-7 g-dim"), [(vec![Part::Ruled("3".into())], Side::Below), (text("M"), Side::Above), (text("2"), Side::Below), (text("7"), Side::Above), (text("d"), Side::Above)]);
        // One letter for a bass note with its chord, below if written so.
        assert_eq!(left("<c g'>4-m-43 g_m r2"), [(text("4"), Side::Below), (text("m"), Side::Above), (text("3"), Side::Below), (text("m"), Side::Below)]);
        // The right hand has a keyboard's fingers.
        assert!(codes("#part(accordion)[ #staff[ c4-m r r2 ] #staff[ R1 ] ]").contains(&"W0013".to_string()));
        assert!(!codes("#part(violin)[ c4-mf d-p r2 ]").contains(&"W0013".to_string()));
    }

    #[test]
    fn the_kind_can_be_chosen() {
        let warnings = |src: &str| build(src).1.iter().filter(|d| d.code == crate::codes::W0013).count();
        // The voice has no kind of its own, so nothing is checked.
        assert_eq!(warnings("#part(voice)[ c4-6 ]"), 0);
        assert_eq!(warnings("#part(voice)[ #set fingering(kind: keyboard) c4-6 ]"), 1);
        assert_eq!(warnings("#set fingering(kind: keyboard)\n#part(voice)[ c4-6 ]"), 1);
        // `auto` in music is the instrument's, and `any` checks nothing.
        assert_eq!(warnings("#set fingering(kind: keyboard)\n#part(voice)[ #set fingering(kind: auto) c4-6 ]"), 0);
        assert_eq!(warnings("#part(piano)[ #set fingering(kind: any) c4-6 ]"), 0);
        // It reads digits as that kind does, to the end of its block.
        let one = |s: &str| vec![s.to_string()];
        assert_eq!(fingers("#part(voice)[ #set fingering(kind: valves) c4-13 ]"), vec![one("1–3")]);
        let sides = |src: &str| build(src).0.staves[0].voices[0].events.iter().flat_map(|e| &e.heads).flat_map(|h| &h.fingers).map(|f| f.side).collect::<Vec<_>>();
        assert_eq!(sides("#part(voice)[ #set fingering(kind: fretted) c4-1 #set fingering(kind: auto) d-2 ]"), [Side::Left, Side::Above]);
        // Only this part's.
        let two = "#part(voice)[ #set fingering(kind: fretted) c4-1 ]\n#part(alto)[ c4-1 ]";
        assert_eq!(build(two).0.staves[1].voices[0].events[0].heads[0].fingers[0].side, Side::Above);
        // Both staves of a part, written before them.
        let (s, _) = build("#part(piano)[ #set fingering(kind: fretted) #staff[ c4-1 ] #staff[ c4-1 ] ]");
        assert!(s.staves.iter().all(|s| s.voices[0].events[0].heads[0].fingers[0].side == Side::Left));
    }

    #[test]
    fn hands_as_brackets() {
        let set = "#set hand(labels: bracket)\n";
        let music = |marks: &str| format!("{set}#part(piano)[ <c e g c>2 {marks} r ]");
        let reach = |marks: &str| {
            let (s, _) = build(&music(marks));
            let e = &s.staves[0].voices[0].events[0];
            assert!(e.texts.is_empty());
            e.hands.iter().map(|h| h.reach(&e.heads).map(|(low, high, _)| high - low).unwrap()).collect::<Vec<_>>()
        };
        // All of the chord, or the notes at the hand's end of it.
        assert_eq!(reach("rh"), [7]);
        assert_eq!(reach("#rh(notes: 2) #lh(notes: 2)"), [3, 2]);
        // It makes room, and prints no text, except at a rest.
        let out = |src: &str| crate::engrave(src, &Options::default()).unwrap();
        let hands = |src: &str| out(src).systems[0].texts.iter().filter(|t| t.role == "hand").map(|t| t.text.clone()).collect::<Vec<_>>();
        assert!(hands(&music("rh")).is_empty());
        assert_eq!(hands(&format!("{set}#part(piano)[ r2 rh c ]")), ["r.h."]);
        assert_eq!(hands("#part(piano)[ <c e>2 #rh(notes: 1) r ]"), ["r.h."]);
        // `#show hand: none` hides it.
        let (s, _) = build(&format!("#show hand: none\n{}", music("rh")));
        assert!(s.staves[0].voices[0].events[0].hands.is_empty());
        assert!(crate::engrave("#part(piano)[ <c e>2 #rh(notes: 0) r ]", &Options::default()).is_err());
    }

    #[test]
    fn a_wrong_kind_is_an_error() {
        let d = crate::engrave("#part(voice)[ #set fingering(kind: piano) c4-1 ]", &crate::Options::default()).unwrap_err();
        assert!(d.iter().any(|d| d.message.contains("fingering.kind")), "{d:?}");
    }

    #[test]
    fn extensions_print_a_mark_before_the_finger() {
        let one = |s: &str| vec![s.to_string()];
        assert_eq!(fingers("#part(cello)[ c4-1 e-x2 f^x4 d_/x1 ]"), vec![one("1"), one("x2"), one("x4"), one("x1")]);
        assert_eq!(fingers("#part(cello)[ <c g'>2-1x4 <c g'>-x14 ]"), vec![vec!["1".to_string(), "x4".into()], vec!["x1".into(), "4".into()]]);
        assert_eq!(fingers("#part(violin)[ <c-1 g'-x4>2 c-3-x4 ]"), vec![vec!["1".to_string(), "x4".into()], one("3/x4")]);
        assert_eq!(fingers("#set fingering(extension: \"ext.\")\n#part(cello)[ c4-x2 ]"), vec![one("ext.\u{a0}2")]);
        assert!(codes("#part(double-bass)[ c4-x4 r r2 ]").is_empty());
        assert!(codes("#part(piano)[ c4-x4 r r2 ]").contains(&"W0013".to_string()));
        // Not a finger.
        assert!(build("#part(cello)[ c4-x r r2 ]").1.iter().any(|d| d.is_error()));
    }

    #[test]
    fn plucking_fingers() {
        assert_eq!(fingers("#part(guitar)[ e4+i-2 <e, b' e>+pim ]"), vec![vec!["i".to_string(), "2".into()], vec!["p".into(), "i".into(), "m".into()]]);
        assert_eq!(fingers("#set pluck(style: letters)\n#part(guitar)[ e4+1 ]"), vec![vec!["p".to_string()]]);
        assert!(codes("#part(violin)[ e4+i ]").contains(&"W0013".to_string()));
    }

    #[test]
    fn string_numbers() {
        // Circled when the guitar shows no tab, hidden when it does.
        let (s, _) = build("#part(guitar)[ #tab(show: notation) e4v2 b s3 ]");
        let e = &s.staves[0].voices[0].events;
        assert!(e[0].heads[0].fingers.iter().any(|f| f.circled && f.role == "string-number"));
        let (s, _) = build("#part(guitar)[ e4v2 ]");
        assert!(s.staves[0].voices[0].events[0].heads[0].fingers.is_empty());
        // Roman on violin, once for repeated notes on the same string.
        assert_eq!(fingers("#part(violin)[ g4v4 av4 bv4-1 ]"), vec![vec!["IV".to_string()], vec![], vec!["1".into()]]);
    }

    #[test]
    fn open_string_fingering_picks_the_open_string() {
        let (s, _) = build("#part(guitar)[ #tab(show: notation) e4-0 ]");
        let h = &s.staves[0].voices[0].events[0].heads[0];
        assert_eq!(h.fret.map(|f| f.fret), Some(0));
    }

    #[test]
    fn labels() {
        let (s, _) = build("#part(violin)[ #position(3) d4 #sul(g)[ e f ] g rh ]");
        let v = &s.staves[0].voices[0];
        assert_eq!(v.events[0].texts[0].text, "III");
        assert_eq!(v.text_lines[0].label, "sul G");
        assert_eq!(v.events[3].texts[0].text, "r.h.");
        let (s, _) = build("#part(guitar)[ #barre(5, partial: true)[ a4 c ] ]");
        assert_eq!(s.staves[0].voices[0].text_lines[0].label, "½C V");
    }

    #[test]
    fn text_fingering() {
        let (s, d) = build("#part(trombone)[ c4-#finger[♭4] d^#fingering(editorial: true)[2] ]");
        assert!(d.iter().all(|d| !d.is_error()));
        let e = &s.staves[0].voices[0].events;
        assert_eq!(e[0].heads[0].fingers[0].markup.as_ref().map(|m| m.text.as_str()), Some("♭4"));
        assert!(e[1].heads[0].fingers[0].editorial);
        assert_eq!(e[1].heads[0].fingers[0].side, Side::Above);
    }

    #[test]
    fn shorthand_does_not_break_other_marks() {
        let (s, d) = build("#part(violin)[ c4*-3-p^\"dolce\" d^ e_ f-mf ]");
        assert!(d.iter().all(|d| !d.is_error()), "{:?}", d.iter().map(|d| d.full_text()).collect::<Vec<_>>());
        let e = &s.staves[0].voices[0].events;
        assert_eq!(e[0].dynamics, vec!["p".to_string()]);
        assert_eq!(e[0].texts.len(), 1);
        assert_eq!(e[0].heads[0].fingers.len(), 1);
        assert_eq!(e[1].arts.len(), 1);
        assert_eq!(e[2].arts.len(), 1);
    }

    #[test]
    fn roman_numerals() {
        assert_eq!(roman(4), "IV");
        assert_eq!(roman(9), "IX");
        assert_eq!(roman(12), "XII");
        assert_eq!(roman(19), "XIX");
    }
}
