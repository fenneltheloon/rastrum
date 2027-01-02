//! Notes and rests, with what belongs to them: ties, slurs, tuplets, beams,
//! articulations, techniques, fingerings and lyrics.

use super::directions::text_of;
use super::part::{decimal, hidden, side, PartWriter};
use super::spans::Kind;
use super::xml::Xml;
use crate::ast::{Articulation, Technique};
use crate::fingering::{Finger, Part as FingerPart};
use crate::instruments::{Family, Notehead};
use crate::model::{Dir, EvKind, Event, GraceNote, Head, Staff, Voice};
use crate::pitch::{Interval, Pitch, STEP_NAMES};
use crate::style::Style;
use crate::tweak::{self, Obj, Tweak};

/// What an event has to know about those before it in its voice.
#[derive(Debug)]
pub(super) struct Follow {
    /// Per event and verse: how the syllable stands in its word.
    syllabic: Vec<Vec<&'static str>>,
    /// Per event: the verses whose extender line goes on there, and whether
    /// it stops.
    extends: Vec<Vec<(usize, bool)>>,
}

impl Follow {
    pub fn of(v: &Voice) -> Follow {
        let mut f = Follow { syllabic: vec![vec![]; v.events.len()], extends: vec![vec![]; v.events.len()] };
        let mut open: Vec<bool> = vec![];
        for (ei, e) in v.events.iter().enumerate() {
            open.resize(open.len().max(e.lyrics.len()), false);
            for (verse, l) in e.lyrics.iter().enumerate() {
                let Some(l) = l else {
                    f.syllabic[ei].push("single");
                    continue;
                };
                f.syllabic[ei].push(match (open[verse], l.hyphen) {
                    (false, false) => "single",
                    (false, true) => "begin",
                    (true, true) => "middle",
                    (true, false) => "end",
                });
                open[verse] = l.hyphen;
                let Some(until) = l.extend_until.filter(|u| *u > ei) else { continue };
                let notes: Vec<usize> = (ei + 1..=until.min(v.events.len() - 1)).filter(|&i| v.events[i].kind == EvKind::Note && v.events[i].lyrics.get(verse).is_none_or(Option::is_none)).collect();
                for (k, &i) in notes.iter().enumerate() {
                    f.extends[i].push((verse, k + 1 == notes.len()));
                }
            }
        }
        f
    }

    fn extended(&self, v: &Voice, ei: usize, verse: usize) -> bool {
        let next = (ei + 1..v.events.len()).find(|&i| v.events[i].kind == EvKind::Note);
        next.is_some_and(|i| self.extends[i].iter().any(|x| x.0 == verse))
    }
}

/// A note value's name.
pub(super) fn type_name(log: u8) -> &'static str {
    const NAMES: [&str; 12] = ["breve", "whole", "half", "quarter", "eighth", "16th", "32nd", "64th", "128th", "256th", "512th", "1024th"];
    NAMES[(log as usize).min(11)]
}

/// An accidental as a character: ♭, ♮, ♯.
pub(super) fn accidental_text(alter: i8) -> &'static str {
    match alter {
        -2 => "𝄫",
        -1 => "♭",
        1 => "♯",
        2 => "𝄪",
        _ => "♮",
    }
}

fn accidental(alter: i8, after_natural: bool) -> &'static str {
    match (alter, after_natural) {
        (..=-3, _) => "triple-flat",
        (-2, _) => "flat-flat",
        (-1, true) => "natural-flat",
        (-1, false) => "flat",
        (0, _) => "natural",
        (1, true) => "natural-sharp",
        (1, false) => "sharp",
        (2, _) => "double-sharp",
        (3.., _) => "triple-sharp",
    }
}

/// A notehead by its glyph: the shape, and whether it is filled where that is
/// not what the note value says. `None`: a normal head.
fn notehead(glyph: &str) -> Option<&'static str> {
    // Longer names go before those they start with.
    const SHAPES: &[(&str, &str)] = &[
        ("noteheadCircleX", "circle-x"),
        ("noteheadCircled", "circled"),
        ("noteheadX", "x"),
        ("noteheadDiamond", "diamond"),
        ("noteheadTriangleUp", "triangle"),
        ("noteheadTriangleDown", "inverted triangle"),
        ("noteheadSlash", "slash"),
        ("noteheadSquare", "square"),
        ("noteheadPlus", "cross"),
        ("noteShapeTriangleLeft", "fa"),
        ("noteShapeTriangleRight", "fa up"),
        ("noteShapeTriangleRound", "ti"),
        ("noteShapeTriangleUp", "do"),
        ("noteShapeRound", "so"),
        ("noteShapeSquare", "la"),
        ("noteShapeDiamond", "mi"),
        ("noteShapeMoon", "re"),
        // The shapes of Funk's and Walker's systems have no names in
        // MusicXML; the nearest are those of the same degrees in Aikin's.
        ("noteShapeKeystone", "do"),
        ("noteShapeQuarterMoon", "re"),
        ("noteShapeArrowhead", "re"),
        ("noteShapeIsoscelesTriangle", "ti"),
    ];
    match glyph {
        // Funk's do is a moon, his ti a rounded triangle.
        g if g.starts_with("noteShapeMoonLeft") => Some("do"),
        g => SHAPES.iter().find(|s| g.starts_with(s.0)).map(|s| s.1),
    }
}

/// The name in a notehead (`noteFSharpBlack`, `noteDoHalf`).
fn head_name(glyph: &str) -> Option<String> {
    if !crate::noteheads::is_named(glyph) {
        return None;
    }
    let name = glyph.strip_prefix("note")?;
    let name = ["Black", "Half", "Whole"].iter().find_map(|v| name.strip_suffix(v))?;
    Some(name.replace("Sharp", "♯").replace("Flat", "♭"))
}

/// The children of a `<notations>`.
struct Notations {
    /// Those that stand in it directly.
    own: Xml,
    ornaments: Xml,
    technical: Xml,
    articulations: Xml,
}

impl Notations {
    fn new() -> Notations {
        Notations { own: Xml::at(5), ornaments: Xml::at(6), technical: Xml::at(6), articulations: Xml::at(6) }
    }

    fn write(&self, x: &mut Xml) {
        let groups = [("ornaments", &self.ornaments), ("technical", &self.technical), ("articulations", &self.articulations)];
        if self.own.is_empty() && groups.iter().all(|g| g.1.is_empty()) {
            return;
        }
        x.open("notations", &[]);
        x.raw(&self.own.text);
        for (name, g) in groups.iter().filter(|g| !g.1.is_empty()) {
            x.open(name, &[]);
            x.raw(&g.text);
            x.close();
        }
        x.close();
    }
}

fn placement(t: Option<&Tweak>) -> Vec<(&'static str, &'static str)> {
    t.and_then(Tweak::above).map(|a| ("placement", side(a))).into_iter().collect()
}

/// Where an event is: its staff in the part, its voice, and its place there.
type At = (usize, usize, usize);

impl PartWriter<'_> {
    pub(super) fn event(&self, x: &mut Xml, sp: usize, vi: usize, ei: usize) {
        let st = self.staff(sp);
        let v = &st.voices[vi];
        let e = &v.events[ei];
        let at = (sp, vi, ei);
        for gi in 0..e.graces.len() {
            self.grace(x, st, at, gi);
        }
        match e.kind {
            EvKind::Note => {
                for hi in 0..e.heads.len() {
                    self.note(x, st, at, hi);
                }
            }
            _ => self.rest(x, st, at),
        }
    }

    /// Its duration, voice, value and what divides it, for rests and slashes.
    fn rest(&self, x: &mut Xml, st: &Staff, at: At) {
        let (sp, vi, ei) = at;
        let e = &st.voices[vi].events[ei];
        let slash = e.kind == EvKind::Slash;
        let left_out = self.nt.hidden[self.part.staves.start + sp][vi][ei] || hidden(e.tweak(Obj::Event));
        x.open("note", if left_out { &[("print-object", "no")] } else { &[] });
        if e.cue.is_some() {
            x.empty("cue", &[]);
        }
        if slash {
            x.open("unpitched", &[]);
            display(x, 30 + st.lines as i32 - 1);
            x.close();
        } else {
            // A bar that rests has a whole rest, whatever its length.
            let bar = matches!(e.kind, EvKind::MeasureRest | EvKind::BarRepeat { .. });
            x.empty("rest", if bar { &[("measure", "yes")] } else { &[] });
        }
        x.number("duration", self.ticks(self.length(e)));
        x.number("voice", self.voice_no(sp, vi) as i64);
        if !matches!(e.kind, EvKind::MeasureRest | EvKind::BarRepeat { .. }) {
            self.value(x, st, at);
            self.time_modification(x, &st.voices[vi], ei);
        }
        if slash {
            x.leaf("stem", &[], "none");
            x.leaf("notehead", &[], "slash");
        }
        if let Some(s) = self.staff_no(sp) {
            x.leaf("staff", &[], &s);
        }
        let mut n = Notations::new();
        self.spans_at(&mut n, st, at);
        self.marks_at(&mut n, st, at);
        n.write(x);
        x.close();
    }

    /// `<type>`, dots and the ratio of the tuplets it is in.
    fn value(&self, x: &mut Xml, st: &Staff, (_, vi, ei): At) {
        let v = &st.voices[vi];
        let e = &v.events[ei];
        x.leaf("type", &[], type_name(e.log));
        (0..e.dots).for_each(|_| x.empty("dot", &[]));
    }

    fn time_modification(&self, x: &mut Xml, v: &Voice, ei: usize) {
        let mut ratio = (1u32, 1u32);
        for t in v.tuplets.iter().filter(|t| t.first <= ei && ei <= t.last) {
            ratio = (ratio.0 * t.num, ratio.1 * t.den);
        }
        if ratio != (1, 1) {
            x.open("time-modification", &[]);
            x.number("actual-notes", ratio.0 as i64);
            x.number("normal-notes", ratio.1 as i64);
            x.close();
        }
    }

    fn pitch(&self, x: &mut Xml, st: &Staff, e: &Event, h: &Head) {
        if st.percussion {
            x.open("unpitched", &[]);
            // A percussion clef counts its lines as a treble clef does.
            display(x, 30 + st.lines as i32 - 1 + h.pos);
            x.close();
            return;
        }
        let p = self.written(st, e, h);
        x.open("pitch", &[]);
        x.leaf("step", &[], &STEP_NAMES[p.step as usize].to_string());
        if p.alter != 0 {
            x.number("alter", p.alter as i64);
        }
        x.number("octave", p.octave as i64);
        x.close();
    }

    /// The written pitch, as it is without an octave sign.
    fn written(&self, st: &Staff, e: &Event, h: &Head) -> Pitch {
        if st.tab.is_some() {
            return h.pitch.transpose(self.to_written(st, e.time));
        }
        // Programs play what is written: a note fingered on a retuned string
        // is given as it sounds.
        if h.fingered.is_some() && e.cue.is_none() {
            return h.pitch.transpose(self.to_written(st, e.time));
        }
        // Cues are given the pitch they are drawn at.
        let ott = if e.cue.is_some() { 0 } else { e.ottava as i32 };
        h.written.transpose(Interval::new(7 * ott, 12 * ott))
    }

    fn note(&self, x: &mut Xml, st: &Staff, at: At, hi: usize) {
        let (sp, vi, ei) = at;
        let si = self.part.staves.start + sp;
        let v = &st.voices[vi];
        let e = &v.events[ei];
        let h = &e.heads[hi];
        let cue = e.cue.is_some();
        self.open_note(x, e, h);
        if cue {
            x.empty("cue", &[]);
        }
        if hi > 0 {
            x.empty("chord", &[]);
        }
        self.pitch(x, st, e, h);
        x.number("duration", self.ticks(self.length(e)));
        let (stop, start) = (tied_from(v, ei, h), tied_to(v, ei, h));
        if !cue {
            if stop.is_some() {
                x.empty("tie", &[("type", "stop")]);
            }
            if start {
                x.empty("tie", &[("type", "start")]);
            }
        }
        if let Some(id) = self.played_by(st, e.time, h.drum) {
            x.empty("instrument", &[("id", id)]);
        }
        x.number("voice", self.voice_no(sp, vi) as i64);
        self.value(x, st, at);
        self.accidental(x, h);
        self.time_modification(x, v, ei);
        if e.log >= 2 {
            let stem = match self.nt.stems[si][vi][ei] {
                _ if hidden(e.tweak(Obj::Stem)) => "none",
                Some(Dir::Up) => "up",
                Some(Dir::Down) => "down",
                None => "none",
            };
            x.leaf("stem", &[], stem);
        }
        self.head(x, h, self.nt.heads[si][vi][ei][hi], e.log);
        if let Some(s) = self.staff_no(sp) {
            x.leaf("staff", &[], &s);
        }
        if hi == 0 {
            if let Some(g) = self.nt.beams[si][vi].iter().find(|g| g.contains(&ei)) {
                let notes: Vec<usize> = g.iter().copied().filter(|&i| v.events[i].kind == EvKind::Note).collect();
                let k = notes.iter().position(|&i| i == ei).unwrap_or(0);
                beams(x, &notes.iter().map(|&i| (v.events[i].log, v.events[i].dots)).collect::<Vec<_>>(), k);
            }
        }

        let mut n = Notations::new();
        // A tie is hidden at both ends, by the note it starts from.
        if stop.is_some_and(|(b, from)| !hidden(b.tie_tweak(from).as_deref())) {
            n.own.empty("tied", &[("type", "stop")]);
        }
        let ties = e.tie_tweak(h);
        let ties = ties.as_deref();
        if !hidden(ties) {
            let orientation = ties.and_then(Tweak::above).map(|a| ("orientation", if a { "over" } else { "under" }));
            if start {
                n.own.empty("tied", &[("type", "start")].into_iter().chain(orientation).collect::<Vec<_>>());
            } else if h.tie || e.techniques.iter().any(|t| t.0 == Technique::LetRing) {
                n.own.empty("tied", &[("type", "let-ring")]);
            }
        }
        if hi == 0 {
            self.spans_at(&mut n, st, at);
            self.marks_at(&mut n, st, at);
        }
        self.vlines(&mut n, v, ei, hi);
        self.slides(&mut n, st, at, hi);
        self.string_techniques(&mut n, st, at, hi);
        n.write(x);
        if hi == 0 {
            self.lyrics(x, v, at);
        }
        x.close();
    }

    fn open_note(&self, x: &mut Xml, e: &Event, h: &Head) {
        let own = e.tweak(Obj::Event);
        let color = own.and_then(|t| t.color.clone()).or_else(|| Style::color(e.look.color.as_deref().unwrap_or(&self.style.notes.color)));
        let mut attrs = vec![];
        if hidden(own) || hidden(h.look.tweak.as_deref()) {
            attrs.push(("print-object", "no"));
        }
        let color = color.as_deref().and_then(hex);
        if let Some(c) = &color {
            attrs.push(("color", c));
        }
        x.open("note", &attrs);
    }

    fn accidental(&self, x: &mut Xml, h: &Head) {
        let Some(a) = h.accidental.filter(|_| !hidden(h.acc.as_deref())) else { return };
        let mut attrs = vec![];
        if h.cautionary {
            attrs = vec![("cautionary", "yes"), ("parentheses", "yes")];
        }
        x.leaf("accidental", &attrs, accidental(a, h.natural_prefix));
    }

    /// `<notehead>`, unless it is a normal one, and the name in it.
    fn head(&self, x: &mut Xml, h: &Head, glyph: &str, log: u8) {
        let color = h.look.color.as_deref().and_then(Style::color).or_else(|| h.look.tweak.as_deref().and_then(|t| t.color.clone()));
        let mut attrs = vec![];
        if h.head == Notehead::DiamondOpen && log >= 3 {
            attrs.push(("filled", "no"));
        }
        if h.look.tweak.as_deref().and_then(|t| t.flag("parentheses")) == Some(true) {
            attrs.push(("parentheses", "yes"));
        }
        let color = color.as_deref().and_then(hex);
        if let Some(c) = &color {
            attrs.push(("color", c));
        }
        let shape = notehead(glyph);
        if shape.is_some() || !attrs.is_empty() {
            x.leaf("notehead", &attrs, shape.unwrap_or("normal"));
        }
        if let Some(name) = head_name(glyph) {
            x.open("notehead-text", &[]);
            x.leaf("display-text", &[], &name);
            x.close();
        }
    }

    fn grace(&self, x: &mut Xml, st: &Staff, at: At, gi: usize) {
        let (sp, vi, ei) = at;
        let v = &st.voices[vi];
        let e = &v.events[ei];
        let g = &e.graces[gi];
        if g.prebend {
            // The bend on the note itself says it.
            return;
        }
        for (hi, h) in g.heads.iter().enumerate() {
            let attrs: &[(&str, &str)] = if hidden(g.tweak.as_deref()) { &[("print-object", "no")] } else { &[] };
            x.open("note", attrs);
            x.empty("grace", &[("slash", if g.slash { "yes" } else { "no" })]);
            if e.cue.is_some() {
                x.empty("cue", &[]);
            }
            if hi > 0 {
                x.empty("chord", &[]);
            }
            self.pitch(x, st, e, h);
            if let Some(id) = self.played_by(st, e.time, h.drum) {
                x.empty("instrument", &[("id", id)]);
            }
            x.number("voice", self.voice_no(sp, vi) as i64);
            x.leaf("type", &[], type_name(g.log));
            self.accidental(x, h);
            if g.log >= 2 {
                x.leaf("stem", &[], "up");
            }
            let shape = match h.head {
                Notehead::Normal => None,
                Notehead::X => Some("x"),
                Notehead::CircleX => Some("circle-x"),
                Notehead::Triangle => Some("triangle"),
                Notehead::Diamond | Notehead::DiamondOpen => Some("diamond"),
                Notehead::Slash => Some("slash"),
            };
            if let Some(s) = shape {
                x.leaf("notehead", &[], s);
            }
            if let Some(s) = self.staff_no(sp) {
                x.leaf("staff", &[], &s);
            }
            let beamed: Vec<&GraceNote> = e.graces.iter().filter(|g| !g.prebend).collect();
            if hi == 0 && self.style.beams.grace_beams && beamed.len() > 1 && beamed.iter().all(|g| g.log > 3) {
                let k = beamed.iter().position(|b| std::ptr::eq(*b, g)).unwrap_or(0);
                beams(x, &beamed.iter().map(|g| (g.log, 0)).collect::<Vec<_>>(), k);
            }
            let mut n = Notations::new();
            // A slide from the note before goes to the first of them.
            if e.graces.iter().take(gi).all(|g| g.prebend) {
                self.slide_stop(&mut n, st, at, hi);
            }
            self.strings(&mut n, st, h);
            n.write(x);
            x.close();
        }
    }

    // ── what starts and stops at an event ────────────────────────────────

    fn spans_at(&self, n: &mut Notations, st: &Staff, (sp, vi, ei): At) {
        let v = &st.voices[vi];
        for (k, s) in v.slurs.iter().enumerate().filter(|(_, s)| s.0 == ei || s.1 == ei) {
            let Some(number) = self.spans.number(Kind::Slur, sp, vi, k) else { continue };
            let own = v.events[s.0].tweak(Obj::Slur(v.slurs[..k].iter().filter(|o| o.0 == s.0).count()));
            if hidden(own) {
                continue;
            }
            if s.1 == ei {
                n.own.empty("slur", &[("type", "stop"), ("number", number)]);
            }
            if s.0 == ei {
                let mut attrs = vec![("type", "start"), ("number", number)];
                attrs.extend(placement(own));
                match own.and_then(|t| t.opt("style")) {
                    Some(s @ ("dashed" | "dotted")) => attrs.push(("line-type", s)),
                    _ => {}
                }
                n.own.empty("slur", &attrs);
            }
        }
        let beams = &self.nt.beams[self.part.staves.start + sp][vi];
        for t in v.tuplets.iter().filter(|t| t.first == ei || t.last == ei) {
            let level = v.tuplets.iter().filter(|o| o.first <= t.first && t.last <= o.last && (o.first, o.last) != (t.first, t.last)).count();
            let number = (level + 1).min(16).to_string();
            let ts = &self.style.tuplets;
            let own = t.tweak.as_deref();
            if t.first == ei {
                let beamed = beams.iter().any(|g| g.first() == Some(&t.first) && g.last() == Some(&t.last));
                let bracket = match own.and_then(|o| o.opt("bracket")).unwrap_or(&ts.bracket) {
                    "always" => true,
                    "never" => false,
                    _ => !beamed,
                };
                let shown = match own.and_then(|o| o.opt("number")).unwrap_or(&ts.number) {
                    "ratio" => "both",
                    "none" => "none",
                    _ => "actual",
                };
                let mut attrs = vec![("type", "start"), ("number", number.as_str()), ("bracket", if bracket && !hidden(own) { "yes" } else { "no" }), ("show-number", if hidden(own) { "none" } else { shown })];
                attrs.extend(placement(own));
                n.own.open("tuplet", &attrs);
                for (name, value) in [("tuplet-actual", t.num), ("tuplet-normal", t.den)] {
                    n.own.open(name, &[]);
                    n.own.number("tuplet-number", value as i64);
                    n.own.close();
                }
                n.own.close();
            }
            if t.last == ei {
                n.own.empty("tuplet", &[("type", "stop"), ("number", &number)]);
            }
        }
        for (number, start) in self.vibrato_at(st, (sp, vi), ei) {
            n.ornaments.empty("wavy-line", &[("type", if start { "start" } else { "stop" }), ("number", &number)]);
        }
    }

    /// Articulations, ornaments and other signs.
    fn marks_at(&self, n: &mut Notations, st: &Staff, (_, vi, ei): At) {
        use Articulation::*;
        let e = &st.voices[vi].events[ei];
        if self.linked_tab(st) {
            return;
        }
        for h in e.hands.iter().filter(|h| !hidden(h.tweak.as_deref())) {
            // MusicXML has no bracket for a hand, but a name for its sign.
            let (glyph, words) = if h.right { ("keyboardPlayWithRH", "r.h.") } else { ("keyboardPlayWithLH", "l.h.") };
            n.technical.leaf("other-technical", &[("smufl", glyph)], words);
        }
        for a in &e.arts {
            let t = e.tweak(Obj::Art(*a));
            if hidden(t) {
                continue;
            }
            let place = placement(t);
            let shape = t.and_then(|t| t.opt("shape")).unwrap_or("");
            match a {
                Staccato => n.articulations.empty("staccato", &place),
                Tenuto => n.articulations.empty("tenuto", &place),
                Accent => n.articulations.empty("accent", &place),
                Staccatissimo => n.articulations.empty("staccatissimo", &place),
                Marcato => {
                    let above = t.and_then(Tweak::above).unwrap_or(true);
                    let attrs: Vec<_> = place.iter().copied().chain([("type", if above { "up" } else { "down" })]).collect();
                    n.articulations.empty("strong-accent", &attrs);
                }
                Breath | Retake => n.articulations.leaf("breath-mark", &place, match shape {
                    s @ ("tick" | "upbow" | "salzedo") => s,
                    _ => "comma",
                }),
                Caesura => n.articulations.leaf("caesura", &place, match shape {
                    s @ ("short" | "thick" | "curved" | "single") => s,
                    _ => "normal",
                }),
                Fermata => {
                    let form = match shape {
                        "short" => "angled",
                        "long" => "square",
                        "very-short" => "double-angled",
                        "very-long" => "double-square",
                        "short-henze" => "half-curve",
                        "long-henze" => "double-dot",
                        _ => "normal",
                    };
                    let kind = if t.and_then(Tweak::above) == Some(false) { "inverted" } else { "upright" };
                    n.own.leaf("fermata", &[("type", kind)], form);
                }
                Trill | Turn | Mordent | Prall => {
                    let name = match (a, t.and_then(|t| t.opt("style"))) {
                        (Trill, _) => "trill-mark",
                        (Mordent, _) => "mordent",
                        (Prall, _) => "inverted-mordent",
                        (_, Some("inverted")) => "inverted-turn",
                        _ => "turn",
                    };
                    let mut attrs = place;
                    if t.and_then(|t| t.opt("style")) == Some("slashed") {
                        attrs.push(("slash", "yes"));
                    }
                    n.ornaments.empty(name, &attrs);
                    let (lower, upper) = crate::layout::ornament_accidentals(*a, e, t);
                    for (acc, above) in [(upper, true), (lower, false)] {
                        if let Some(acc) = acc {
                            n.ornaments.leaf("accidental-mark", &[("placement", side(above))], accidental(acc, false));
                        }
                    }
                }
                UpBow => n.technical.empty("up-bow", &place),
                DownBow => n.technical.empty("down-bow", &place),
                BellowsOpen | BellowsClose => {
                    let (glyph, words) = if *a == BellowsOpen { ("accdnPull", "open bellows") } else { ("accdnPush", "close bellows") };
                    let attrs: Vec<_> = place.iter().copied().chain([("smufl", glyph)]).collect();
                    n.technical.leaf("other-technical", &attrs, words);
                }
                // Said for each note, once it is known how it is played.
                Harmonic if e.heads.iter().any(|h| h.harm.is_some()) => {}
                Harmonic => {
                    n.technical.open("harmonic", &place);
                    n.technical.empty("natural", &[]);
                    n.technical.close();
                }
                Open => n.technical.empty(if matches!(self.part.family, Family::Strings | Family::PluckedStrings) { "open-string" } else { "open" }, &place),
                Stopped => n.technical.empty("stopped", &place),
                Snap => n.technical.empty("snap-pizzicato", &place),
                Harp(sign, _) => {
                    let attrs: Vec<_> = place.iter().copied().chain([("smufl", sign.glyph)]).collect();
                    n.technical.leaf("other-technical", &attrs, sign.doc);
                }
            }
        }
    }

    /// Lines beside a chord: a bracket is a chord that is not spread, a wavy
    /// line one that is.
    fn vlines(&self, n: &mut Notations, v: &Voice, ei: usize, hi: usize) {
        let last = v.events[ei].heads.len() - 1;
        for l in v.vlines.iter().filter(|l| l.at == ei && !hidden(l.tweak.as_deref())) {
            let style = l.spec.body_style().unwrap_or(&self.style.lines.style);
            let hooked = [&l.spec.start_cap, &l.spec.end_cap].iter().any(|c| c.as_deref().is_some_and(|c| c.starts_with("hook")));
            if matches!(style, "wavy" | "zigzag") {
                let arrow = |c: &Option<String>| c.as_deref().is_some_and(|c| c.contains("arrow"));
                let mut attrs = vec![];
                if arrow(&l.spec.start_cap) {
                    attrs.push(("direction", "up"));
                } else if arrow(&l.spec.end_cap) {
                    attrs.push(("direction", "down"));
                }
                n.own.empty("arpeggiate", &attrs);
            } else if hooked && last > 0 {
                if hi == 0 {
                    n.own.empty("non-arpeggiate", &[("type", "bottom")]);
                } else if hi == last {
                    n.own.empty("non-arpeggiate", &[("type", "top")]);
                }
            }
        }
    }

    // ── slides, bends, strings and fingers ───────────────────────────────

    /// The number of the slide between the `hi`th notes of two chords.
    fn slide_number(&self, sp: usize, vi: usize, hi: usize) -> String {
        ((self.voice_no(sp, vi) - 1 + hi) % 16 + 1).to_string()
    }

    /// The slide of an event to the next note: its element, line and text.
    fn slide_of(&self, e: &Event) -> Option<(&'static str, &'static str, String)> {
        let ts = &self.style.techniques;
        e.techniques.iter().enumerate().find_map(|(k, (t, _))| match t {
            Technique::Slide { wavy, text, .. } if !hidden(e.tweak(Obj::Technique(k))) => {
                let text = text.as_deref().unwrap_or(&ts.slide_text);
                let own = tweak::texts(e.tweak(Obj::Technique(k))).cloned().unwrap_or_default();
                let own = own.before.iter().chain(own.along.iter().map(|a| &a.1)).map(text_of).chain((!text.is_empty()).then(|| text.to_string())).chain(own.after.iter().map(text_of));
                let text = own.filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
                let line = if wavy.unwrap_or(ts.slide_style == "wavy") { "wavy" } else { "solid" };
                // A glissando sounds the notes between, a slide glides.
                Some((if line == "wavy" || text.starts_with("gliss") { "glissando" } else { "slide" }, line, text))
            }
            _ => None,
        })
    }

    fn slide_stop(&self, n: &mut Notations, st: &Staff, (sp, vi, ei): At, hi: usize) {
        let Some(before) = ei.checked_sub(1).map(|i| &st.voices[vi].events[i]) else { return };
        if before.kind != EvKind::Note || hi >= before.heads.len() || !self.shown(sp, before.measure) {
            return;
        }
        if let Some((name, line, _)) = self.slide_of(before) {
            n.own.empty(name, &[("type", "stop"), ("number", &self.slide_number(sp, vi, hi)), ("line-type", line)]);
        }
    }

    fn slides(&self, n: &mut Notations, st: &Staff, at: At, hi: usize) {
        let (sp, vi, ei) = at;
        let v = &st.voices[vi];
        let e = &v.events[ei];
        if e.graces.iter().all(|g| g.prebend) {
            self.slide_stop(n, st, at, hi);
        }
        let next = v.events.get(ei + 1).filter(|x| x.kind == EvKind::Note && self.shown(sp, x.measure));
        let to = next.map(|x| x.graces.iter().find(|g| !g.prebend).map_or(x.heads.len(), |g| g.heads.len()));
        if let (Some((name, line, text)), true) = (self.slide_of(e), to.is_some_and(|k| hi < k)) {
            let number = self.slide_number(sp, vi, hi);
            let attrs = [("type", "start"), ("number", number.as_str()), ("line-type", line)];
            if hi == 0 && !text.is_empty() {
                n.own.leaf(name, &attrs, &text);
            } else {
                n.own.empty(name, &attrs);
            }
        }
        for (k, (t, _)) in e.techniques.iter().enumerate() {
            let name = match t {
                Technique::SlideIn { below: true, .. } => "scoop",
                Technique::SlideIn { below: false, .. } => "plop",
                Technique::SlideOut { down: true, .. } => "falloff",
                Technique::SlideOut { down: false, .. } => "doit",
                _ => continue,
            };
            if !hidden(e.tweak(Obj::Technique(k))) {
                n.articulations.empty(name, &[]);
            }
        }
    }

    fn string_techniques(&self, n: &mut Notations, st: &Staff, (_, vi, ei): At, hi: usize) {
        let v = &st.voices[vi];
        let e = &v.events[ei];
        let h = &e.heads[hi];
        let bend = |n: &mut Notations, semitones: f64, how: Option<&str>| {
            n.technical.open("bend", &[]);
            n.technical.leaf("bend-alter", &[], &decimal(semitones));
            if let Some(how) = how {
                n.technical.empty(how, &[]);
            }
            n.technical.close();
        };
        for (t, _) in &e.techniques {
            match t {
                Technique::Bend { .. } => {
                    let Some(next) = v.events.get(ei + 1).filter(|x| x.kind == EvKind::Note).and_then(|x| x.heads.get(hi)) else { continue };
                    match next.pitch.semitones() - h.pitch.semitones() {
                        0 => {}
                        up if up > 0 => bend(n, up as f64, None),
                        down => bend(n, -down as f64, Some("release")),
                    }
                }
                Technique::BendBy { quarters, release, .. } => {
                    let by = *quarters as f64 / 2.0;
                    bend(n, by, None);
                    if *release {
                        bend(n, by, Some("release"));
                    }
                }
                Technique::PreBend { quarters, .. } => bend(n, *quarters as f64 / 2.0, Some("pre-bend")),
                _ => {}
            }
        }
        if let Some(m) = &h.harm {
            // A diamond shows where it is touched: a circle would say that
            // the note written is the one that sounds.
            let circle = e.arts.contains(&Articulation::Harmonic);
            let print: &[(&str, &str)] = if circle { &[] } else { &[("print-object", "no")] };
            n.technical.open("harmonic", print);
            n.technical.empty(if m.natural || circle && !m.extra { "natural" } else { "artificial" }, &[]);
            let pitch = if h.head == Notehead::DiamondOpen || h.head == Notehead::Diamond { "touching-pitch" } else if h.pitch == m.sounding { "sounding-pitch" } else { "base-pitch" };
            n.technical.empty(pitch, &[]);
            n.technical.close();
        }
        self.strings(n, st, h);
        for f in h.fingers.iter().filter(|f| !hidden(f.tweak.as_deref())) {
            self.finger(n, st, h, f);
        }
    }

    /// The string and fret of a note on a tab staff.
    fn strings(&self, n: &mut Notations, st: &Staff, h: &Head) {
        if let (Some(_), Some(f)) = (&st.tab, h.fret) {
            n.technical.number("string", f.string as i64);
            n.technical.number("fret", f.fret as i64);
        }
    }

    fn finger(&self, n: &mut Notations, st: &Staff, h: &Head, f: &Finger) {
        use crate::fingering::Side;
        let place: Vec<(&str, &str)> = match f.side {
            Side::Above => vec![("placement", "above")],
            Side::Below => vec![("placement", "below")],
            _ => vec![],
        };
        if f.role == "string-number" {
            if let (Some(s), None) = (h.string.or(h.fret.map(|f| f.string)), &st.tab) {
                n.technical.leaf("string", &place, &s.to_string());
            }
            return;
        }
        let name = if f.role == "pluck" { "pluck" } else { "fingering" };
        let print = |t: &str| if f.editorial { format!("({t})") } else { t.to_string() };
        if let Some(d) = &f.diagram {
            n.technical.leaf(name, &place, &d.text);
            return;
        }
        if let Some(m) = &f.markup {
            n.technical.leaf(name, &place, &print(&super::part::plain(m)));
            return;
        }
        // A harmonica's hole and breath, in words: `4↓'`.
        if f.tight {
            let words: String = f.parts.iter().map(|p| match p {
                FingerPart::Text(t) | FingerPart::Ruled(t) | FingerPart::Ringed(t) => t,
                FingerPart::Glyph(g) => if g.ends_with("Up") { "↑" } else { "↓" },
            }).collect();
            n.technical.leaf(name, &place, &print(&words));
            return;
        }
        for (k, p) in f.parts.iter().enumerate() {
            match p {
                FingerPart::Glyph(g) if g.contains("humb") => n.technical.empty("thumb-position", &place),
                FingerPart::Glyph(g) if g.contains("Heel") => n.technical.empty("heel", &place),
                FingerPart::Glyph(g) if g.contains("Toe") => n.technical.empty("toe", &place),
                FingerPart::Glyph(g) => n.technical.leaf("other-technical", &[("smufl", g)], ""),
                FingerPart::Text(t) | FingerPart::Ruled(t) | FingerPart::Ringed(t) => {
                    // The finger that takes over on the same note.
                    let mut attrs = place.clone();
                    if k > 0 && !f.stacked && name == "fingering" {
                        attrs.push(("substitution", "yes"));
                    }
                    let t = t.trim_matches(['–', '-', ' ']);
                    if !t.is_empty() {
                        n.technical.leaf(name, &attrs, &print(t));
                    }
                }
            }
        }
    }

    // ── lyrics ───────────────────────────────────────────────────────────

    fn lyrics(&self, x: &mut Xml, v: &Voice, (sp, vi, ei): At) {
        let e = &v.events[ei];
        let follow = &self.follow[sp][vi];
        for (verse, l) in e.lyrics.iter().enumerate() {
            let Some(l) = l.as_ref().filter(|l| !hidden(l.tweak.as_deref())) else { continue };
            x.open("lyric", &[("number", &(verse + 1).to_string())]);
            x.leaf("syllabic", &[], follow.syllabic[ei][verse]);
            let label = l.label.as_ref().map_or(String::new(), |l| format!("{l}\u{a0}"));
            for (k, piece) in l.text.split('~').enumerate() {
                if k > 0 {
                    x.leaf("elision", &[], "\u{203f}");
                }
                x.leaf("text", &[], &if k == 0 { format!("{label}{piece}") } else { piece.to_string() });
            }
            if follow.extended(v, ei, verse) {
                x.empty("extend", &[("type", "start")]);
            }
            x.close();
        }
        for (verse, stops) in &follow.extends[ei] {
            x.open("lyric", &[("number", &(verse + 1).to_string())]);
            x.empty("extend", &[("type", if *stops { "stop" } else { "continue" })]);
            x.close();
        }
    }
}

/// Where a note without a pitch stands, by its diatonic place in the treble
/// clef.
fn display(x: &mut Xml, diatonic: i32) {
    let p = Pitch::from_diatonic(diatonic, 0);
    x.leaf("display-step", &[], &STEP_NAMES[p.step as usize].to_string());
    x.number("display-octave", p.octave as i64);
}

/// The note of the event before that `h` goes on from, with that event.
fn tied_from<'a>(v: &'a Voice, ei: usize, h: &Head) -> Option<(&'a Event, &'a Head)> {
    let before = ei.checked_sub(1).map(|i| &v.events[i])?;
    let goes_on = before.kind == EvKind::Note && before.end() == v.events[ei].time;
    before.heads.iter().find(|b| goes_on && b.tie && same_note(b, h)).map(|b| (before, b))
}

/// Whether the tie of `h` has a note to go to. One that has none is open.
fn tied_to(v: &Voice, ei: usize, h: &Head) -> bool {
    h.tie && v.events.get(ei + 1).is_some_and(|n| n.kind == EvKind::Note && n.time == v.events[ei].end() && n.heads.iter().any(|b| same_note(h, b)))
}

fn same_note(a: &Head, b: &Head) -> bool {
    a.pitch.semitones() == b.pitch.semitones() && a.head == b.head
}

/// A colour as MusicXML writes it, `#RRGGBB`.
fn hex(c: &str) -> Option<String> {
    let digits = c.strip_prefix('#')?;
    (matches!(digits.len(), 6 | 8) && digits.chars().all(|c| c.is_ascii_hexdigit())).then(|| c.to_ascii_uppercase())
}

/// The beams of note `k` of a group, by the values (and dots) of its notes.
/// A beam that only one note has is a hook, on the side of the note it makes
/// up a beat with.
fn beams(x: &mut Xml, notes: &[(u8, u8)], k: usize) {
    let count = |i: usize| notes[i].0.saturating_sub(3);
    for level in 1..=count(k).min(8) {
        let before = k > 0 && count(k - 1) >= level;
        let after = k + 1 < notes.len() && count(k + 1) >= level;
        let how = match (before, after) {
            (true, true) => "continue",
            (false, true) => "begin",
            (true, false) => "end",
            (false, false) => {
                let back = k + 1 == notes.len() || k > 0 && (notes[k - 1].1 > 0 || notes[k - 1].0 < notes[k].0);
                if back { "backward hook" } else { "forward hook" }
            }
        };
        x.leaf("beam", &[("number", &level.to_string())], how);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beamed(notes: &[(u8, u8)]) -> Vec<Vec<String>> {
        (0..notes.len())
            .map(|k| {
                let mut x = Xml::at(0);
                beams(&mut x, notes, k);
                x.text.lines().map(|l| l.split(['>', '<']).nth(2).unwrap().to_string()).collect()
            })
            .collect()
    }

    #[test]
    fn beams_and_hooks() {
        assert_eq!(beamed(&[(4, 1), (5, 0)]), [vec!["begin"], vec!["end", "backward hook"]]);
        assert_eq!(beamed(&[(5, 0), (4, 1)]), [vec!["begin", "forward hook"], vec!["end"]]);
        assert_eq!(beamed(&[(4, 0), (5, 0), (5, 0)]), [vec!["begin"], vec!["continue", "begin"], vec!["end", "end"]]);
    }

    #[test]
    fn noteheads_by_glyph() {
        assert_eq!(notehead("noteheadBlack"), None);
        assert_eq!(notehead("noteheadXBlack"), Some("x"));
        assert_eq!(notehead("noteheadTriangleDownHalf"), Some("inverted triangle"));
        assert_eq!(head_name("noteFSharpBlack").as_deref(), Some("F♯"));
        assert_eq!(head_name("noteheadBlack"), None);
    }
}
