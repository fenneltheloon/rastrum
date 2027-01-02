//! Tablature staves, and the tuning and capo labels of fretted parts.
//!
//! A tab staff has one line per string, `tab.line-spacing` apart, string 1 at
//! the top. Notes are fret numbers on their string's line; with rhythms, stems
//! stand clear of the staff (or start at the fret numbers), and beams are
//! horizontal at the stems' outer ends. Notes with slash noteheads are rhythmic
//! slashes on the middle of the staff, with their stems joined to them. Every choice follows the `tab` style
//! group.

use super::techniques::Extent;
use super::{beam_tweak, draw_curve, places, flag_glyph, rest_glyph, staff_half_height, stem_rest, time_sig_width, Engraver, SystemPlan};
use crate::ast::Technique;
use crate::instruments::Notehead;
use crate::model::{Dir, EvKind, Event, Head};
use crate::render::{text_width, Canvas, Drawn};
use crate::pitch::Frac;
use crate::rules::FieldValue;
use crate::style::Style;
use crate::tweak::{self, Obj, Tweak};
use crate::glyphs::glyph;

/// How a fret number is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Plain,
    Hidden,
    Parens,
    Brackets,
}

/// One fret number as laid out: line y, width with any brackets, width of the
/// label alone, label.
pub(super) struct Fret {
    pub y: f64,
    pub w: f64,
    text_w: f64,
    label: String,
    /// Its string and fret, for show rules to select it by.
    fields: Vec<(&'static str, FieldValue)>,
    shown: Shown,
}

pub(super) fn roman(n: u8) -> String {
    const R: [(u8, &str); 6] = [(40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];
    let mut n = n;
    let mut s = String::new();
    for (v, t) in R {
        while n >= v {
            s.push_str(t);
            n -= v;
        }
    }
    s
}

/// The fields of a fret number: its string and fret (a dead note has none).
fn fret_fields(h: &Head) -> Vec<(&'static str, FieldValue)> {
    let string = h.fret.map(|f| f.string).or(h.string).map(|s| ("string", FieldValue::Int(s as i64)));
    let fret = h.fret.filter(|_| !h.dead).map(|f| ("fret", FieldValue::Int(f.fret as i64)));
    string.into_iter().chain(fret).collect()
}

/// The outline round the fret numbers of a long note.
struct Enclosure {
    cx: f64,
    cy: f64,
    /// Half its width and height.
    rx: f64,
    ry: f64,
    /// The radii of its corners: `rx` and `ry` make an ellipse.
    corner: (f64, f64),
}

impl Enclosure {
    /// Where the outline is above (stem up) or below its middle, at `x`.
    fn y_at(&self, x: f64, dir: Dir) -> f64 {
        let (crx, cry) = self.corner;
        // How far into the corner `x` is, from 0 to 1.
        let u = (((x - self.cx).abs() - (self.rx - crx)) / crx.max(1e-6)).clamp(0.0, 1.0);
        let h = self.ry - cry * (1.0 - (1.0 - u * u).sqrt());
        self.cy + if dir == Dir::Up { -h } else { h }
    }
}

impl<'a> Engraver<'a> {
    fn tab_spacing(&self, si: usize) -> f64 {
        self.s.staves[si].tab.as_ref().map_or(1.0, |t| t.line_spacing)
    }

    /// y of a head's string line on a tab staff.
    pub(super) fn tab_y(&self, si: usize, h: &Head) -> f64 {
        -(h.pos as f64) / 2.0 * self.tab_spacing(si)
    }

    /// The stem direction of an event: `tab.stem-direction`, unless it
    /// shares its bar with another voice, when each voice's stems go its own way.
    pub(super) fn tab_dir(&self, si: usize, vi: usize, ei: usize) -> Dir {
        let e = &self.s.staves[si].voices[vi].events[ei];
        let sh = &self.shapes[si][vi][ei];
        // A beamed group goes one way, even if only some of it is shared.
        let beam = sh.beam.map(|g| &self.beams[si][vi][g].events[..]).unwrap_or(&[]);
        match e.stem.or_else(|| beam.iter().find_map(|&i| self.s.staves[si].voices[vi].events[i].stem)) {
            Some(d) => d,
            None if sh.shared || beam.iter().any(|&i| self.shapes[si][vi][i].shared) => {
                if self.upper(si, vi, e.measure) { Dir::Up } else { Dir::Down }
            }
            // (`notes.stem` is for staves with noteheads.)
            None => e.look.stem.as_deref().and_then(Dir::named).or_else(|| Dir::named(&self.st.tab.stem_direction)).unwrap_or(Dir::Up),
        }
    }

    /// The size of an event's fret numbers: cues are smaller.
    pub(super) fn fret_size(&self, e: &Event) -> f64 {
        self.st.tab.fret_size * Self::k(e)
    }

    /// Whether event `ei` is a rhythmic slash rather than fret numbers.
    pub(super) fn tab_slash(&self, e: &Event) -> bool {
        e.is_rhythmic_slash(&self.st.noteheads.shape)
    }

    /// Whether rhythmic slash `ei` continues a tie from the slash before.
    fn slash_tied_in(&self, si: usize, vi: usize, ei: usize) -> bool {
        let events = &self.s.staves[si].voices[vi].events;
        let Some(prev) = ei.checked_sub(1).map(|i| &events[i]) else { return false };
        let same = |p: &Head| events[ei].heads.iter().any(|h| h.pitch.semitones() == p.pitch.semitones());
        self.tab_slash(prev) && self.tab_slash(&events[ei]) && prev.heads.iter().any(|p| p.tie && same(p))
    }

    /// The glyph of a rhythmic slash.
    fn tab_slash_glyph(e: &Event) -> &'static str {
        super::head_glyph(e.log, Notehead::Slash)
    }

    /// How wide it is drawn.
    fn tab_slash_width(e: &Event) -> f64 {
        glyph(Self::tab_slash_glyph(e)).width() * Self::k(e)
    }

    /// The label of a fret number: the fret, `X` for a dead note, `?` when no
    /// string can play the note. Harmonics add the touched fret: `<12>`, `5(17)`.
    fn fret_label_in(&self, h: &Head) -> String {
        let f = Self::fret_label(h);
        let around = |how: &str, f: &str| match how {
            "angle-brackets" => format!("<{f}>"),
            "parentheses" => format!("({f})"),
            _ => f.to_string(),
        };
        if h.dead {
            return f;
        }
        if let (Some(m), Some(at)) = (&h.harm, h.fret) {
            let places = |from: u32| m.touch.iter().map(|&t| (from + t as u32).to_string()).collect::<Vec<_>>().join("+");
            // The hand is at the first place of a natural harmonic, and at
            // the stopped note of another.
            return match (m.natural, self.st.tab.artificial_harmonics.as_str()) {
                _ if m.touch.is_empty() => f,
                (true, _) => around(&self.st.tab.natural_harmonics, &places((at.fret as u32).saturating_sub(m.touch[0] as u32))),
                (false, "hide") => f,
                (false, how) => format!("{f}{}", around(how, &places(at.fret as u32))),
            };
        }
        f
    }

    fn fret_label(h: &Head) -> String {
        if h.dead {
            "X".into()
        } else {
            h.fret.map(|f| f.fret.to_string()).unwrap_or_else(|| "?".into())
        }
    }

    /// Whether head `hi` of event `ei` continues a tie from the event before.
    fn tied_in(&self, si: usize, vi: usize, ei: usize, h: &Head) -> bool {
        let v = &self.s.staves[si].voices[vi];
        let Some(prev) = ei.checked_sub(1).map(|i| &v.events[i]) else { return false };
        prev.kind == EvKind::Note && !self.tab_slash(prev) && prev.heads.iter().any(|p| p.tie && p.pitch.semitones() == h.pitch.semitones())
    }

    /// Whether something starts at event `ei` that needs its fret number to be
    /// seen: a slide, a bend, an open tie or a slur.
    fn attached(&self, si: usize, vi: usize, ei: usize) -> bool {
        let v = &self.s.staves[si].voices[vi];
        v.events[ei].techniques.iter().any(|t| !matches!(t.0, Technique::Harmonic(_))) || v.slurs.iter().any(|s| s.0 == ei)
    }

    fn fret_shown(&self, si: usize, vi: usize, ei: usize, h: &Head) -> Shown {
        let v = &self.s.staves[si].voices[vi];
        // A bent string stays at its fret: the arrow shows the note. Let back
        // down, the fret is shown again in parentheses.
        if h.bent > 0 && !Self::prebent(&v.events[ei]) {
            return Shown::Hidden;
        }
        let bend = |e: &Event| e.kind == EvKind::Note && e.techniques.iter().any(|t| matches!(t.0, Technique::Bend { .. }));
        if ei > 0 && bend(&v.events[ei - 1]) && v.events[ei - 1].heads.iter().any(|p| p.bent > 0 && p.fret == h.fret) {
            return Shown::Parens;
        }
        if !self.tied_in(si, vi, ei, h) {
            return Shown::Plain;
        }
        let st = &self.s.staves[si];
        let e = &st.voices[vi].events[ei];
        let bar_start = st.bars.get(e.bar).is_some_and(|b| b.start == e.time);
        match self.st.tab.ties.as_str() {
            "show" => Shown::Plain,
            "parentheses-with-ties" | "parentheses" => Shown::Parens,
            "brackets" | "brackets-grouped" if self.attached(si, vi, ei) => Shown::Brackets,
            "hide" if self.attached(si, vi, ei) => Shown::Parens,
            "hide-except-bar-start" if bar_start || self.attached(si, vi, ei) => Shown::Parens,
            _ => Shown::Hidden,
        }
    }

    fn fret_text(f: &str, shown: Shown) -> String {
        match shown {
            Shown::Parens => format!("({f})"),
            _ => f.to_string(),
        }
    }

    /// What stands on the staff for a note: its fret numbers, or one slash on
    /// the middle.
    pub(super) fn frets_of(&self, si: usize, vi: usize, ei: usize) -> Vec<Fret> {
        let e = &self.s.staves[si].voices[vi].events[ei];
        let size = self.fret_size(e);
        if self.tab_slash(e) {
            return vec![Fret { y: 0.0, w: Self::tab_slash_width(e), text_w: 0.0, label: String::new(), fields: vec![], shown: Shown::Hidden }];
        }
        let mut frets: Vec<Fret> = e
            .heads
            .iter()
            .map(|h| {
                let shown = self.fret_shown(si, vi, ei, h);
                let label = Self::fret_text(&self.fret_label_in(h), shown);
                let text_w = text_width(&label, size, false);
                // The hooks of a bracket end where the number begins.
                let w = if shown == Shown::Brackets { text_w + 2.0 * self.st.tab.bracket_hook.max(self.st.tab.bracket_thickness) } else { text_w };
                Fret { y: self.tab_y(si, h), w, text_w, label, fields: fret_fields(h), shown }
            })
            .collect();
        // Numbers in one bracket share its width.
        for group in self.tie_brackets(si, &frets) {
            let w = group.iter().map(|&i| frets[i].w).fold(0.0, f64::max);
            for i in group {
                frets[i].w = w;
            }
        }
        frets
    }

    /// The fret numbers in each pair of square brackets, from the top: one
    /// each, or with `brackets-grouped` those on neighbouring strings together.
    fn tie_brackets(&self, si: usize, frets: &[Fret]) -> Vec<Vec<usize>> {
        let mut order: Vec<usize> = (0..frets.len()).filter(|&i| frets[i].shown == Shown::Brackets).collect();
        order.sort_by(|&a, &b| frets[a].y.total_cmp(&frets[b].y));
        let grouped = self.st.tab.ties == "brackets-grouped";
        let reach = self.tab_spacing(si) * 1.01;
        let mut groups: Vec<Vec<usize>> = vec![];
        for i in order {
            match groups.last_mut() {
                Some(g) if grouped && frets[i].y - frets[g[g.len() - 1]].y <= reach => g.push(i),
                _ => groups.push(vec![i]),
            }
        }
        groups
    }

    /// Square brackets round tied fret numbers centred at `cx`.
    fn draw_tab_brackets(&self, c: &mut Canvas, si: usize, cx: f64, frets: &[Fret], size: f64) {
        let ts = &self.st.tab;
        let (t, hook) = (ts.bracket_thickness, ts.bracket_hook.max(ts.bracket_thickness));
        for g in self.tie_brackets(si, frets) {
            let (first, last) = (&frets[g[0]], &frets[g[g.len() - 1]]);
            let (top, bottom) = (first.y - size * 0.46, last.y + size * 0.46);
            let half = first.w / 2.0;
            for (edge, hooks) in [(cx - half, cx - half), (cx + half - t, cx + half - hook)] {
                c.rect(edge, top, t, bottom - top);
                c.rect(hooks, top, hook, t);
                c.rect(hooks, bottom - t, hook, t);
            }
        }
    }

    /// How far the enclosure of a long note reaches beyond its numbers.
    pub(super) fn tab_enclosure_room(&self, e: &Event) -> f64 {
        let ts = &self.st.tab;
        match ts.enclosures.as_str() {
            _ if e.log > 2 => 0.0,
            "none" => 0.0,
            "ellipse" => {
                let round = e.heads.len() == 1 && ts.single_enclosure == "circle";
                0.25 + ts.ellipse_padding + if round { 0.25 * self.fret_size(e) } else { 0.0 }
            }
            _ => 0.15 + ts.rectangle_padding_x,
        }
    }

    /// Draw the fingers of a voice on a tab staff without notation, outside
    /// its stems, beams, slurs and techniques.
    fn draw_tab_fingering(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, x: Extent) {
        let st = &self.s.staves[si];
        for (ei, e) in st.voices[vi].events.iter().enumerate() {
            let sh = &self.shapes[si][vi][ei];
            if sh.hidden || e.measure < x.m_first || e.measure > x.m_last || e.heads.iter().all(|h| h.fingers.is_empty()) {
                continue;
            }
            let cx = self.ex(plan, si, vi, ei) + sh.head_w / 2.0;
            let w = self.frets_of(si, vi, ei).iter().filter(|f| f.shown != Shown::Hidden || self.tab_slash(e)).map(|f| f.w).fold(0.0, f64::max);
            let left = cx - w / 2.0 - self.tab_enclosure_room(e);
            let lower = sh.shared && self.tab_dir(si, vi, ei) == Dir::Down;
            c.linked((si, vi, ei), Drawn::Event, |c| c.tweaked(Self::event_tweak(e).as_ref(), None, |c| self.draw_tab_fingers(c, si, e, cx, left, staff_half_height(st), lower)));
        }
    }

    /// Room for the grace notes before an event.
    pub(super) fn tab_grace_width(&self, e: &Event) -> f64 {
        if e.graces.is_empty() {
            return 0.0;
        }
        let ts = &self.st.tab;
        let w: f64 = e.graces.iter().map(|g| g.heads.iter().map(|h| text_width(&Self::fret_label(h), self.fret_size(e) * ts.grace_scale, false)).fold(0.0, f64::max) + 0.35).sum();
        w + 0.3
    }

    // ── shapes ──────────────────────────────────────────────────────────
    pub(super) fn tab_shapes(&mut self, si: usize) {
        let st = &self.s.staves[si];
        let tab = st.tab.as_ref().unwrap();
        let ts = &self.st.tab;
        for vi in 0..st.voices.len() {
            let dirs: Vec<Dir> = self.beams[si][vi].iter().map(|g| self.tab_dir(si, vi, g.events[0])).collect();
            for (g, d) in self.beams[si][vi].iter_mut().zip(dirs) {
                g.dir = d;
            }
            let rooms: Vec<(f64, f64)> = st.voices[vi].events.iter().map(|e| self.technique_room(e)).collect();
            let grace_widths: Vec<f64> = st.voices[vi].events.iter().map(|e| self.tab_grace_width(e)).collect();
            let finger_widths: Vec<f64> = st.voices[vi].events.iter().map(|e| self.tab_finger_width(e)).collect();
            for ei in 0..st.voices[vi].events.len() {
                let e = &st.voices[vi].events[ei];
                let frets = if e.kind == EvKind::Note { self.frets_of(si, vi, ei) } else { vec![] };
                let slash = self.tab_slash(e).then(|| Self::tab_slash_width(e));
                let dir = self.tab_dir(si, vi, ei);
                let sh = &mut self.shapes[si][vi][ei];
                sh.x_off = 0.0;
                match e.kind {
                    EvKind::Note => {
                        let w = slash.unwrap_or_else(|| frets.iter().map(|f| f.w).fold(0.0, f64::max));
                        let half_head = sh.head_w / 2.0;
                        let mut left = (w / 2.0 - half_head).max(0.0) + 0.1;
                        left += grace_widths[ei];
                        left += finger_widths[ei];
                        let mut right = half_head + w / 2.0 + 0.1;
                        if e.dots > 0 && tab.rhythms {
                            if ts.dots == "next-to-notes" || slash.is_some() {
                                right += 0.3 + 0.5 * e.dots as f64;
                            } else {
                                right = right.max(half_head + 0.5 + 0.5 * e.dots as f64);
                            }
                        }
                        if tab.rhythms && e.log >= 4 && sh.beam.is_none() && dir == Dir::Up {
                            right = right.max(half_head + 1.1);
                        }
                        let (tl, tr) = rooms[ei];
                        sh.left = left + tl;
                        sh.right = right + tr;
                        sh.stem = Some(dir);
                        sh.acc_dx = vec![None; e.heads.len()];
                    }
                    EvKind::Rest if !tab.rhythms => {
                        sh.left = 0.0;
                        sh.right = 0.0;
                    }
                    // Clear of the strings when another voice, or a cue, has them.
                    EvKind::MeasureRest if sh.shared => {
                        let out = 2 * (staff_half_height(st) + 1.0).ceil() as i32;
                        sh.rest_pos = if dir == Dir::Up { out } else { -out };
                    }
                    _ => {}
                }
            }
        }
    }

    // ── drawing ─────────────────────────────────────────────────────────
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_tab_staff(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize, x0: f64, x_end: f64, is_top: bool, is_bottom: bool, system_symbols: [bool; 3]) {
        let s = self.s;
        let st = &s.staves[si];
        let tab = st.tab.as_ref().unwrap();
        let ts = &self.st.tab;
        let sp = tab.line_spacing;
        let half = staff_half_height(st);
        for (a, b) in self.line_runs(plan, si, x0, x_end) {
            for i in 0..tab.strings {
                let y = -half + i as f64 * sp;
                c.line(a, y, b, y, self.st.staves.line_thickness);
            }
        }
        // TAB clef, sized to the staff.
        let pf = self.prefix(plan.units.start, plan.first);
        let t0 = s.measures[m_first].start;
        if ts.clef && tab.strings > 1 {
            let (name, k, y) = self.tab_clef(tab.strings, half);
            if places::there(st, t0) {
                c.linked((si, 0, 0), Drawn::Clef(t0), |c| c.tweaked(tweak::at(&st.tweaks, t0, Obj::Clef), Some((x0 + pf.clef_x, y)), |c| c.glyph_scaled(name, x0 + pf.clef_x, y, k, k)));
            }
            // Where the staff starts partway through the system.
            let end = s.measures[m_last].start + s.measures[m_last].len;
            for (t, clef) in st.clefs.iter().filter(|x| x.0 > t0 && x.0 < end) {
                let x = self.clef_change_x(plan, si, *t, s.measure_at(*t), *clef);
                let small = clef.change_scale();
                c.linked((si, 0, 0), Drawn::Clef(*t), |c| c.tweaked(tweak::at(&st.tweaks, *t, Obj::Clef), Some((x, y * small)), |c| c.glyph_scaled(name, x, y * small, k * small, k * small)));
            }
        }
        // Time signatures only when tab stands alone.
        if tab.alone {
            let m0 = &s.measures[m_first];
            let b0 = &st.bars[st.bar_at(m0.start)];
            if places::there(st, t0) && (plan.first || (b0.show_time && b0.start == m0.start)) {
                let tw = self.max_time_width(m0.start);
                let w = time_sig_width(&b0.time);
                c.linked((si, 0, 0), Drawn::Time(b0.start), |c| c.tweaked(tweak::at(&st.tweaks, b0.start, Obj::Time), None, |c| self.draw_time(c, x0 + pf.time_x + (tw - w) / 2.0, &b0.time)));
            }
            for ui in plan.units.clone().skip(1) {
                let u = &self.units[ui];
                let m = &s.measures[u.first];
                let b = &st.bars[st.bar_at(m.start)];
                if b.show_time && b.start == m.start && places::there(st, m.start) {
                    let mut cx = plan.unit_x[ui - plan.units.start] - u.change_width + 0.5 + self.clef_after_width(m.start);
                    if self.shows_keys(u.first) {
                        let maxk = s.staves.iter().map(|o| o.key_at(m.start).fifths().abs()).max().unwrap_or(0);
                        cx += maxk as f64 * 1.1 + 0.6;
                    }
                    let w = time_sig_width(&b.time);
                    c.linked((si, 0, 0), Drawn::Time(b.start), |c| c.tweaked(tweak::at(&st.tweaks, b.start, Obj::Time), None, |c| self.draw_time(c, cx + (self.max_time_width(m.start) - w) / 2.0, &b.time)));
                }
            }
        }
        if self.row_lead(si, m_first, m_last) == si {
            self.draw_bar_numbers(c, plan, si, m_first, x0, is_top);
        }

        let ext = Extent { m_first, m_last, x0, x_end };
        for (vi, v) in st.voices.iter().enumerate() {
            let mut stems: Vec<Option<(f64, f64, f64)>> = vec![None; v.events.len()];
            for (ei, e) in v.events.iter().enumerate() {
                if e.measure < m_first || e.measure > m_last {
                    continue;
                }
                // What `draw_event` draws, it adjusts.
                let own = if tab.alone && !matches!(e.kind, EvKind::Note | EvKind::Rest) { None } else { Self::event_tweak(e) };
                stems[ei] = c.tweaked(own.as_ref(), None, |c| self.draw_tab_event(c, plan, si, vi, ei));
            }
            if tab.rhythms {
                self.draw_tab_beams(c, si, vi, &stems);
            }
            self.draw_tab_ties(c, plan, si, vi, m_first, m_last, x_end);
            self.draw_tab_slurs(c, plan, si, vi, ext);
            self.draw_tab_techniques(c, plan, si, vi, ext);
            if tab.rhythms {
                self.draw_tab_tuplets(c, si, vi, ext, &stems, plan);
            }
            self.draw_tab_articulations(c, plan, si, vi, ext, true);
        }
        // Fingers go outside the marks of the note and the stems of every
        // voice, and inside fermatas and ornaments.
        for vi in 0..st.voices.len() {
            if tab.alone {
                self.draw_tab_fingering(c, plan, si, vi, ext);
            }
            self.draw_tab_articulations(c, plan, si, vi, ext, false);
        }
        if !tab.alone {
            self.draw_linked_tab_lines(c, plan, si, ext);
        }
        self.draw_fret_labels(c, plan, si, m_first, m_last, x0);
        if tab.alone {
            self.draw_annotations(c, plan, si, m_first, m_last, x0, x_end, is_top, is_bottom, system_symbols);
        } else if is_bottom {
            self.draw_system_text_below(c, plan, m_first, m_last, x0, staff_half_height(st).max(1.0));
        }
    }

    /// Stem geometry for a tab event: (x, inner y, outer y). `enclosure` is
    /// the one drawn round its fret numbers, which keeps the stem outside.
    fn tab_stem(&self, si: usize, e: &Event, cx: f64, frets: &[Fret], dir: Dir, enclosure: Option<&Enclosure>) -> (f64, f64, f64) {
        let ts = &self.st.tab;
        let k = Self::k(e);
        let half = staff_half_height(&self.s.staves[si]);
        let num_half = self.fret_size(e) * 0.38;
        let (top_note, bottom_note) = frets.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, f| (a.0.min(f.y), a.1.max(f.y)));
        let sign = if dir == Dir::Up { -1.0 } else { 1.0 };
        let edge = sign * half;
        // At the edge of the enclosed numbers, not of the enclosure: right
        // for a stem up, left for a stem down, as on noteheads.
        let mut x = cx;
        if enclosure.is_some() && ts.stem_enclosure_align == "edge" {
            let w = frets.iter().filter(|f| f.shown != Shown::Hidden).map(|f| f.w).fold(0.0, f64::max);
            x -= sign * (w - self.st.notes.stem_thickness) / 2.0;
        }
        let visible = frets.iter().any(|f| f.shown != Shown::Hidden);
        let to_note = |n: f64| match enclosure {
            Some(en) => en.y_at(x, dir),
            None => n + sign * (num_half + ts.stem_fret_gap),
        };
        let inner = match ts.stem_end.as_str() {
            "outermost-note" if visible => to_note(if dir == Dir::Up { top_note } else { bottom_note }),
            "innermost-note" if visible => to_note(if dir == Dir::Up { bottom_note } else { top_note }),
            _ => {
                let clear = edge + sign * ts.stem_staff_gap;
                // An enclosure can reach out of the staff.
                match enclosure.map(|en| en.y_at(x, dir)) {
                    Some(y) if dir == Dir::Up => clear.min(y),
                    Some(y) => clear.max(y),
                    None => clear,
                }
            }
        };
        let own = e.tweak(Obj::Stem);
        let length = own.and_then(|t| t.number("length")).unwrap_or(ts.stem_length * k) * own.map_or(1.0, |t| t.scale.1.abs());
        let outer = edge + sign * length;
        let outer = if dir == Dir::Up { outer.min(inner - k) } else { outer.max(inner + k) };
        (x, inner, outer)
    }

    /// Draw one event of a tab staff; returns its stem (x, inner, outer) when
    /// it has one, for beams.
    fn draw_tab_event(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, ei: usize) -> Option<(f64, f64, f64)> {
        let st = &self.s.staves[si];
        let tab = st.tab.as_ref().unwrap();
        let ts = &self.st.tab;
        let e = &st.voices[vi].events[ei];
        let sh = &self.shapes[si][vi][ei];
        let x = self.ex(plan, si, vi, ei);
        let cx = x + sh.head_w / 2.0;
        let half = staff_half_height(st);
        let dir = self.tab_dir(si, vi, ei);
        let k = Self::k(e);
        match e.kind {
            _ if sh.hidden => return None,
            EvKind::Skip => return None,
            EvKind::Rest => {
                if tab.rhythms {
                    let g = rest_glyph(e.log);
                    let y = if dir == Dir::Up { -half - ts.stem_staff_gap - ts.stem_length * 0.5 } else { half + ts.stem_staff_gap + ts.stem_length * 0.5 };
                    c.glyph(g, x, y);
                    let dx = x + glyph(g).width() + 0.35;
                    c.tweaked(e.tweak(Obj::Dots), Some((dx, y - 0.5)), |c| {
                        for d in 0..e.dots {
                            c.glyph("augmentationDot", dx + d as f64 * 0.5, y - 0.5);
                        }
                    });
                }
                return None;
            }
            EvKind::MeasureRest => {
                if tab.alone && tab.rhythms {
                    self.draw_event(c, plan, si, vi, ei, e, None);
                }
                return None;
            }
            EvKind::BarRepeat { .. } => {
                self.draw_event(c, plan, si, vi, ei, e, None);
                return None;
            }
            EvKind::Slash => {
                // Articulations are drawn on the notation staff only.
                if tab.alone {
                    self.draw_event(c, plan, si, vi, ei, e, None);
                } else {
                    c.glyph(super::SLASH_GLYPH, x, 0.0);
                }
                return None;
            }
            EvKind::Note => {}
        }
        if self.tab_slash(e) {
            let stem = self.draw_tab_slash(c, si, vi, ei, cx);
            self.draw_tab_graces(c, si, vi, ei, cx - Self::tab_slash_width(e) / 2.0);
            return stem;
        }
        let size = self.fret_size(e);
        let frets = self.frets_of(si, vi, ei);
        let visible: Vec<&Fret> = frets.iter().filter(|f| f.shown != Shown::Hidden).collect();
        // Enclosures round notes longer than a quarter.
        let mut enclosure = None;
        if e.log <= 2 && ts.enclosures != "none" && !visible.is_empty() {
            let w = visible.iter().map(|f| f.w).fold(0.0, f64::max);
            let top = visible.iter().map(|f| f.y).fold(f64::INFINITY, f64::min) - size * 0.42;
            let bot = visible.iter().map(|f| f.y).fold(f64::NEG_INFINITY, f64::max) + size * 0.42;
            let t = ts.enclosure_thickness;
            if ts.enclosures == "ellipse" {
                let mut rx = w / 2.0 + 0.25 + ts.ellipse_padding;
                let mut ry = (bot - top) / 2.0 + 0.1 + ts.ellipse_padding;
                if visible.len() == 1 && ts.single_enclosure == "circle" {
                    rx = rx.max(ry);
                    ry = rx;
                }
                let cy = (top + bot) / 2.0;
                c.erase(cx - rx, cy - ry, 2.0 * rx, 2.0 * ry);
                c.stroke_ellipse(cx, cy, rx, ry, t);
                enclosure = Some(Enclosure { cx, cy, rx, ry, corner: (rx, ry) });
            } else {
                let px = 0.15 + ts.rectangle_padding_x;
                let py = 0.05 + ts.rectangle_padding_y;
                let (x0, y0, w0, h0) = (cx - w / 2.0 - px, top - py, w + 2.0 * px, bot - top + 2.0 * py);
                c.erase(x0, y0, w0, h0);
                let r = (w0 / 2.0).min(0.8);
                c.stroke_round_rect(x0, y0, w0, h0, r, t);
                enclosure = Some(Enclosure { cx, cy: y0 + h0 / 2.0, rx: w0 / 2.0, ry: h0 / 2.0, corner: (r, r) });
            }
        }
        // Stem first, so the erased backgrounds of the fret numbers cut it.
        let mut stem = None;
        if tab.rhythms && e.log >= 2 {
            let (sx, inner, outer) = self.tab_stem(si, e, cx, &frets, dir, enclosure.as_ref());
            if sh.beam.is_none() {
                self.draw_tab_stem(c, e, dir, (sx, inner, outer));
            }
            stem = Some((sx, inner, outer));
            // Rhythm dots.
            if e.dots > 0 && ts.dots != "next-to-notes" {
                let ds = self.st.notes.dot_scale * k;
                let y = if dir == Dir::Up { inner - 0.35 } else { inner + 0.35 };
                c.tweaked(e.tweak(Obj::Dots), Some((sx + 0.35, y)), |c| {
                    for d in 0..e.dots {
                        c.glyph_scaled("augmentationDot", sx + 0.35 + d as f64 * 0.5 * ds, y, ds, ds);
                    }
                });
            }
        }
        // Fret numbers.
        for f in &visible {
            if ts.erase_background && enclosure.is_none() {
                c.erase(cx - f.text_w / 2.0 - 0.1, f.y - size * 0.4, f.text_w + 0.2, size * 0.8);
            }
            c.with_fields(&f.fields, |c| c.text_in(e.scope, cx, f.y + size * 0.36, f.label.clone(), size, "middle", "normal", "tab"));
            if tab.rhythms && e.dots > 0 && ts.dots == "next-to-notes" {
                let ds = self.st.notes.dot_scale * k;
                let right = enclosure.as_ref().map_or(cx + f.w / 2.0, |en| cx + en.rx);
                let dy = f.y - self.tab_spacing(si) / 2.0;
                c.tweaked(e.tweak(Obj::Dots), Some((right + 0.25, dy)), |c| {
                    for d in 0..e.dots {
                        c.glyph_scaled("augmentationDot", right + 0.25 + d as f64 * 0.5 * ds, dy, ds, ds);
                    }
                });
            }
        }
        self.draw_tab_brackets(c, si, cx, &frets, size);
        self.draw_tab_graces(c, si, vi, ei, cx - visible.iter().map(|f| f.w).fold(0.0, f64::max) / 2.0);
        stem
    }

    /// An unbeamed stem with its flag.
    fn draw_tab_stem(&self, c: &mut Canvas, e: &Event, dir: Dir, (x, inner, outer): (f64, f64, f64)) {
        let t = self.st.notes.stem_thickness;
        c.tweaked(stem_rest(e).as_ref(), Some((x, inner)), |c| {
            c.line(x, inner, x, outer, self.stem_width(e));
            if let Some(fg) = flag_glyph(e.log, dir == Dir::Up) {
                let k = Self::k(e);
                c.tweaked(e.tweak(Obj::Flag), Some((x - t / 2.0, outer)), |c| c.glyph_scaled(fg, x - t / 2.0, outer, k, k));
            }
        });
    }

    /// Draw a rhythmic slash centred at `cx` on the middle of the staff, with
    /// its dots; returns its stem (x, inner, outer) when it has one. The stem
    /// always joins the slash, whatever `tab.stem-end` says of fret numbers.
    fn draw_tab_slash(&self, c: &mut Canvas, si: usize, vi: usize, ei: usize, cx: f64) -> Option<(f64, f64, f64)> {
        let st = &self.s.staves[si];
        let tab = st.tab.as_ref().unwrap();
        let ts = &self.st.tab;
        let e = &st.voices[vi].events[ei];
        let dir = self.tab_dir(si, vi, ei);
        let k = Self::k(e);
        let name = Self::tab_slash_glyph(e);
        let g = glyph(name);
        let half_w = g.width() * k / 2.0;
        if !tab.rhythms {
            // With no ties to join them, tied slashes would read as strums.
            if !self.slash_tied_in(si, vi, ei) {
                c.glyph_scaled(name, cx - half_w, 0.0, k, k);
            }
            return None;
        }
        c.glyph_scaled(name, cx - half_w, 0.0, k, k);
        // Dots go in the space at (or just above) the middle of the staff.
        let ds = self.st.notes.dot_scale * k;
        let dot_y = if tab.strings % 2 == 0 { 0.0 } else { -tab.line_spacing / 2.0 };
        c.tweaked(e.tweak(Obj::Dots), Some((cx + half_w + 0.25, dot_y)), |c| {
            for d in 0..e.dots {
                c.glyph_scaled("augmentationDot", cx + half_w + 0.25 + d as f64 * 0.5 * ds, dot_y, ds, ds);
            }
        });
        if e.log < 2 {
            return None;
        }
        let sign = if dir == Dir::Up { -1.0 } else { 1.0 };
        // Where the stem meets the slash: the font's anchor at its upper right
        // (stem up) or lower left corner, or the stroke above its centre.
        let left = cx - half_w;
        let t = self.st.notes.stem_thickness;
        let (x, join) = if ts.slash_stem_align == "centered" {
            // A black slash is one stroke through its centre; the upper stroke
            // of a hollow one passes about halfway up.
            (cx, if e.log == 2 { sign * g.bbox[3] * k / 2.0 } else { 0.0 })
        } else if dir == Dir::Up {
            let (ax, ay) = g.anchor("stemUpSE").unwrap_or((g.width(), g.top()));
            (left + ax * k - t / 2.0, ay * k)
        } else {
            let (ax, ay) = g.anchor("stemDownNW").unwrap_or((0.0, g.bottom()));
            (left + ax * k + t / 2.0, ay * k)
        };
        let inner = join + sign * ts.slash_stem_gap;
        let outer = sign * (staff_half_height(st) + ts.stem_length * k).max(sign * inner + k);
        if self.shapes[si][vi][ei].beam.is_none() {
            self.draw_tab_stem(c, e, dir, (x, inner, outer));
        }
        Some((x, inner, outer))
    }

    /// Grace notes: small fret numbers to the left of the main note, whose
    /// left side is at `left`.
    fn draw_tab_graces(&self, c: &mut Canvas, si: usize, vi: usize, ei: usize, left: f64) {
        let st = &self.s.staves[si];
        let tab = st.tab.as_ref().unwrap();
        let ts = &self.st.tab;
        let e = &st.voices[vi].events[ei];
        let size = self.fret_size(e);
        let half = staff_half_height(st);
        let dir = self.tab_dir(si, vi, ei);
        let k = Self::k(e);
        if !e.graces.is_empty() {
            let left = left - self.tab_finger_width(e);
            let gs = ts.grace_scale;
            let gsize = size * gs;
            let mut gx = left - 0.3;
            for g in e.graces.iter().rev() {
                let gsize = gsize * tweak::size(&g.tweak);
                let gs = gs * tweak::size(&g.tweak);
                let mark = c.mark();
                let labels: Vec<(f64, String, _)> = g.heads.iter().map(|h| (self.tab_y(si, h), Self::fret_label(h), fret_fields(h))).collect();
                let w = labels.iter().map(|(_, l, _)| text_width(l, gsize, false)).fold(0.0, f64::max);
                let gcx = gx - w / 2.0;
                if tab.rhythms && ts.grace_stems {
                    let sign = if dir == Dir::Up { -1.0 } else { 1.0 };
                    let inner = sign * (half + ts.stem_staff_gap);
                    let outer = inner + sign * ts.stem_length * 0.7 * k;
                    let t = self.st.notes.stem_thickness * 0.8;
                    c.line(gcx, inner, gcx, outer, t);
                    if let Some(fg) = flag_glyph(g.log.max(4), dir == Dir::Up) {
                        c.glyph_scaled(fg, gcx - t / 2.0, outer, gs * 0.8 * k, gs * 0.8 * k);
                    }
                    if g.slash {
                        c.line(gcx - 0.5, outer - sign * 1.2, gcx + 0.6, outer - sign * 0.4, t);
                    }
                }
                for (y, l, fields) in &labels {
                    if ts.erase_background {
                        c.erase(gcx - w / 2.0 - 0.08, y - gsize * 0.4, w + 0.16, gsize * 0.8);
                    }
                    c.with_fields(fields, |c| c.text_in(e.scope, gcx, y + gsize * 0.36, l.clone(), gsize, "middle", "normal", "tab"));
                }
                c.adjust(&mark, tweak::rest(&g.tweak).as_ref(), None);
                gx -= w + 0.35;
            }
        }
    }

    /// Horizontal beams at the stems' outer ends.
    fn draw_tab_beams(&self, c: &mut Canvas, si: usize, vi: usize, stems: &[Option<(f64, f64, f64)>]) {
        let v = &self.s.staves[si].voices[vi];
        let bs = &self.st.beams;
        let t = self.st.notes.stem_thickness;
        for g in &self.beams[si][vi] {
            let pts: Vec<(usize, f64, f64)> = g.events.iter().filter_map(|&ei| stems[ei].map(|(x, inner, _)| (ei, x, inner))).collect();
            if pts.len() < 2 {
                continue;
            }
            let up = g.dir == Dir::Up;
            let outer = g.events.iter().filter_map(|&ei| stems[ei].map(|s| s.2)).fold(if up { f64::INFINITY } else { f64::NEG_INFINITY }, |a, b| if up { a.min(b) } else { a.max(b) });
            let own = beam_tweak(v, &g.events);
            // The stems reach a beam that is moved up or down.
            let outer = outer + own.map_or(0.0, |t| t.dy);
            for &(ei, x, inner) in &pts {
                let e = &v.events[ei];
                let note = e.tweak(Obj::Event).map(|t| Tweak { opacity: t.opacity, hide: t.hide, color: t.color.clone(), ..Tweak::default() });
                c.tweaked(note.as_ref(), None, |c| c.tweaked(stem_rest(e).as_ref(), Some((x, inner)), |c| c.line(x, inner, x, outer, self.stem_width(e))));
            }
            let mark = c.mark();
            // A cue's beams are as small as its notes.
            let k = Self::k(&v.events[g.events[0]]);
            let thickness = own.and_then(|t| t.number("thickness")).unwrap_or(bs.thickness * k) * own.map_or(1.0, |t| t.scale.1.abs());
            let count = |ei: usize| v.events[ei].log.saturating_sub(3) as usize;
            let max = pts.iter().map(|p| count(p.0)).max().unwrap_or(1);
            let gap = thickness + bs.spacing * k;
            for level in 0..max {
                let y = if up { outer + level as f64 * gap } else { outer - level as f64 * gap - thickness };
                for i in 0..pts.len() {
                    if count(pts[i].0) <= level {
                        continue;
                    }
                    let next = pts.get(i + 1).filter(|p| count(p.0) > level);
                    let prev_has = i > 0 && count(pts[i - 1].0) > level;
                    let (xa, xb) = match next {
                        Some(n) => (pts[i].1, n.1),
                        None if prev_has => continue,
                        None if i + 1 < pts.len() => (pts[i].1, pts[i].1 + 1.0),
                        None => (pts[i].1 - 1.0, pts[i].1),
                    };
                    c.rect(xa - t / 2.0, y, xb - xa + t, thickness);
                }
            }
            c.adjust(&mark, own.map(|t| Tweak { dy: 0.0, ..t.unscaled() }).as_ref(), None);
        }
    }

    /// Ties between fret numbers, as `tab.ties` asks.
    #[allow(clippy::too_many_arguments)]
    fn draw_tab_ties(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, m_first: usize, m_last: usize, x_end: f64) {
        let ts = &self.st.tab;
        self.draw_tab_slash_ties(c, plan, si, vi, m_first, m_last, x_end);
        if !matches!(ts.ties.as_str(), "show" | "parentheses-with-ties") {
            return;
        }
        let v = &self.s.staves[si].voices[vi];
        for (ei, e) in v.events.iter().enumerate() {
            if e.kind != EvKind::Note || e.measure < m_first || e.measure > m_last {
                continue;
            }
            let Some(next) = v.events.get(ei + 1).filter(|n| n.kind == EvKind::Note) else { continue };
            if self.tab_slash(e) || self.tab_slash(next) {
                continue;
            }
            let size = self.fret_size(e);
            let frets = self.frets_of(si, vi, ei);
            let next_frets = if next.measure <= m_last { self.frets_of(si, vi, ei + 1) } else { vec![] };
            let x = self.ex(plan, si, vi, ei) + self.shapes[si][vi][ei].head_w / 2.0;
            let nx = if next.measure <= m_last { self.ex(plan, si, vi, ei + 1) + self.shapes[si][vi][ei + 1].head_w / 2.0 } else { x_end + 1.0 };
            let tied: Vec<usize> = (0..e.heads.len()).filter(|&hi| e.heads[hi].tie && next.heads.iter().any(|h| h.pitch.semitones() == e.heads[hi].pitch.semitones())).collect();
            let single = ts.chord_ties == "single" && tied.len() > 1;
            for (k, &hi) in tied.iter().enumerate() {
                if single && k > 0 {
                    continue;
                }
                let f = &frets[hi];
                let nw = next.heads.iter().position(|h| h.pitch.semitones() == e.heads[hi].pitch.semitones()).and_then(|i| next_frets.get(i)).map_or(0.0, |f| f.w);
                let x1 = x + f.w / 2.0 + 0.15;
                let x2 = (nx - nw / 2.0 - 0.15).min(x_end - 0.2);
                if x2 <= x1 {
                    continue;
                }
                // Below the number; a single chord tie goes over the top note.
                let own = e.tie_tweak(&e.heads[hi]);
                let own = own.as_deref();
                let (y, bulge) = if own.and_then(Tweak::above).unwrap_or(single) { (f.y - size * 0.45, -0.6) } else { (f.y + size * 0.4, 0.6) };
                if ts.tie_style == "dashed" && own.and_then(|t| t.opt("style")).is_none() {
                    c.linked((si, vi, ei), Drawn::Tie, |c| c.tweaked(own, None, |c| dashed_arc(c, x1, x2, y, bulge, 0.12)));
                } else {
                    let ss = &self.st.slurs;
                    c.linked((si, vi, ei), Drawn::Tie, |c| draw_curve(c, own, x1, y, x2, y, bulge, ss.tie_midpoint_thickness, ss.tie_endpoint_thickness));
                }
            }
        }
    }

    /// Ties between rhythmic slashes. They are part of the rhythm, so they are
    /// drawn whenever the staff shows rhythms, whatever `tab.ties` says of
    /// fret numbers: one tie for each slash, on the side away from the stems.
    #[allow(clippy::too_many_arguments)]
    fn draw_tab_slash_ties(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, m_first: usize, m_last: usize, x_end: f64) {
        let st = &self.s.staves[si];
        if !st.tab.as_ref().is_some_and(|t| t.rhythms) {
            return;
        }
        let v = &st.voices[vi];
        for (ei, pair) in v.events.windows(2).enumerate() {
            let (e, next) = (&pair[0], &pair[1]);
            if e.measure < m_first || e.measure > m_last || !self.slash_tied_in(si, vi, ei + 1) {
                continue;
            }
            let side = |ei: usize, right: bool| {
                let w = Self::tab_slash_width(&v.events[ei]) / 2.0;
                self.ex(plan, si, vi, ei) + self.shapes[si][vi][ei].head_w / 2.0 + if right { w } else { -w }
            };
            let own = e.heads.iter().find(|h| h.tie).and_then(|h| e.tie_tweak(h));
            let own = own.as_deref();
            let above = own.and_then(Tweak::above).unwrap_or(self.tab_dir(si, vi, ei) != Dir::Up);
            let sign = if above { -1.0 } else { 1.0 };
            let x1 = side(ei, true) + 0.1;
            let x2 = if next.measure <= m_last { side(ei + 1, false) - 0.1 } else { x_end - 0.2 };
            if x2 > x1 {
                let ss = &self.st.slurs;
                let y = 0.8 * sign;
                c.linked((si, vi, ei), Drawn::Tie, |c| draw_curve(c, own, x1, y, x2, y, 0.6 * sign, ss.tie_midpoint_thickness, ss.tie_endpoint_thickness));
            }
        }
    }

    /// The tuning and capo labels of a fretted part, above its first staff
    /// and the music already drawn there.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_fret_labels(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize, x0: f64) {
        let s = self.s;
        let st = &s.staves[si];
        let part = &s.parts[st.part];
        if st.place.as_ref().map_or(part.staves.start != si, |p| p.row != 0) {
            return;
        }
        if st.tab.is_none() && st.ossia.is_none() {
            self.draw_tunings(c, plan, si, m_first, m_last, x0);
        }
        let Some(fr) = part.frets_on(st.place.as_ref()) else { return };
        let size = self.st.text.expression_size;
        let top = -staff_half_height(st).max(2.0) - 3.2;
        let in_sys = |t: crate::pitch::Frac| {
            let mi = s.measure_at(t);
            mi >= m_first && mi <= m_last
        };
        let mut labels: Vec<(f64, String, Drawn)> = vec![];
        for (t, label, tuning) in fret_labels(fr, self.st) {
            let x = if t.is_zero() {
                if !plan.first || m_first != 0 {
                    continue;
                }
                x0 + plan.prefix
            } else if in_sys(t) {
                self.x_of(plan, t, s.measure_at(t))
            } else {
                continue;
            };
            labels.push((x, label, if tuning { Drawn::Tuning(t) } else { Drawn::Capo(t) }));
        }
        // Labels at the same place share a line.
        labels.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, String, Drawn)> = vec![];
        for (x, l, what) in labels {
            match merged.last_mut() {
                Some(m) if (m.0 - x).abs() < 0.01 => {
                    m.1.push_str("   ");
                    m.1.push_str(&l);
                }
                _ => merged.push((x, l, what)),
            }
        }
        let x_end = self.unit_end_x(plan, plan.units.end - 1);
        for (x, l, what) in merged {
            let w = text_width(&l, size, false);
            let x = x.min(x_end - w).max(x0);
            let y = top.min(c.top_over(x, x + w) - 0.25 * size - 0.3);
            let scope = match what {
                Drawn::Tuning(t) | Drawn::Capo(t) => self.scope_at(si, t),
                _ => c.scope,
            };
            // A tuning and a capo in one label are adjusted together.
            let own = match what {
                Drawn::Tuning(t) | Drawn::Capo(t) => tweak::at(&st.tweaks, t, Obj::Tuning).or_else(|| tweak::at(&st.tweaks, t, Obj::Capo)),
                _ => None,
            };
            c.linked((si, 0, 0), what, |c| c.tweaked(own, Some((x, y)), |c| c.text_in(scope, x, y, l, size, "start", "normal", "tuning")));
        }
    }
}

impl<'a> Engraver<'a> {
    /// The tunings of a bowed part, above its first staff: the open strings on
    /// a small staff before the music starts (Gould, p. 425), and the strings
    /// that change later.
    fn draw_tunings(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize, x0: f64) {
        let s = self.s;
        let st = &s.staves[si];
        let size = self.st.text.expression_size;
        let top = -staff_half_height(st).max(2.0);
        let x_end = self.unit_end_x(plan, plan.units.end - 1);
        for (t, label) in crate::scordatura::labels(&s.parts[st.part], self.st) {
            let mi = s.measure_at(t);
            if if t.is_zero() { !plan.first || m_first != 0 } else { !(m_first..=m_last).contains(&mi) } {
                continue;
            }
            let own = tweak::at(&st.tweaks, t, Obj::Tuning);
            let scope = self.scope_at(si, t);
            c.linked((si, 0, 0), Drawn::Tuning(t), |c| match label {
                crate::scordatura::Label::Text(l) => {
                    let w = text_width(&l, size, false);
                    let x = if t.is_zero() { x0 + plan.prefix } else { self.x_of(plan, t, mi) }.min(x_end - w).max(x0);
                    let y = (top - 1.2).min(c.top_over(x, x + w) - 0.25 * size - 0.3);
                    c.tweaked(own, Some((x, y)), |c| c.text_in(scope, x, y, l, size, "start", "normal", "tuning"));
                }
                crate::scordatura::Label::Strings { words, open, instrument } => {
                    let k = self.st.scordatura.staff_size.clamp(0.2, 1.0);
                    let (small, w) = self.open_strings(&open, instrument);
                    let small = small.scaled(k);
                    let lead = if words.is_empty() { 0.0 } else { text_width(&words, size, false) + 0.8 };
                    let (high, low) = (small.min_y, small.max_y);
                    let over = c.top_over(x0, x0 + lead + w * k).min(top);
                    let y = over - 1.2 - low;
                    debug_assert!(high <= low);
                    c.tweaked(own, Some((x0, y)), |c| {
                        if !words.is_empty() {
                            c.text_in(scope, x0, y + 0.25 * size, words, size, "start", "normal", "tuning");
                        }
                        c.append(small, x0 + lead, y);
                    });
                }
            });
        }
    }

    /// Open strings as a chord on a staff of their own, with the clef and the
    /// octave the instrument is written in, and the staff's width.
    fn open_strings(&self, open: &[crate::pitch::Pitch], instrument: &str) -> (Canvas, f64) {
        let mut c = Canvas::new();
        let inst = crate::instruments::lookup(instrument).expect("a bowed instrument");
        let info = inst.clefs[0].info();
        let note = glyph("noteheadWhole");
        let line = self.st.staves.ledger_line_thickness;
        // The accidentals of notes less than a sixth apart stand side by side.
        let mut heads: Vec<(i32, i8)> = open.iter().map(|p| p.transpose(inst.transposition.neg())).map(|p| (p.diatonic() - info.middle, p.alter)).collect();
        heads.sort_by_key(|h| -h.0);
        let mut columns: Vec<i32> = vec![];
        let placed: Vec<Option<usize>> = heads
            .iter()
            .map(|&(pos, alter)| {
                (alter != 0).then(|| {
                    let i = columns.iter().position(|low| low - pos >= 5).unwrap_or(columns.len());
                    columns.truncate(columns.len().max(i));
                    if i == columns.len() { columns.push(pos) } else { columns[i] = pos }
                    i
                })
            })
            .collect();
        let acc = |a: i8| super::acc_glyph(a);
        let acc_w = heads.iter().filter(|h| h.1 != 0).map(|h| glyph(acc(h.1)).width()).fold(0.0, f64::max) + 0.15;
        let clef_x = 0.5;
        let x = clef_x + glyph(info.glyph).width() + 1.0 + acc_w * columns.len() as f64;
        // Notes a step apart stand on both sides.
        let mut side = false;
        let mut right = x + note.width();
        for (i, &(pos, alter)) in heads.iter().enumerate() {
            side = i > 0 && heads[i - 1].0 - pos < 2 && !side;
            let hx = if side { x + note.width() } else { x };
            right = right.max(hx + note.width());
            c.glyph("noteheadWhole", hx, super::ypos(pos));
            if let Some(col) = placed[i] {
                c.glyph(acc(alter), x - 0.15 - acc_w * (col + 1) as f64 + 0.15, super::ypos(pos));
            }
            for p in (6..=pos.abs()).step_by(2) {
                let y = super::ypos(if pos > 0 { p } else { -p });
                c.line(hx - 0.4, y, hx + note.width() + 0.4, y, line);
            }
        }
        let end = right + 1.5;
        for l in -2..=2 {
            c.line(0.0, l as f64, end, l as f64, self.st.staves.line_thickness);
        }
        c.glyph(info.glyph, clef_x, super::ypos(info.glyph_pos));
        // The double barline that ends it.
        let t = self.st.barlines.thin_thickness;
        c.line(end - t / 2.0, -2.0, end - t / 2.0, 2.0, t);
        c.line(end - t / 2.0 - 0.45, -2.0, end - t / 2.0 - 0.45, 2.0, t);
        (c, end)
    }
}

/// A dashed arc from (x1, y) to (x2, y) bulging by `bulge`.
fn dashed_arc(c: &mut Canvas, x1: f64, x2: f64, y: f64, bulge: f64, t: f64) {
    let pt = |u: f64| (x1 + (x2 - x1) * u, y + bulge * 4.0 * u * (1.0 - u));
    let n = (((x2 - x1) / 0.35).round() as usize).max(4);
    for i in (0..n).step_by(2) {
        let (a, b) = (pt(i as f64 / n as f64), pt((i + 1) as f64 / n as f64));
        c.line(a.0, a.1, b.0, b.1, t);
    }
}

#[cfg(test)]
mod tests {
    const SLASH: &str = "<use xlink:href=\"#g-noteheadSlashVerticalEnds\"";

    fn engrave(src: &str) -> crate::Output {
        let out = crate::engrave(src, &crate::Options::default()).unwrap();
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        out
    }

    fn svg(src: &str) -> String {
        engrave(src).systems.iter().map(|s| s.svg.clone()).collect()
    }

    /// The stems of the first system: (x, inner y, outer y).
    fn stems(src: &str) -> Vec<(f64, f64, f64)> {
        let t = crate::style::Style::default().notes.stem_thickness;
        let svg = svg(src);
        let lines = svg.split("<line ").skip(1).filter_map(|l| {
            let at = |k: &str| l.split(&format!("{k}=\"")).nth(1)?.split('"').next()?.parse::<f64>().ok();
            Some((at("x1")?, at("y1")?, at("x2")?, at("y2")?, at("stroke-width")?))
        });
        lines.filter(|l| l.0 == l.2 && (l.4 - t).abs() < 1e-6).map(|l| (l.0, l.1, l.3)).collect()
    }

    #[test]
    fn stems_of_two_voices_go_apart() {
        let s = stems("#part(guitar)[ #tab(show: tab) #voices[ e'4 d c b ][ c2 a ] ]");
        assert_eq!((s.iter().filter(|s| s.2 < s.1).count(), s.iter().filter(|s| s.2 > s.1).count()), (4, 2));
        // One voice follows `tab.stem-direction`.
        assert!(stems("#part(guitar)[ #tab(show: tab) e4 g b e ]").iter().all(|s| s.2 < s.1));
    }

    #[test]
    fn stems_join_enclosures_at_the_edge_of_the_number() {
        let x = |set: &str| stems(&format!("#set tab({set}enclosures: ellipse, stem-end: outermost-note)\n#part(guitar)[ #tab(show: tab) g2 r ]"))[0];
        let mid = x("stem-enclosure-align: centered, ");
        let (up, down) = (x(""), x("stem-direction: down, "));
        // Up on the right, down on the left, as far from the middle.
        assert!(up.0 > mid.0 && down.0 < mid.0);
        assert!((up.0 + down.0 - 2.0 * mid.0).abs() < 0.01);
        // The outline curves away beside its middle, so the stem is longer.
        assert!(up.1 - up.2 > mid.1 - mid.2, "{up:?} {mid:?}");
    }

    fn frets(src: &str) -> usize {
        engrave(src).systems.iter().flat_map(|s| &s.texts).filter(|t| t.role == "tab").count()
    }

    /// The fingers on a tab staff alone: text, x and y.
    fn fingers(set: &str, music: &str) -> Vec<(String, f64, f64)> {
        let out = engrave(&format!("#set fingering({set})\n#part(guitar)[ #tab(show: tab) {music} ]"));
        out.systems[0].texts.iter().filter(|t| t.role == "fingering" || t.role == "pluck").map(|t| (t.text.clone(), t.x, t.y)).collect()
    }

    #[test]
    fn fingers_on_tab_alone() {
        let names = |f: Vec<(String, f64, f64)>| f.into_iter().map(|f| f.0).collect::<Vec<_>>();
        // The right hand always, above the staff; the left when asked.
        let music = "e4+p-0 g+i-3 r2";
        assert_eq!(names(fingers("tab: none", music)), ["p", "i"]);
        assert_eq!(names(fingers("tab: beside", music)), ["0", "p", "3", "i"]);
        let y = |set: &str, name: &str| fingers(set, music).iter().find(|f| f.0 == name).unwrap().2;
        assert!(y("tab: beside", "i") < y("tab: beside", "3"));
        assert!(y("tab: beside", "3") < y("tab: below", "3"));
        assert!(y("tab: above", "3") < y("tab: beside", "3"));
        // The letters are outside the left hand's fingers.
        assert!(y("tab: above", "i") < y("tab: above", "3"));
        // Under notation, the notation has them.
        assert_eq!(names(fingers("tab: beside", music)).len(), 4);
        let linked = engrave("#set fingering(tab: beside)\n#part(guitar)[ e4+p-0 g+i-3 r2 ]");
        assert_eq!(linked.systems[0].texts.iter().filter(|t| t.role == "pluck" || t.role == "fingering").count(), 4);
    }

    #[test]
    fn fingers_on_tab_make_room() {
        let gap = |set: &str| {
            let out = engrave(&format!("#set fingering(tab: {set})\n#part(guitar)[ #tab(show: tab) e16-1 f-2 g-3 a-4 e-1 f-2 g-3 a-4 r2 ]"));
            let xs: Vec<f64> = out.systems[0].texts.iter().filter(|t| t.role == "tab").map(|t| t.x).collect();
            xs[1] - xs[0]
        };
        assert!(gap("beside") > gap("none"), "{} {}", gap("beside"), gap("none"));
    }

    #[test]
    fn thumb_of_a_lower_voice_goes_below_on_tab() {
        let f = fingers("tab: below", "#voices[ e'4+m-1 g+i b+m e+a ][ e,2+p a+p ]");
        let y = |name: &str| f.iter().find(|f| f.0 == name).unwrap().2;
        assert!(y("p") > y("m"));
        // The left hand's finger is outside the stem too, and nearer.
        assert!(y("p") > y("1") && y("1") > y("m"));
    }

    #[test]
    fn slash_noteheads_are_slashes_on_tab() {
        let src = "#part(guitar)[ #tab(show: tab) e4 #notehead(slash)[ b b ] g ]";
        assert_eq!(svg(src).matches(SLASH).count(), 2);
        assert_eq!(frets(src), 2);
        // Set for the score, or from a point in the music on.
        assert_eq!(frets("#set noteheads(shape: slash)\n#part(guitar)[ #tab(show: tab) e4 b b g ]"), 0);
        assert_eq!(frets("#part(guitar)[ #tab(show: tab) e4 #set noteheads(shape: slash) b b g ]"), 1);
        // On both staves when the tab is linked to notation.
        assert_eq!(svg("#part(guitar)[ #notehead(slash)[ b4 b b b ] ]").matches(SLASH).count(), 8);
        // Other shapes keep their fret numbers.
        assert_eq!(frets("#part(guitar)[ #tab(show: tab) e4 #notehead(x)[ b b ] g ]"), 4);
    }

    #[test]
    fn slashes_need_no_playable_pitch() {
        // `engrave` asserts that nothing warns: C1 is below the guitar.
        svg("#part(guitar)[ #tab(show: tab) #notehead(slash)[ c,,,4 c c c ] ]");
    }

    #[test]
    fn slash_stems_follow_their_settings() {
        let with = |set: &str| svg(&format!("#set tab({set})\n#part(guitar)[ #tab(show: tab) #notehead(slash)[ b4 b b b ] ]"));
        let default = svg("#part(guitar)[ #tab(show: tab) #notehead(slash)[ b4 b b b ] ]");
        assert_eq!(default, with("slash-stem-align: edge, slash-stem-gap: 0"));
        assert_ne!(default, with("slash-stem-align: centered"));
        assert_ne!(default, with("slash-stem-gap: 0.25"));
        // The stem joins the slash wherever fret numbers' stems start.
        assert_eq!(default, with("stem-end: innermost-note"));
    }

    /// Fret numbers, and the rectangles of brackets, of two bars of music.
    fn tied(ties: &str, music: &str) -> (Vec<String>, usize) {
        let src = |music: &str| format!("#set tab(ties: {ties}, clef: false, erase-background: false)\n#part(guitar)[ #tab(show: tab, rhythms: off) {music} ]");
        let rects = |s: &str| svg(s).matches("<rect").count();
        let out = engrave(&src(music));
        let frets = out.systems.iter().flat_map(|s| &s.texts).filter(|t| t.role == "tab").map(|t| t.text.clone()).collect();
        // Against the same music with every number shown.
        (frets, rects(&src(music)) - rects(&src(music).replace(ties, "parentheses")))
    }

    #[test]
    fn tied_numbers_show_what_is_attached_to_them() {
        let slide = "5v3 1~ | 5v3 2 #slide(out: up) r |";
        let plain = "5v3 1~ | 5v3 2 r |";
        assert_eq!(tied("hide", plain).0, ["5"]);
        assert_eq!(tied("hide", slide).0, ["5", "(5)"]);
        assert_eq!(tied("brackets", plain), (vec!["5".into()], 0));
        // Two brackets of three strokes, round a number without parentheses.
        assert_eq!(tied("brackets", slide), (vec!["5".into(), "5".into()], 6));
        // A slur from the tied note, and a slide in the middle of a bar.
        assert_eq!(tied("brackets", "5v3 2~ (5v3 4 7v3) |").1, 6);
        assert_eq!(tied("hide-except-bar-start", "5v3 2~ 5v3 4 #slide 7v3 |").0, ["5", "(5)", "7"]);
    }

    #[test]
    fn brackets_group_neighbouring_strings() {
        let near = "<5v3 9v4>1~ | <5v3 9v4>2 #slide(out: up) r |";
        assert_eq!(tied("brackets", near).1, 12);
        assert_eq!(tied("brackets-grouped", near).1, 6);
        // Strings 2, 3 and 5: two groups.
        assert_eq!(tied("brackets-grouped", "<5v2 5v3 7v5>1~ | <5v2 5v3 7v5>2 #slide(out: up) r |").1, 12);
    }

    #[test]
    fn brackets_follow_their_settings() {
        let with = |set: &str| svg(&format!("#set tab(ties: brackets{set})\n#part(guitar)[ 5v3 1~ | 5v3 2 #slide(out: up) r | ]"));
        assert_eq!(with(""), with(", bracket-thickness: 0.1667, bracket-hook: 0.5"));
        assert_ne!(with(""), with(", bracket-thickness: 0.3"));
        assert_ne!(with(""), with(", bracket-hook: 0.8"));
    }

    #[test]
    fn tied_slashes() {
        // Under notation, without rhythms, only the first of two tied slashes.
        assert_eq!(svg("#part(guitar)[ #notehead(slash)[ b4~ b b b ] ]").matches(SLASH).count(), 7);
        assert_eq!(svg("#part(guitar)[ #tab(show: tab) #notehead(slash)[ b4~ b b b ] ]").matches(SLASH).count(), 4);
    }
}

/// The tuning and capo labels of a fretted part: when, the text, and whether
/// it is (also) about the tuning.
pub(crate) fn fret_labels(fr: &crate::model::Frets, st: &Style) -> Vec<(Frac, String, bool)> {
    let tuning_text = |t: &crate::fretted::Tuning, at: Frac, changed: bool| -> Option<String> {
        let std = fr.standard_at(at);
        if !changed && std == Some(t) {
            return None;
        }
        let names = t.names();
        let n = names.len();
        // Strings that differ from standard tuning, as "6 = D"; all of
        // them when the string count differs.
        match std {
            Some(sd) if sd.len() == n => {
                let sn = sd.names();
                let diff: Vec<String> = (0..n).filter(|&i| names[i] != sn[i] || t.strings[n - 1 - i].open != sd.strings[n - 1 - i].open).map(|i| format!("{} = {}", n - i, names[i])).collect();
                if diff.is_empty() {
                    Some("Standard tuning".into())
                } else {
                    Some(diff.join("  "))
                }
            }
            _ => Some(format!("Tuning: {}", names.join(" "))),
        }
    };
    let capo_text = |n: u8| -> String {
        if n == 0 {
            "Capo off".into()
        } else if st.capo.roman {
            format!("Capo {}", roman(n))
        } else {
            format!("Capo {n}")
        }
    };
    let mut labels = vec![];
    let tuning = fr.tuning_at(Frac::ZERO).filter(|_| st.tab.tuning_label).and_then(|t| tuning_text(&t, Frac::ZERO, false));
    let capo = Some(fr.capo_at(Frac::ZERO)).filter(|c| st.capo.label && *c > 0).map(capo_text);
    let first: Vec<String> = [tuning, capo].into_iter().flatten().collect();
    if !first.is_empty() {
        labels.push((Frac::ZERO, first.join("   "), true));
    }
    if st.tab.tuning_label {
        // An instrument taken up is standard, with no capo, unless it says.
        for (t, tuning) in fr.tunings.iter().filter(|t| !t.0.is_zero() && t.1.len() > 0) {
            labels.extend(tuning_text(tuning, *t, !fr.taken_up_at(*t)).map(|l| (*t, l, true)));
        }
    }
    if st.capo.label {
        for (t, n) in fr.capos.iter().filter(|c| !c.0.is_zero() && !(c.1 == 0 && fr.taken_up_at(c.0))) {
            labels.push((*t, capo_text(*n), false));
        }
    }
    labels
}
