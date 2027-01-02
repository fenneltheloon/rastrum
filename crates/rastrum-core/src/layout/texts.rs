//! The texts whose size the layout asks for, worked out from the score alone.
//!
//! The host measures them (see [`crate::measure`]) before anything is spaced
//! or drawn, so the score is laid out once, with the sizes known. Where the
//! lines break is not known yet either, so a text that depends on it (the
//! `(cresc.)` after a system break) is here whether or not it will be drawn.
//!
//! Each text is put on a canvas the way the drawing puts it on the page, at
//! no place in particular. A text added to the drawing whose extent is looked
//! up must be added here too: a build
//! with debug assertions, as the tests are, stops at one that is not.

use super::{diagram, jamb, lines, markup_style, named_dynamics, placement_field, techniques, Engraver};
use crate::ast::{DrawbarSpec, LineText, StopJambSpec, SymbolKind};
use crate::model::{EvKind, HarpPedals, Mark, Staff};
use crate::render::{Canvas, SystemOut};
use crate::style::PedalStyle;
use crate::tweak::{self, Obj, Tweak};

impl Engraver<'_> {
    /// Every text to measure, as those of a single system without drawings.
    pub(super) fn measured_texts(&self) -> SystemOut {
        let mut all = Canvas::new();
        for (si, st) in self.s.staves.iter().enumerate() {
            let mut c = Canvas::new();
            self.staff_texts(&mut c, si);
            // An ossia staff is drawn at full size and then reduced.
            all.texts.extend(match &st.ossia {
                Some(o) => c.scaled(o.scale).texts,
                None => c.texts,
            });
        }
        for first in [true, false] {
            self.each_name_line(first, |scope, fields, line| all.with_fields(fields, |c| c.text_in(scope, 0.0, 0.0, line, self.st.text.name_size, "start", "normal", "name")));
        }
        self.system_symbol_texts(&mut all);
        self.measured_volta_texts(&mut all);
        for (_, mark) in &self.s.marks {
            self.mark_texts(&mut all, mark);
        }
        SystemOut { dynamics: named_dynamics(&all.texts, self.st.dynamics.scale), glyphs: super::symbol_glyphs(&all.texts), texts: all.texts, ..Default::default() }
    }

    /// The system-wide chord symbols and numerals, as each staff writes them.
    fn system_symbol_texts(&self, c: &mut Canvas) {
        let s = self.s;
        for (n, (t, text)) in s.chords.iter().enumerate() {
            let scope = self.system_chord_scope(n);
            if let Some(d) = &self.system_analysis[n] {
                c.in_scope(scope, |c| c.chord_symbol(0.0, 0.0, "start", d, self.symbol_size(d.kind)));
                continue;
            }
            // (Most staves write them alike.)
            let mut seen = vec![];
            for (si, st) in s.staves.iter().enumerate() {
                let capo = s.parts[st.part].frets.as_ref().map(|f| f.capo_at(*t));
                let way = (self.written_chord(si, text, *t), st.key_at(*t), capo);
                if !seen.contains(&way) {
                    seen.push(way);
                    let (d, capo) = self.system_chord(si, n, self.system_chord_bass[n]);
                    c.in_scope(scope, |c| std::iter::once(&d).chain(&capo).for_each(|d| c.chord_symbol(0.0, 0.0, "start", d, self.st.text.chord_size)));
                }
            }
        }
    }

    fn staff_texts(&self, c: &mut Canvas, si: usize) {
        let st = &self.s.staves[si];
        let ts = &self.st.text;
        self.system_start_texts(c, si);
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if let Some((d, capo)) = self.chords.get(&(si, vi, ei)) {
                    let size = if v.symbols == SymbolKind::Chords { self.event_chord_size(e) } else { self.symbol_size(v.symbols) };
                    c.in_scope(e.chord_scope, |c| std::iter::once(d).chain(capo).for_each(|d| c.chord_symbol(0.0, 0.0, "start", d, size)));
                }
                for (verse, l) in e.lyrics.iter().enumerate().filter_map(|(k, l)| Some((k, l.as_ref()?))) {
                    c.with_fields(&super::lyric_fields(verse), |c| {
                        for piece in l.text.split('~').filter(|t| !t.is_empty()) {
                            c.text_in(l.scope, 0.0, 0.0, piece, ts.lyric_size * tweak::size(&l.tweak), "start", "normal", "lyric");
                        }
                        if let Some(label) = &l.label {
                            c.text_in(l.scope, 0.0, 0.0, label.as_str(), ts.lyric_size, "start", "normal", "lyric");
                        }
                    });
                }
                for l in &e.labels {
                    c.text_in(e.scope, 0.0, 0.0, l.as_str(), ts.label_size, "start", "normal", "label");
                }
                for t in e.tweaks.iter().filter(|t| matches!(t.0, Obj::Dynamic(_))) {
                    let size = self.dynamic_text_size(Some(&t.1), self.st.dynamics.scale * Self::k(e));
                    t.1.texts.all().for_each(|t| c.markup_in(e.scope, 0.0, 0.0, &t.text, t.markup, size, "start", "normal", "dynamics", ""));
                }
                for m in &e.texts {
                    let size = self.markup_size(m, ts.expression_size);
                    if m.role == "registration" {
                        c.with_fields(placement_field(m), |c| c.block_in(m.scope, 0.0, 0.0, &m.text, size, m.role, self.registration_shape(m), 0.0, 0.0));
                        continue;
                    }
                    let role = if m.role.is_empty() { "expression" } else { m.role };
                    if let Some(shape) = m.enclosure.as_deref().filter(|_| role == crate::extension::ROLE) {
                        c.with_fields(placement_field(m), |c| c.enclosed_text(m.scope, 0.0, 0.0, m.text.as_str(), size, "start", markup_style(m), role, shape, 0.12, 0.35));
                        continue;
                    }
                    c.with_fields(placement_field(m), |c| c.markup_in(m.scope, 0.0, 0.0, &m.text, m.markup, size, "start", markup_style(m), role, &m.args));
                }
                if let Some((label, _)) = e.cue_label.as_ref().filter(|_| v.cue) {
                    let size = ts.label_size * e.tweak(Obj::CueLabel).map_or(1.0, Tweak::size);
                    c.text_in(e.scope, 0.0, 0.0, label.as_str(), size, "start", "normal", "cue-label");
                }
                for (j, _) in &e.stop_jambs {
                    // (Not adjusted: one that is hidden takes up room.)
                    let j = StopJambSpec { tweak: None, ..j.clone() };
                    jamb::JambLayout::of(&j, self.st).draw(c, &j, 0.0, 0.0);
                }
                if v.cue {
                    continue;
                }
                if let Some(p) = &e.harp_pedals {
                    self.pedal_texts(c, p);
                }
                if let Some(l) = &e.levers {
                    c.text_in(l.scope, 0.0, 0.0, l.names(self.st), ts.expression_size * tweak::size(&l.tweak), "start", "normal", "levers");
                }
                for d in e.heads.iter().flat_map(|h| &h.fingers).filter_map(|f| Some((f, f.diagram.as_ref()?))) {
                    diagram::DiagramLayout::of(d.1, d.0.scope, self.st).draw(c, 0.0, 0.0);
                }
                for d in &e.drawbars {
                    let (numbers, label) = drawbar_texts(d, d.show.as_deref().unwrap_or(&self.st.drawbars.show));
                    for t in [numbers.as_str(), label].into_iter().filter(|t| !t.is_empty()) {
                        c.text_in(d.scope, 0.0, 0.0, t, ts.expression_size, "start", "normal", "drawbars");
                    }
                }
            }
            let line = |c: &mut Canvas, scope: u32, role: &'static str, t: &LineText| c.markup_in(scope, 0.0, 0.0, &t.text, t.markup, ts.expression_size, "start", "normal", role, "");
            for l in &v.lines {
                let again = l.spec.text.as_ref().filter(|_| l.spec.notes != Some(true) && self.st.lines.continuation_text && l.start != l.end).map(lines::continued);
                let texts = lines::LineTexts::of(l);
                for t in [&texts.start, &again, &l.spec.middle, &texts.end].into_iter().flatten().chain(texts.inner()) {
                    line(c, l.spec.scope, "line", t);
                }
            }
            for h in v.hairpins.iter().filter(|h| lines::cresc_in_text(h, &self.st.cresc)) {
                let t = lines::CrescTexts::of(h, &self.st.cresc);
                let again = t.word.as_ref().filter(|_| self.st.cresc.continuation_text && h.start != h.end).map(lines::continued);
                let scope = h.look.as_ref().map_or(0, |l| l.scope);
                for t in [t.start, again, t.middle, t.end].into_iter().flatten().chain(t.spread).chain(t.along.into_iter().map(|a| a.1)) {
                    line(c, scope, "cresc", &t);
                }
            }
            for h in v.hairpins.iter().filter(|h| !lines::cresc_in_text(h, &self.st.cresc)) {
                let (role, scope) = self.hairpin_role((si, vi), h);
                lines::HairpinTexts::of(h, &self.st.cresc).all().for_each(|t| line(c, scope, role, t));
            }
            self.measured_object_texts(c, v);
            for l in v.text_lines.iter().filter(|l| self.text_line_shown(si, l)) {
                let label = self.text_line_label(l);
                let size = self.text_line_size(l);
                for t in tweak::texts(l.tweak.as_deref()).into_iter().flat_map(|t| t.all()) {
                    c.markup_in(l.scope, 0.0, 0.0, &t.text, t.markup, size, "start", "normal", Self::text_line_role(l), "");
                }
                if label.is_empty() {
                    continue;
                }
                if l.start != l.end {
                    c.text_in(l.scope, 0.0, 0.0, techniques::continued(&label), size, "start", "normal", l.role);
                }
                c.text_in(l.scope, 0.0, 0.0, label, size, "start", "normal", l.role);
            }
        }
    }

    /// The texts of a staff that go where a system starts, and so follow the
    /// rules in effect wherever one may.
    fn system_start_texts(&self, c: &mut Canvas, si: usize) {
        let s = self.s;
        let st = &s.staves[si];
        let ts = &self.st.text;
        let scopes = |last: usize| {
            let mut all: Vec<u32> = s.measures.iter().take(last + 1).map(|m| self.scope_at(si, m.start)).collect();
            all.sort_unstable();
            all.dedup();
            all
        };
        if let Some(o) = &st.ossia {
            for (t, _, label) in o.segments.iter().filter(|g| !g.2.is_empty()) {
                for scope in scopes(s.measure_at(*t)) {
                    c.text_in(scope, 0.0, 0.0, label.as_str(), ts.expression_size / o.scale, "start", "italic", "ossia");
                }
            }
        }
        for label in self.divisi_labels(si) {
            for scope in scopes(s.measures.len()) {
                c.text_in(scope, 0.0, 0.0, label, ts.label_size, "start", "normal", "label");
            }
        }
        // Who plays on a staff that players share, said again.
        for x in s.condensed.iter().flat_map(|g| &g.staves).filter(|x| x.part == st.part) {
            let Some(v) = st.voices.first() else { continue };
            for (m, label) in x.labels.iter().enumerate().filter_map(|(m, l)| Some((m, l.as_deref().filter(|l| !l.is_empty())?))) {
                if let Some(e) = v.events[super::events_in(v, m)].iter().find(|e| e.kind == EvKind::Note) {
                    c.text_in(e.scope, 0.0, 0.0, label, ts.label_size, "start", "normal", "label");
                }
            }
        }
    }

    /// What `divisi_system_label` may give for a staff.
    fn divisi_labels(&self, si: usize) -> Vec<&str> {
        let st: &Staff = &self.s.staves[si];
        let p = &self.s.parts[st.part];
        let staves = p.divisi.iter().filter(|d| d.mode == crate::ast::DivisiMode::Staves);
        let mut all: Vec<&str> = match st.divisi {
            Some(0) if staves.clone().any(|d| !d.solo) => vec![&self.st.divisi.label],
            None => staves.map(|d| d.unison.as_str()).collect(),
            _ => vec![],
        };
        all.sort_unstable();
        all.dedup();
        all
    }

    fn pedal_texts(&self, c: &mut Canvas, p: &HarpPedals) {
        let ps = &self.st.pedals;
        let size = self.st.text.expression_size;
        if let Some(t) = &p.text {
            c.markup_in(p.scope, 0.0, 0.0, t, true, size, "start", "normal", "harp-pedals", "");
            return;
        }
        let show = pedals_shown(p, ps);
        if show == "none" || (show == "diagram" && p.full()) {
            return;
        }
        for t in pedal_names(p, ps) {
            c.enclosed_text(p.scope, 0.0, 0.0, t, size, "start", "normal", "harp-pedals", p.enclosure.as_deref().unwrap_or(&ps.enclosure), 0.12, 0.35);
        }
    }

    fn mark_texts(&self, c: &mut Canvas, mark: &Mark) {
        let ts = &self.st.text;
        match mark {
            Mark::Tempo(tp) => {
                let number = tp.beat.as_ref().and(tp.bpm.as_deref()).map(|bpm| metronome_number(bpm, tp.paren));
                c.in_scope(tp.scope, |c| {
                    c.with_fields(&super::tempo_fields(tp), |c| {
                        if let Some(t) = &tp.text {
                            c.text(0.0, 0.0, t.as_str(), ts.tempo_size, "start", "bold", "tempo");
                        }
                        if let Some(n) = number {
                            if tp.paren {
                                c.text(0.0, 0.0, "(", ts.tempo_size * 0.9, "start", "normal", "metronome");
                            }
                            c.text(0.0, 0.0, n, ts.tempo_size * 0.9, "start", "normal", "metronome");
                        }
                    })
                });
            }
            Mark::Rehearsal(label, shape, scope) => {
                let shape = shape.as_deref().unwrap_or(&self.st.marks.rehearsal_enclosure);
                c.enclosed_text(*scope, 0.0, 0.0, label.as_str(), ts.rehearsal_size, "start", "bold", "rehearsal", shape, self.ed.text_enclosure_thickness, 0.4);
            }
            Mark::Text(m) => {
                let size = self.markup_size(m, ts.tempo_size);
                c.with_fields(placement_field(m), |c| c.markup_in(m.scope, 0.0, 0.0, &m.text, m.markup, size, "start", markup_style(m), "system-text", &m.args));
            }
            Mark::Segno | Mark::Coda => {}
        }
    }
}

/// How a harp's pedals are shown: `diagram`, `names` or `none`.
pub(super) fn pedals_shown<'a>(p: &'a HarpPedals, ps: &PedalStyle) -> &'a str {
    match p.show.as_deref() {
        Some(sh) => sh,
        None if p.full() && !p.generated && ps.opening == "names" => "names",
        None if p.full() && (p.generated || ps.opening == "diagram") => "diagram",
        None if ps.changes == "diagram" => "diagram",
        None => "names",
    }
}

/// The note names of a pedal change, a line for each foot or one for both.
pub(super) fn pedal_names(p: &HarpPedals, ps: &PedalStyle) -> Vec<String> {
    let name = |step: u8| -> Option<String> {
        let a = p.pedals[step as usize]?;
        let sign = match a {
            -1 => "♭",
            1 => "♯",
            _ => "♮",
        };
        Some(format!("{}{sign}", crate::model::step_letter(step)))
    };
    let feet = |steps: &[u8]| steps.iter().filter_map(|s| name(*s)).collect::<Vec<_>>().join(" ");
    let left = feet(&crate::model::HARP_LEFT_FOOT);
    let right = feet(&crate::model::HARP_RIGHT_FOOT);
    if ps.stack == "feet" {
        // Right foot above the left foot, whichever side.
        return [right, left].into_iter().filter(|t| !t.is_empty()).collect();
    }
    vec![[left, right].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")]
}

/// A drawbar setting's numbers and the label of its diagram, empty where
/// `show` (`diagram`, `numbers` or `both`) leaves them out.
pub(super) fn drawbar_texts(d: &DrawbarSpec, show: &str) -> (String, &'static str) {
    let label = match d.manual.as_str() {
        "lower" => "Lower",
        "pedal" => "Pedal",
        _ => "",
    };
    let digits = |r: &[u8]| r.iter().map(|n| n.to_string()).collect::<String>();
    let numbers = if d.digits.len() == 9 { [&d.digits[..2], &d.digits[2..6], &d.digits[6..]].map(digits).join(" ") } else { digits(&d.digits) };
    match show {
        "numbers" if label.is_empty() => (numbers, ""),
        "numbers" => (format!("{label}: {numbers}"), ""),
        "both" => (numbers, label),
        _ => (String::new(), label),
    }
}

/// A metronome mark's number, after its note: ` = 120`.
pub(super) fn metronome_number(bpm: &str, paren: bool) -> String {
    format!(" = {bpm}{}", if paren { ")" } else { "" })
}
