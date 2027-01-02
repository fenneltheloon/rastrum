//! What stands above and below the notes: dynamics, texts, lines, octave
//! signs, pedals, and the settings of harps and organs.

use super::note::{accidental_text, type_name};
use super::part::{decimal, hidden, side, PartWriter, Rank, What};
use super::spans::{ottavas, Kind};
use super::text;
use super::xml::{Attrs, Xml};
use crate::ast::{DrawbarSpec, LineText, Placement, StopJambSpec, SymbolKind, Technique};
use crate::model::{dur_value, Event, HarpPedals, Mark, Staff, TextLine, Voice};
use crate::pitch::{Frac, STEP_NAMES};
use crate::tweak::{self, Obj};

/// The order of the pedals in `<harp-pedals>`, as they stand on the harp.
const PEDAL_ORDER: [u8; 7] = [1, 0, 6, 2, 3, 4, 5];

/// How loud a dynamic plays, in percent of MusicXML's default forte.
fn loudness(name: &str) -> Option<u32> {
    Some(match name {
        "pppppp" | "ppppp" | "pppp" => 11,
        "ppp" => 18,
        "pp" => 37,
        "p" | "pf" => 54,
        "mp" => 71,
        "mf" => 89,
        "f" | "fp" => 107,
        "ff" => 124,
        "fff" => 140,
        "ffff" | "fffff" | "ffffff" => 141,
        "n" => 1,
        _ => return None,
    })
}

pub(super) fn text_of(t: &LineText) -> String {
    text::plain(&t.text, t.markup)
}

/// The text as an option: `None` if there is nothing to print.
pub(super) fn printed(t: &Option<LineText>) -> Option<String> {
    t.as_ref().map(text_of).filter(|t| !t.is_empty())
}

/// Texts one after the other, as far as there are any.
pub(super) fn joined(a: Option<String>, b: Option<String>) -> String {
    [a, b].into_iter().flatten().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
}

const ITALIC: Attrs = &[("font-style", "italic")];

/// How a line ends, by its cap: hooks turn toward the staff.
fn line_end(cap: &str, above: bool) -> &'static str {
    match cap {
        "arrow" | "open-arrow" => "arrow",
        "hook" => if above { "down" } else { "up" },
        "hook-up" => "up",
        "hook-down" => "down",
        "bar" => "both",
        _ => "none",
    }
}

fn line_type(style: &str) -> &'static str {
    match style {
        "dashed" => "dashed",
        "dotted" => "dotted",
        "wavy" | "zigzag" => "wavy",
        _ => "solid",
    }
}

/// Drawbar settings as text: `Lower: 88 8000 000`.
fn drawbars(d: &DrawbarSpec) -> String {
    let digits: String = d.digits.iter().map(|n| n.to_string()).collect();
    let numbers = if digits.len() == 9 { format!("{} {} {}", &digits[..2], &digits[2..6], &digits[6..]) } else { digits };
    match d.manual.as_str() {
        "lower" => format!("Lower: {numbers}"),
        "pedal" => format!("Pedal: {numbers}"),
        _ => numbers,
    }
}

/// The knobs of a stop jamb as text, a line for each division and one for the
/// couplers, with a `+` before those that are drawn as in the source.
fn stop_jamb(j: &StopJambSpec) -> Vec<text::Run> {
    let label = |key: &str| crate::parser::ORGAN_DIVISIONS.iter().find(|d| d.0 == key).map_or("", |d| d.1);
    let lines = j.divisions.iter().map(|(key, knobs)| (label(key), knobs)).chain((!j.couplers.is_empty()).then_some(("", &j.couplers)));
    let mut out: Vec<text::Run> = vec![];
    let mut push = |text: String, bold| out.push(text::Run { text, italic: false, bold });
    let last = j.divisions.len() + usize::from(!j.couplers.is_empty()) - 1;
    for (i, (name, knobs)) in lines.enumerate() {
        let list = knobs.iter().map(|k| format!("{}{}", if k.drawn { "+" } else { "" }, k.label)).collect::<Vec<_>>().join(", ");
        if !name.is_empty() {
            push(name.to_string(), true);
        }
        push(format!("{}{list}{}", if name.is_empty() { "" } else { " " }, if i < last { "\n" } else { "" }), false);
    }
    out
}

impl PartWriter<'_> {
    /// A `<direction>` of a staff and voice. `types` writes the
    /// `<direction-type>`s, `after` what follows the staff.
    fn direction(&self, sp: usize, vi: Option<usize>, attrs: Attrs, types: impl FnOnce(&mut Xml), after: impl FnOnce(&mut Xml)) -> String {
        let mut x = Xml::at(3);
        x.open("direction", attrs);
        types(&mut x);
        // A voice of only spacers has no notes for the file to number.
        let has_notes = |vi: usize| self.staff(sp).voices.get(vi).is_some_and(|v| v.events.iter().any(|e| e.kind != crate::model::EvKind::Skip));
        if let Some(vi) = vi.filter(|&vi| has_notes(vi)) {
            x.number("voice", self.voice_no(sp, vi) as i64);
        }
        if let Some(s) = self.staff_no(sp) {
            x.leaf("staff", &[], &s);
        }
        after(&mut x);
        x.close();
        x.text
    }

    fn put(&mut self, (sp, vi): (usize, usize), t: Frac, rank: Rank, above: Option<bool>, types: impl FnOnce(&mut Xml)) {
        let placement: Vec<(&str, &str)> = above.map(|a| ("placement", side(a))).into_iter().collect();
        let xml = self.direction(sp, Some(vi), &placement, types, |_| {});
        self.item(sp, vi, t, rank, What::Xml(xml));
    }

    fn put_words(&mut self, at: (usize, usize), t: Frac, rank: Rank, above: bool, attrs: Attrs, text: &str) {
        if !text.is_empty() {
            self.put(at, t, rank, Some(above), |x| words(x, attrs, text));
        }
    }

    /// A tempo or rehearsal mark, segno, coda or system text.
    pub(super) fn mark(&self, sp: usize, mark: &Mark, below: bool) -> Option<String> {
        let mut sound: Vec<(&str, String)> = vec![];
        let mut types = Xml::at(4);
        let x = &mut types;
        match mark {
            Mark::Tempo(t) => {
                if let Some(text) = t.text.as_deref().filter(|t| !t.is_empty()) {
                    words(x, &[("font-weight", "bold")], text);
                }
                if let (Some(beat), Some(bpm)) = (&t.beat, &t.bpm) {
                    x.open("direction-type", &[]);
                    x.open("metronome", if t.paren { &[("parentheses", "yes")] } else { &[] });
                    x.leaf("beat-unit", &[], type_name(beat.log));
                    (0..beat.dots).for_each(|_| x.empty("beat-unit-dot", &[]));
                    x.leaf("per-minute", &[], bpm);
                    x.close();
                    x.close();
                    let number: String = bpm.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                    if let Some(n) = number.parse::<f64>().ok().filter(|n| *n > 0.0) {
                        sound.push(("tempo", decimal(n * dur_value(beat.log, beat.dots).f64() * 4.0)));
                    }
                }
            }
            Mark::Rehearsal(label, enclosure, _) => {
                let shape = match enclosure.as_deref().unwrap_or(&self.style.marks.rehearsal_enclosure) {
                    "none" => "none",
                    "circle" => "circle",
                    _ => "square",
                };
                x.open("direction-type", &[]);
                x.leaf("rehearsal", &[("enclosure", shape), ("font-weight", "bold")], label);
                x.close();
            }
            Mark::Segno | Mark::Coda => {
                let name = if matches!(mark, Mark::Segno) { "segno" } else { "coda" };
                x.open("direction-type", &[]);
                x.empty(name, &[]);
                x.close();
                sound.push((name, name.to_string()));
            }
            Mark::Text(m) => {
                if hidden(m.tweak.as_deref()) {
                    return None;
                }
                let text = text::plain(&m.text, m.markup);
                styled(x, &text::runs(&m.text, m.markup, m.italic == Some(true), m.bold == Some(true)), None);
                // Jumps, as they are usually worded.
                let t = text.to_lowercase();
                if t.starts_with("d.c.") || t.starts_with("da capo") {
                    sound.push(("dacapo", "yes".into()));
                } else if t.starts_with("d.s.") || t.starts_with("dal segno") {
                    sound.push(("dalsegno", "segno".into()));
                } else if t.starts_with("to coda") || t.starts_with("al coda") {
                    sound.push(("tocoda", "coda".into()));
                } else if t == "fine" {
                    sound.push(("fine", "yes".into()));
                }
            }
        }
        if types.is_empty() {
            return None;
        }
        let several = self.score.parts.len() > 1;
        let mut attrs = vec![("placement", side(!below))];
        // MusicXML has no word for one below the system only.
        if several && !below {
            attrs.push(("system", "only-top"));
        }
        let sound: Vec<(&str, &str)> = sound.iter().map(|(k, v)| (*k, v.as_str())).collect();
        Some(self.direction(sp, None, &attrs, |x| x.raw(&types.text), |x| {
            if !sound.is_empty() {
                x.empty("sound", &sound);
            }
        }))
    }

    /// The directions of every voice.
    pub(super) fn collect_directions(&mut self) {
        for sp in 0..self.part.staves.len() {
            let st = self.staff(sp);
            let linked = self.linked_tab(st);
            for (vi, v) in st.voices.iter().enumerate() {
                self.text_lines(st, (sp, vi), v);
                if linked {
                    continue;
                }
                self.hairpins(st, (sp, vi), v);
                self.lines(st, (sp, vi), v);
                self.written_ottavas((sp, vi), v);
                self.marks_of_events(st, (sp, vi), v);
                self.object_texts((sp, vi), v);
                for c in v.counts.iter().filter(|c| !hidden(c.tweak.as_deref())) {
                    let every = c.every.unwrap_or(self.style.count.every).max(1);
                    let parens = c.parens.unwrap_or(self.style.count.parentheses);
                    let bars: Vec<_> = st.bars.iter().filter(|b| b.start >= c.start && b.start < c.end).enumerate().map(|(k, b)| (c.from + k as u32, b.start)).collect();
                    let numbers: Vec<_> = bars.iter().filter(|b| b.0.is_multiple_of(every)).collect();
                    let texts = tweak::texts(c.tweak.as_deref()).cloned().unwrap_or_default();
                    for (k, &&(n, t)) in numbers.iter().enumerate() {
                        if !self.shown(sp, self.score.measure_at(t)) {
                            continue;
                        }
                        let number = if parens { format!("({n})") } else { n.to_string() };
                        let before = printed(&texts.before).filter(|_| k == 0);
                        let after = printed(&texts.after).filter(|_| k + 1 == numbers.len());
                        self.put_words((sp, vi), t, Rank::Direction, true, &[], &joined(Some(joined(before, Some(number))), after));
                    }
                    for (f, t) in texts.places() {
                        let k = ((f * bars.len() as f64) as usize).min(bars.len().saturating_sub(1));
                        if let Some(b) = bars.get(k).filter(|b| self.shown(sp, self.score.measure_at(b.1))) {
                            self.put_words((sp, vi), b.1, Rank::Direction, true, &[], &text_of(t));
                        }
                    }
                }
            }
            if !linked {
                self.octave_lines(st, sp);
                self.staff_labels(st, sp);
            }
        }
    }

    /// What stands over a staff rather than a note: its tuning and capo, the
    /// names of ossias, and where a section divides onto staves and joins.
    fn staff_labels(&mut self, st: &Staff, sp: usize) {
        let part = self.part;
        let italic: Attrs = &[("font-style", "italic")];
        if let Some(fr) = part.frets_on(st.place.as_ref()).filter(|_| st.place.as_ref().map_or(sp == 0, |p| p.row == 0)) {
            for (t, label, _) in crate::layout::fret_labels(fr, self.style) {
                self.put_words((sp, 0), t, Rank::Direction, true, &[], &label);
            }
        }
        if st.place.as_ref().map_or(sp == 0, |p| p.row == 0) && st.tab.is_none() {
            for (t, _, tuning) in part.bowed_tunings() {
                self.put((sp, 0), t, Rank::Direction, Some(true), |x| {
                    x.open("direction-type", &[]);
                    x.open("scordatura", &[]);
                    for (i, s) in tuning.strings.iter().enumerate().rev() {
                        x.open("accord", &[("string", &(i + 1).to_string())]);
                        x.leaf("tuning-step", &[], &crate::pitch::STEP_NAMES[s.open.step as usize].to_string());
                        if s.open.alter != 0 {
                            x.number("tuning-alter", s.open.alter as i64);
                        }
                        x.number("tuning-octave", s.open.octave as i64);
                        x.close();
                    }
                    x.close();
                    x.close();
                });
            }
        }
        for (t, _, label) in st.ossia.iter().flat_map(|o| &o.segments) {
            self.put_words((sp, 0), *t, Rank::Direction, true, italic, label);
        }
        let on_staves = |d: &&crate::model::DivisiPassage| d.mode == crate::ast::DivisiMode::Staves;
        let mut passages: Vec<_> = part.divisi.iter().filter(on_staves).collect();
        passages.sort_by_key(|d| d.start);
        for (i, d) in passages.iter().enumerate() {
            let joined = i.checked_sub(1).is_none_or(|k| passages[k].end < d.start);
            if st.divisi == Some(0) && !d.solo && (joined || passages[i - 1].divisions != d.divisions) {
                self.put_words((sp, 0), d.start, Rank::Direction, true, &[], &self.style.divisi.label);
            }
            let ends = d.end < self.score.measures.last().map_or(Frac::ZERO, |m| m.start + m.len) && passages.get(i + 1).is_none_or(|n| n.start > d.end);
            if st.divisi.is_none() && st.ossia.is_none() && ends {
                self.put_words((sp, 0), d.end, Rank::Direction, true, &[], &d.unison);
            }
        }
    }

    /// Whether what a voice has goes below the staff if nothing says where:
    /// that of the lower voices.
    fn lower_voice(st: &Staff, vi: usize) -> bool {
        st.voices[..vi].iter().any(|v| !v.cue) && !st.voices[vi].cue
    }

    fn marks_of_events(&mut self, st: &Staff, at: (usize, usize), v: &Voice) {
        // The setting of a harp's pedals so far, and whether the damper
        // pedal is down.
        let mut harp = [None; 7];
        let mut down = false;
        if v.symbols != SymbolKind::Chords {
            let line = v.events.iter().filter_map(|e| Some((e.time, e.chord_symbol.as_deref()?, self.shown(at.0, e.measure) && !hidden(e.tweak(Obj::Symbol(v.symbols))))));
            self.analysis(at, v.symbols, &line.collect::<Vec<_>>(), v.chords.unwrap_or(false));
        }
        for e in &v.events {
            let shown = self.shown(at.0, e.measure);
            if let Some(text) = e.chord_symbol.as_deref().filter(|_| v.symbols == SymbolKind::Chords && shown && !hidden(e.tweak(Obj::Symbol(SymbolKind::Chords)))) {
                // A cue has its chord symbols as it writes them.
                let iv = if v.cue { crate::pitch::Interval::UNISON } else { st.chord_transposition_at(e.time) };
                self.harmony(at.0, at.1, e.time, text, iv, v.chords.unwrap_or(true));
            }
            if let Some(p) = &e.harp_pedals {
                for (now, new) in harp.iter_mut().zip(p.pedals) {
                    *now = new.or(*now);
                }
                if shown {
                    self.harp_pedals(st, at, e, p, &harp);
                }
            }
            if !shown {
                continue;
            }
            if let Some(l) = e.levers.as_ref().filter(|l| !hidden(l.tweak.as_deref())) {
                let names = l.names(self.style);
                let diamonds = l.diamonds(self.style).iter().map(|p| format!("{}{}{}", STEP_NAMES[p.step as usize], accidental_text(p.alter), p.octave)).collect::<Vec<_>>().join(" ");
                let text = [names, diamonds].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
                let above = self.harp_side(st, l.placement.as_deref().unwrap_or(&self.style.levers.placement));
                self.put_words(at, e.time, Rank::Direction, above, &[], &text);
            }
            for d in e.drawbars.iter().filter(|d| !hidden(d.tweak.as_deref())) {
                self.put_words(at, e.time, Rank::Direction, true, &[], &drawbars(d));
            }
            if let Some((label, above)) = e.cue_label.as_ref().filter(|_| !hidden(e.tweak(Obj::CueLabel))) {
                self.put_words(at, e.time, Rank::Direction, *above, &[], label);
            }
            let above = !Self::lower_voice(st, at.1);
            for l in &e.labels {
                self.put_words(at, e.time, Rank::Direction, above, &[], l);
            }
            for m in e.texts.iter().filter(|m| !hidden(m.tweak.as_deref())) {
                let above = match m.placement {
                    Placement::Above => true,
                    Placement::Below => false,
                    Placement::Auto => above && v.dyn_line != Some(crate::ast::DynPlace::Between),
                };
                let registration = m.role == "registration";
                let boxed = (registration && m.enclosure.as_deref().unwrap_or(&self.style.registration.enclosure) == "box").then_some("rectangle");
                let frame = boxed.or(m.enclosure.as_deref().filter(|e| m.role == crate::extension::ROLE && *e == "circle"));
                let top = registration && m.place.as_deref().unwrap_or(&self.style.registration.placement) == "system";
                let (t, rank) = match m.bar {
                    Some(b) if !b.start => (e.time + b.after, Rank::End),
                    _ => (e.time, Rank::Direction),
                };
                self.block(at, (t, rank), above, top, &text::runs(&m.text, m.markup, m.italic == Some(true), m.bold == Some(true)), frame);
            }
            for (j, _) in e.stop_jambs.iter().filter(|(j, _)| !hidden(j.tweak.as_deref())) {
                let top = j.placement.as_deref().unwrap_or(&self.style.stop_jamb.placement) == "system";
                self.block(at, (e.time, Rank::Direction), true, top, &stop_jamb(j), None);
            }
            self.dynamics(st, at, v, e);
            if let Some(press) = e.pedal.filter(|_| !hidden(e.tweak(Obj::Pedal))) {
                let how = match (press, down) {
                    (true, false) => "start",
                    (true, true) => "change",
                    (false, _) => "stop",
                };
                down = press;
                let texts = tweak::texts(e.tweak(Obj::Pedal)).cloned().unwrap_or_default();
                self.put(at, e.time, Rank::Direction, Some(false), |x| {
                    printed(&texts.before).iter().for_each(|t| words(x, &[], t));
                    x.open("direction-type", &[]);
                    x.empty("pedal", &[("type", how), ("line", "no"), ("sign", "yes")]);
                    x.close();
                    printed(&texts.after).iter().for_each(|t| words(x, &[], t));
                });
            }
        }
    }

    /// A text of some runs, `top` for one above the whole system; nothing if
    /// it prints nothing.
    fn block(&mut self, at: (usize, usize), (t, rank): (Frac, Rank), above: bool, top: bool, runs: &[text::Run], frame: Option<&str>) {
        if runs.is_empty() {
            return;
        }
        let mut attrs = vec![("placement", side(above))];
        if top {
            attrs.push(("system", "only-top"));
        }
        let xml = self.direction(at.0, Some(at.1), &attrs, |x| styled(x, runs, frame), |_| {});
        self.item(at.0, at.1, t, rank, What::Xml(xml));
    }

    fn dynamics(&mut self, st: &Staff, at: (usize, usize), v: &Voice, e: &Event) {
        for d in &e.dynamics {
            let known = crate::commands::DYNAMICS.iter().find(|n| *n == d);
            let own = known.and_then(|n| e.tweak(Obj::Dynamic(n)));
            if hidden(own) {
                continue;
            }
            let above = own.and_then(|t| t.above()).unwrap_or(self.dynamics_above(st, v, e));
            let parens = own.and_then(|t| t.flag("parentheses")) == Some(true);
            let xml = self.direction(
                at.0,
                Some(at.1),
                &[("placement", side(above))],
                |x| {
                    let texts = tweak::texts(own);
                    if let Some(t) = texts.and_then(|t| printed(&t.before)) {
                        words(x, ITALIC, &t);
                    }
                    x.open("direction-type", &[]);
                    x.open("dynamics", &[]);
                    match known {
                        Some(n) if !parens => x.empty(n, &[]),
                        _ => x.leaf("other-dynamics", &[], &if parens { format!("({d})") } else { d.clone() }),
                    }
                    x.close();
                    x.close();
                    if let Some(t) = texts.and_then(|t| printed(&t.after)) {
                        words(x, ITALIC, &t);
                    }
                },
                |x| {
                    if let Some(n) = loudness(d) {
                        x.empty("sound", &[("dynamics", &n.to_string())]);
                    }
                },
            );
            self.item(at.0, at.1, e.time, Rank::Direction, What::Xml(xml));
        }
    }

    // ── harps ────────────────────────────────────────────────────────────

    /// Whether settings placed `between` a harp's staves, `above` or `below`
    /// go above this staff.
    fn harp_side(&self, st: &Staff, place: &str) -> bool {
        match place {
            "above" => true,
            "below" => false,
            _ => st.place.as_ref().map_or(st.index_in_part, |p| p.row) != 0,
        }
    }

    /// A pedal setting or change. `<harp-pedals>` always holds the whole
    /// setting, so a change gives the pedals that stay as they are too.
    fn harp_pedals(&mut self, st: &Staff, at: (usize, usize), e: &Event, p: &HarpPedals, now: &[Option<i8>; 7]) {
        if p.show.as_deref() == Some("none") || hidden(p.tweak.as_deref()) {
            return;
        }
        let above = self.harp_side(st, p.placement.as_deref().unwrap_or(&self.style.pedals.placement));
        if let Some(t) = &p.text {
            self.put_words(at, e.time, Rank::Direction, above, &[], &text::plain(t, true));
        }
        self.put(at, e.time, Rank::Direction, Some(above), |x| {
            x.open("direction-type", &[]);
            x.open("harp-pedals", &[]);
            for step in PEDAL_ORDER {
                x.open("pedal-tuning", &[]);
                x.leaf("pedal-step", &[], &STEP_NAMES[step as usize].to_string());
                x.number("pedal-alter", now[step as usize].unwrap_or(0) as i64);
                x.close();
            }
            x.close();
            x.close();
        });
    }

    // ── lines ────────────────────────────────────────────────────────────

    fn hairpins(&mut self, st: &Staff, at: (usize, usize), v: &Voice) {
        for (n, h) in v.hairpins.iter().enumerate() {
            let Some(number) = self.spans.number(Kind::Hairpin, at.0, at.1, n).map(str::to_string) else { continue };
            if hidden(h.tweak.as_deref()) {
                continue;
            }
            let (a, b) = (&v.events[h.start], &v.events[h.end]);
            let above = h.tweak.as_deref().and_then(|t| t.above()).unwrap_or(self.dynamics_above(st, v, a));
            // It ends where its last event starts; on one event, where that ends.
            let end = if h.start == h.end { b.end() } else { b.time };
            let cs = &self.style.cresc;
            let own = h.tweak.as_ref().map(|t| t.texts.clone()).unwrap_or_default();
            self.words_along(at, v, (h.start, h.end), (a.time, b.time), above, ITALIC, &own);
            let written_out = h.look.as_deref().filter(|l| l.form.as_deref().unwrap_or(&cs.form) != "hairpin");
            let Some(l) = written_out else {
                let mut attrs = vec![("type", if h.cresc { "crescendo" } else { "diminuendo" }), ("number", number.as_str())];
                // From or to nothing.
                let niente = |e: &Event| e.dynamics.iter().any(|d| d == "n");
                if h.cresc && niente(a) {
                    attrs.push(("niente", "yes"));
                }
                if let Some(l) = &h.look {
                    match l.style.as_deref().unwrap_or(&cs.hairpin_style) {
                        "solid" => {}
                        s => attrs.push(("line-type", line_type(s))),
                    }
                }
                self.put(at, a.time, Rank::Direction, Some(above), |x| {
                    if let Some(t) = printed(&own.before) {
                        words(x, ITALIC, &t);
                    }
                    typed(x, "wedge", &attrs)
                });
                let mut attrs = vec![("type", "stop"), ("number", number.as_str())];
                if !h.cresc && niente(b) {
                    attrs.push(("niente", "yes"));
                }
                self.put(at, end, Rank::End, Some(above), |x| {
                    typed(x, "wedge", &attrs);
                    if let Some(t) = printed(&own.after) {
                        words(x, ITALIC, &t);
                    }
                });
                continue;
            };
            // *cresc.* and a line, with *poco a poco* and other words along it.
            let word = match &l.text {
                Some(t) => text_of(t),
                None if l.word == "decresc" => "decresc.".into(),
                None => if h.cresc { cs.cresc_text.clone() } else { cs.dim_text.clone() },
            };
            let poco = |at: &str| (l.poco.as_deref().unwrap_or(&cs.poco) == at).then(|| cs.poco_text.clone());
            let start = joined(printed(&own.before), Some(joined(Some(word), poco("start"))));
            let middle = joined(printed(&l.middle), poco("middle"));
            let last = joined(Some(joined(poco("end"), printed(&l.end_text))), printed(&own.after));
            let spread = joined(printed(&l.spread), poco("spread"));
            let dashes = l.style.as_deref().unwrap_or(&cs.style) != "none";
            let italic = ITALIC;
            self.put(at, a.time, Rank::Direction, Some(above), |x| {
                if !start.is_empty() {
                    words(x, italic, &start);
                }
                if dashes {
                    typed(x, "dashes", &[("type", "start"), ("number", &number)]);
                } else if start.is_empty() {
                    words(x, italic, "");
                }
            });
            // The events nearest to where the other words go.
            let near = |f: f64| {
                let t = a.time.f64() + (b.time - a.time).f64() * f;
                v.events[h.start..=h.end].iter().rev().find(|e| e.time.f64() <= t + 1e-9).map_or(a.time, |e| e.time)
            };
            let middle_at = l.middle_at.as_deref().and_then(|m| m.parse::<f64>().ok()).unwrap_or(cs.middle_at) / 100.0;
            self.put_words(at, near(middle_at), Rank::Direction, above, italic, &middle);
            let n = spread.split_whitespace().count() as f64;
            for (k, w) in spread.split_whitespace().enumerate() {
                self.put_words(at, near((k as f64 + 1.0) / (n + 1.0)), Rank::Direction, above, italic, w);
            }
            if dashes {
                self.put(at, end, Rank::End, Some(above), |x| typed(x, "dashes", &[("type", "stop"), ("number", &number)]));
            }
            // The last words are before the dynamic it goes to.
            self.put_words(at, v.events[h.end.saturating_sub(1).max(h.start)].time, Rank::Direction, above, italic, &last);
        }
    }

    /// The texts of slurs, pedals, vertical lines and slides from or to
    /// nowhere, whose own elements hold none: directions where they are.
    fn object_texts(&mut self, at: (usize, usize), v: &Voice) {
        for (n, &(a, b)) in v.slurs.iter().enumerate() {
            let (ea, eb) = (&v.events[a], &v.events[b]);
            let own = ea.tweak(Obj::Slur(v.slurs[..n].iter().filter(|s| s.0 == a).count()));
            let Some(t) = tweak::texts(own).filter(|_| !hidden(own)) else { continue };
            let above = own.and_then(|t| t.above()).unwrap_or(true);
            self.put_words(at, ea.time, Rank::Direction, above, &[], &printed(&t.before).unwrap_or_default());
            self.words_along(at, v, (a, b), (ea.time, eb.time), above, &[], t);
            self.put_words(at, eb.time, Rank::Direction, above, &[], &printed(&t.after).unwrap_or_default());
        }
        for (ei, e) in v.events.iter().enumerate() {
            let own = e.tweak(Obj::Pedal);
            if let Some(t) = tweak::texts(own).filter(|t| e.pedal == Some(true) && !t.along.is_empty() && !hidden(own)) {
                let end = crate::layout::pedal_end(v, ei);
                self.words_along(at, v, (ei, end), (e.time, if v.events[end].pedal.is_some() { v.events[end].time } else { v.events[end].end() }), false, &[], t);
            }
            for (n, (way, _)) in e.techniques.iter().enumerate().filter(|(_, (t, _))| matches!(t, Technique::SlideIn { .. } | Technique::SlideOut { .. })) {
                let own = e.tweak(Obj::Technique(n));
                if let Some(t) = tweak::texts(own).filter(|_| !hidden(own)) {
                    let text = if matches!(way, Technique::SlideIn { .. }) { &t.before } else { &t.after };
                    self.put_words(at, e.time, Rank::Direction, true, ITALIC, &printed(text).unwrap_or_default());
                }
            }
        }
        for l in v.vlines.iter().filter(|l| !hidden(l.tweak.as_deref())) {
            let Some(t) = tweak::texts(l.tweak.as_deref()) else { continue };
            let time = v.events[l.at].time;
            for t in t.before.iter().chain(t.along.iter().map(|a| &a.1)) {
                self.put_words(at, time, Rank::Direction, true, ITALIC, &text_of(t));
            }
            self.put_words(at, time, Rank::Direction, false, ITALIC, &printed(&t.after).unwrap_or_default());
        }
    }

    /// The texts along a span from event `a` to `b`, which lasts from `from` to
    /// `to`: each at the last event before its place.
    #[allow(clippy::too_many_arguments)]
    fn words_along(&mut self, at: (usize, usize), v: &Voice, (a, b): (usize, usize), (from, to): (Frac, Frac), above: bool, attrs: Attrs, texts: &tweak::MarkTexts) {
        for (f, t) in texts.places() {
            let t0 = from.f64() + (to - from).f64() * f;
            let time = v.events[a..=b].iter().rev().find(|e| e.time.f64() <= t0 + 1e-9).map_or(from, |e| e.time);
            self.put_words(at, time, Rank::Direction, above, attrs, &text_of(t));
        }
    }

    /// `#line`: a bracket with its texts.
    fn lines(&mut self, st: &Staff, at: (usize, usize), v: &Voice) {
        for (n, l) in v.lines.iter().enumerate() {
            let Some(number) = self.spans.number(Kind::Line, at.0, at.1, n).map(str::to_string) else { continue };
            if hidden(l.tweak.as_deref()) {
                continue;
            }
            let ls = &self.style.lines;
            let (a, b) = (&v.events[l.start], &v.events[l.end]);
            let above = match l.spec.placement {
                Placement::Above => true,
                Placement::Below => false,
                Placement::Auto if v.dyn_line.is_some() => self.dynamics_above(st, v, a),
                Placement::Auto => ls.placement != "below" && !Self::lower_voice(st, at.1),
            };
            let kind = line_type(l.spec.style.as_deref().unwrap_or(&ls.style));
            let start = line_end(l.spec.start_cap.as_deref().unwrap_or(&ls.start), above);
            let end = line_end(l.spec.end_cap.as_deref().unwrap_or(&ls.end), above);
            let own = l.tweak.as_ref().map(|t| t.texts.clone()).unwrap_or_default();
            let mut inner = own.clone();
            inner.along.extend(crate::layout::spread_words(&l.spec.spread, l.spec.text.is_none()).into_iter().map(|(f, t)| ((f * 100.0).to_string(), t)));
            inner.along.extend(l.spec.repeat.clone().map(|t| ("50".to_string(), t)));
            self.words_along(at, v, (l.start, l.end), (a.time, b.end()), above, &[], &inner);
            let some = |t: String| Some(t).filter(|t| !t.is_empty());
            let texts = (some(joined(printed(&own.before), printed(&l.spec.text))), printed(&l.spec.middle), some(joined(printed(&l.spec.end_text), printed(&own.after))));
            self.put(at, a.time, Rank::Direction, Some(above), |x| {
                if let Some(t) = &texts.0 {
                    words(x, &[], t);
                }
                typed(x, "bracket", &[("type", "start"), ("number", &number), ("line-end", start), ("line-type", kind)]);
            });
            if let Some(t) = &texts.1 {
                self.put_words(at, v.events[(l.start + l.end).div_ceil(2)].time, Rank::Direction, above, &[], t);
            }
            self.put(at, b.end(), Rank::End, Some(above), |x| {
                typed(x, "bracket", &[("type", "stop"), ("number", &number), ("line-end", end), ("line-type", kind)]);
                if let Some(t) = &texts.2 {
                    words(x, &[], t);
                }
            });
        }
    }

    /// Whether a technique's line is on this staff, when a part shows
    /// notation and tab.
    fn text_line_shown(&self, st: &Staff, l: &TextLine) -> bool {
        let technique = matches!(l.role, "vibrato" | "palm-mute" | "let-ring" | "harmonic");
        let staves = self.style.techniques.staves.as_str();
        if self.linked_tab(st) {
            return technique && staves != "notation";
        }
        let has_tab = self.staves().any(|s| self.linked_tab(s));
        !(technique && has_tab && staves == "tab")
    }

    /// The vibrato lines of a voice that start or stop at an event: their
    /// numbers, and whether they start there. They are ornaments of the notes.
    pub(super) fn vibrato_at(&self, st: &Staff, (sp, vi): (usize, usize), ei: usize) -> Vec<(String, bool)> {
        let lines = st.voices[vi].text_lines.iter().enumerate().filter(|(_, l)| l.role == "vibrato" && self.text_line_shown(st, l) && !hidden(l.tweak.as_deref()));
        lines
            .filter_map(|(n, l)| Some((self.spans.number(Kind::TextLine, sp, vi, n)?, l)))
            .flat_map(|(n, l)| [(l.start == ei).then(|| (n.to_string(), true)), (l.end == ei).then(|| (n.to_string(), false))])
            .flatten()
            .collect()
    }

    /// *sul G*, barrés, P.M., *let ring* and P.H.
    fn text_lines(&mut self, st: &Staff, at: (usize, usize), v: &Voice) {
        for (n, l) in v.text_lines.iter().enumerate().filter(|(_, l)| l.role != "vibrato") {
            let Some(number) = self.spans.number(Kind::TextLine, at.0, at.1, n).map(str::to_string) else { continue };
            if !self.text_line_shown(st, l) || hidden(l.tweak.as_deref()) {
                continue;
            }
            let ts = &self.style.techniques;
            let label = match l.role {
                "palm-mute" => ts.palm_mute_text.clone(),
                "let-ring" => ts.let_ring_text.clone(),
                "harmonic" => ts.harmonic_text(&l.label),
                _ => l.label.clone(),
            };
            let (a, b) = (&v.events[l.start], &v.events[l.end]);
            let own = l.tweak.as_ref().map(|t| t.texts.clone()).unwrap_or_default();
            let label = joined(printed(&own.before), Some(label));
            if l.start == l.end {
                let label = joined(Some(label), printed(&own.after));
                self.put_words(at, a.time, Rank::Direction, true, &[], &label);
                continue;
            }
            self.put(at, a.time, Rank::Direction, Some(true), |x| {
                words(x, &[], &label);
                typed(x, "bracket", &[("type", "start"), ("number", &number), ("line-end", "none"), ("line-type", "dashed")]);
            });
            self.words_along(at, v, (l.start, l.end), (a.time, b.end()), true, &[], &own);
            self.put(at, b.end(), Rank::End, Some(true), |x| {
                typed(x, "bracket", &[("type", "stop"), ("number", &number), ("line-end", "down"), ("line-type", "dashed")]);
                if let Some(t) = printed(&own.after) {
                    words(x, &[], &t);
                }
            });
        }
    }

    // ── octave signs ─────────────────────────────────────────────────────

    /// The signs written with `#ottava`.
    fn written_ottavas(&mut self, at: (usize, usize), v: &Voice) {
        for (n, (octaves, a, b)) in ottavas(&v.events).into_iter().enumerate() {
            let Some(number) = self.spans.number(Kind::Ottava, at.0, at.1, n).map(str::to_string) else { continue };
            if !hidden(v.events[a].tweak(Obj::Ottava)) {
                self.octave_shift(at, octaves, (v.events[a].time, v.events[b].end()), &number);
            }
        }
    }

    /// The signs added to fit the music, which are for every voice.
    fn octave_lines(&mut self, st: &Staff, sp: usize) {
        for &(from, to, octaves) in &st.octave_lines {
            // From the first note under it to the end of the last.
            let under = || st.voices.iter().flat_map(|v| &v.events).filter(|e| e.time >= from && e.time < to && !e.heads.is_empty() && e.ottava == octaves);
            let ends = under().map(|e| e.time).min().zip(under().map(|e| e.end()).max());
            if let Some((a, b)) = ends.filter(|e| self.shown(sp, self.score.measure_at(e.0))) {
                self.octave_shift((sp, 0), octaves, (a, b), "16");
            }
        }
    }

    fn octave_shift(&mut self, at: (usize, usize), octaves: i8, (from, to): (Frac, Frac), number: &str) {
        // The type says which way the notes are moved on the staff: 8va
        // writes them lower than they sound.
        let kind = if octaves > 0 { "down" } else { "up" };
        let size = if octaves.abs() == 1 { "8" } else { "15" };
        self.put(at, from, Rank::Direction, Some(octaves > 0), |x| typed(x, "octave-shift", &[("type", kind), ("number", number), ("size", size)]));
        self.put(at, to, Rank::End, Some(octaves > 0), |x| typed(x, "octave-shift", &[("type", "stop"), ("number", number), ("size", size)]));
    }
}

fn words(x: &mut Xml, attrs: Attrs, text: &str) {
    x.open("direction-type", &[]);
    // Upright said out loud: some programs have words slanted otherwise.
    let upright = ("font-style", "normal");
    let attrs: Vec<_> = attrs.iter().copied().chain((!attrs.iter().any(|a| a.0 == upright.0)).then_some(upright)).collect();
    x.leaf("words", &attrs, text);
    x.close();
}

/// A text with the parts of it that are italic or bold, in a frame or not;
/// nothing if it prints nothing.
fn styled(x: &mut Xml, runs: &[text::Run], frame: Option<&str>) {
    if runs.is_empty() {
        return;
    }
    x.open("direction-type", &[]);
    for r in runs {
        let mut attrs = vec![("font-style", if r.italic { "italic" } else { "normal" }), ("font-weight", if r.bold { "bold" } else { "normal" })];
        if let Some(shape) = frame {
            attrs.push(("enclosure", shape));
        }
        if r.text.starts_with(' ') || r.text.ends_with(' ') || r.text.contains('\n') {
            attrs.push(("xml:space", "preserve"));
        }
        x.leaf("words", &attrs, &r.text);
    }
    x.close();
}

/// A `<direction-type>` that holds one empty element.
fn typed(x: &mut Xml, name: &str, attrs: Attrs) {
    x.open("direction-type", &[]);
    x.empty(name, attrs);
    x.close();
}
