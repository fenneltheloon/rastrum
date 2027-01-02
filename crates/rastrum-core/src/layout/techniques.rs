//! Playing techniques: slides, string bends, vibrato, palm muting, let ring
//! and pinch harmonics, on notation and tab staves; and the slurs, tuplet
//! numbers and articulations of tab staves.
//!
//! On a notation staff a slide is a line from notehead to notehead (Gould,
//! *Behind Bars*, "Glissandos") and a bend an angled line. On a tab staff a
//! slide joins two fret numbers and a bend is an arrow, curving up out of the
//! staff to the amount bent or back down to the fret the string returns to.

use super::lines::{line_parts, settle, Look, Stretch};
use super::object_texts::{Curve, SlideSpan};
use super::{art_far_rank, art_glyph, break_glyph, draw_curve, digits_width_tuplet, draw_tuplet_digits, staff_half_height, ypos, Engraver, SystemPlan};
use crate::ast::{Articulation, LineText, Technique};
use crate::glyphs::glyph;
use crate::model::{Dir, EvKind, Event, TextLine};
use crate::measure::Text;
use crate::render::{text_width, Canvas, Drawn};
use crate::style::Style;
use crate::tweak::{self, MarkTexts, Obj, Tweak};

/// The text lines that are playing techniques.
const TECHNIQUE_LINES: &[&str] = &["vibrato", "palm-mute", "let-ring", "harmonic"];

const LINE: f64 = 0.16;

/// The gap between a line and the texts beside and along it.
const TEXT_GAP: f64 = 0.4;

/// The systems' stretch a staff is drawn for.
#[derive(Clone, Copy)]
pub(super) struct Extent {
    pub m_first: usize,
    pub m_last: usize,
    pub x0: f64,
    pub x_end: f64,
}

impl Extent {
    pub(super) fn has(&self, m: usize) -> bool {
        m >= self.m_first && m <= self.m_last
    }
}

/// A bend's amount, in quarter tones, as printed: ¼, ½, full, 1½, 2.
fn bend_text(quarters: u32, full: &str) -> String {
    let part = ["", "¼", "½", "¾"][quarters as usize % 4];
    match quarters / 4 {
        0 => part.to_string(),
        1 if part.is_empty() => full.to_string(),
        n => format!("{n}{part}"),
    }
}

/// An arrowhead with its tip at `p`, pointing up or down.
fn arrowhead(c: &mut Canvas, p: (f64, f64), up: bool) {
    let d = if up { 0.75 } else { -0.75 };
    c.poly(vec![p, (p.0 - 0.32, p.1 + d), (p.0 + 0.32, p.1 + d)]);
}

/// A curve that leaves `a` level and arrives at `b` upright.
fn bend_curve(c: &mut Canvas, a: (f64, f64), b: (f64, f64), t: f64) {
    let (c1, c2) = ((a.0 + (b.0 - a.0) * 0.65, a.1), (b.0, a.1 + (b.1 - a.1) * 0.35));
    let n = 20;
    let (mut left, mut right) = (vec![], vec![]);
    for i in 0..=n {
        let u = i as f64 / n as f64;
        let v = 1.0 - u;
        let mix = |p: f64, q: f64, r: f64, s: f64| v * v * v * p + 3.0 * v * v * u * q + 3.0 * v * u * u * r + u * u * u * s;
        let slope = |p: f64, q: f64, r: f64, s: f64| v * v * (q - p) + 2.0 * v * u * (r - q) + u * u * (s - r);
        let (x, y) = (mix(a.0, c1.0, c2.0, b.0), mix(a.1, c1.1, c2.1, b.1));
        let (dx, dy) = (slope(a.0, c1.0, c2.0, b.0), slope(a.1, c1.1, c2.1, b.1));
        let l = (dx * dx + dy * dy).sqrt().max(1e-6);
        let (nx, ny) = (-dy / l * t / 2.0, dx / l * t / 2.0);
        left.push((x + nx, y + ny));
        right.push((x - nx, y - ny));
    }
    right.reverse();
    left.extend(right);
    c.poly(left);
}

impl Engraver<'_> {
    /// Room the techniques of a note need left and right of it.
    pub(super) fn technique_room(&self, e: &Event) -> (f64, f64) {
        let k = Self::k(e);
        let len = self.st.techniques.slide_length;
        let (mut left, mut right) = (0.0f64, 0.0f64);
        for (n, (t, _)) in e.techniques.iter().enumerate() {
            let texts = self.slide_room(e, n);
            right = right.max(texts.1);
            match t {
                Technique::SlideIn { .. } => left = left.max(len + 0.3 + texts.0 / k),
                Technique::SlideOut { .. } => right = right.max(len + 0.3 + texts.1 / k),
                Technique::Slide { text, .. } => {
                    let text = text.as_ref().unwrap_or(&self.st.techniques.slide_text);
                    right = right.max(1.6).max(text_width(text, self.st.techniques.size, false) + 0.8 + texts.1);
                }
                Technique::Bend { .. } => right = right.max(1.2),
                Technique::BendBy { release, .. } => right = right.max(if *release { 3.4 } else { 2.0 }),
                Technique::LetRing => right = right.max(1.8),
                _ => {}
            }
        }
        (left * k, right * k)
    }

    fn slide_look(&self, wavy: Option<bool>) -> Look {
        let ts = &self.st.techniques;
        let wavy = wavy.unwrap_or(ts.slide_style == "wavy");
        Look::plain(if wavy { "wavy" } else { "solid" }, ts.slide_thickness, None, self.st.lines.clone())
    }

    /// A slide from `a` to `b`, whose ends may be in other systems: the part
    /// in this one keeps the slope of the whole (Gould, "Over a system break").
    #[allow(clippy::too_many_arguments)]
    fn slide_line(&self, c: &mut Canvas, plan: &SystemPlan, x: Extent, a: Option<(f64, f64)>, b: Option<(f64, f64)>, ends: (f64, f64), wavy: Option<bool>) -> Option<SlideSpan> {
        let mid = (ends.0 + ends.1) / 2.0;
        let a = a.unwrap_or((x.x0 + plan.prefix - 0.6, mid));
        let b = b.unwrap_or((x.x_end - 0.4, mid));
        if b.0 < a.0 + 0.3 {
            return None;
        }
        self.slide_look(wavy).draw(c, a, b, false, false, (0.0, 1.0));
        Some(SlideSpan { a, b })
    }

    /// The texts of the `n`th technique of `e`, a slide to the next note, over
    /// its line.
    fn slide_text(&self, c: &mut Canvas, at: Option<SlideSpan>, (e, n): (&Event, usize), ends: (bool, bool), limit: f64) {
        let Technique::Slide { wavy, text, scope } = &e.techniques[n].0 else { return };
        let text = text.as_ref().unwrap_or(&self.st.techniques.slide_text);
        let wavy = wavy.unwrap_or(self.st.techniques.slide_style == "wavy");
        self.draw_slide_texts(c, at, e.tweak(Obj::Technique(n)), text, *scope, wavy, ends, limit);
    }

    /// The slides, bends and open ties of a notation staff.
    pub(super) fn draw_techniques(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, x: Extent) {
        let v = &self.s.staves[si].voices[vi];
        let ts = &self.st.techniques;
        for (ei, e) in v.events.iter().enumerate().filter(|(_, e)| !e.techniques.is_empty() && e.kind == EvKind::Note) {
            let next = v.events.get(ei + 1).filter(|n| n.kind == EvKind::Note);
            let here = x.has(e.measure);
            if !here && !next.is_some_and(|n| x.has(n.measure)) {
                continue;
            }
            let k = Self::k(e);
            let sh = &self.shapes[si][vi][ei];
            let (room_l, _) = self.technique_room(e);
            let ex = if here { self.ex(plan, si, vi, ei) } else { 0.0 };
            // Clear of the note's dots on the right, its accidentals on the left.
            let dots = if e.dots > 0 { sh.dot_x + 0.5 * e.dots as f64 } else { 0.0 };
            let right = |hi: usize| ex + (sh.head_dx.get(hi).copied().unwrap_or(0.0) + sh.head_w).max(dots) + 0.25 * k;
            let left = ex - (sh.left - room_l) - 0.25 * k;
            for (n, (t, _)) in e.techniques.iter().enumerate() {
                let from = c.boxes.len();
                let mark = c.mark();
                match t {
                    Technique::Slide { wavy, .. } => {
                        let Some(nx) = next else { continue };
                        let nsh = &self.shapes[si][vi][ei + 1];
                        let there = x.has(nx.measure);
                        let grace = nx.graces.first().filter(|g| !g.prebend);
                        let mut top: Option<SlideSpan> = None;
                        let to = grace.map_or(&nx.heads, |g| &g.heads);
                        for (hi, (a, b)) in e.heads.iter().zip(to).enumerate() {
                            let (mut ya, mut yb) = (ypos(a.pos), ypos(b.pos));
                            // Between notes of one letter the line leans the way the pitch goes.
                            if a.pos == b.pos {
                                let lean = 0.3 * (b.pitch.semitones() - a.pitch.semitones()).signum() as f64;
                                (ya, yb) = (ya + lean, yb - lean);
                            }
                            let xb = if there { self.ex(plan, si, vi, ei + 1) - nsh.left - 0.4 } else { 0.0 };
                            let m = self.slide_line(c, plan, x, here.then(|| (right(hi), ya)), there.then_some((xb, yb)), (ya, yb), *wavy);
                            if let Some(m) = m.filter(|m| top.is_none_or(|t| m.middle() < t.middle())) {
                                top = Some(m);
                            }
                        }
                        self.slide_text(c, top, (e, n), (here, there), f64::INFINITY);
                    }
                    Technique::SlideIn { below, wavy, .. } if here => {
                        let d = if *below { 1.0 } else { -1.0 };
                        if let Some(h) = e.heads.last() {
                            self.draw_far_text(c, e.tweak(Obj::Technique(n)), t.scope(), (left - ts.slide_length * k, ypos(h.pos) + d * 1.1 * k), true);
                        }
                        for h in &e.heads {
                            let y = ypos(h.pos);
                            self.slide_look(*wavy).draw(c, (left - ts.slide_length * k, y + d * 1.1 * k), (left, y + d * 0.15), false, false, (0.0, 1.0));
                        }
                    }
                    Technique::SlideOut { down, wavy, .. } if here => {
                        let d = if *down { 1.0 } else { -1.0 };
                        if let Some(h) = e.heads.last() {
                            let x = (0..e.heads.len()).map(right).fold(f64::NEG_INFINITY, f64::max) + ts.slide_length * k;
                            self.draw_far_text(c, e.tweak(Obj::Technique(n)), t.scope(), (x, ypos(h.pos) + d * 1.1 * k), false);
                        }
                        for (hi, h) in e.heads.iter().enumerate() {
                            let (y, xa) = (ypos(h.pos), right(hi));
                            self.slide_look(*wavy).draw(c, (xa, y + d * 0.15), (xa + ts.slide_length * k, y + d * 1.1 * k), false, false, (0.0, 1.0));
                        }
                    }
                    Technique::Bend { .. } => {
                        let Some(nx) = next else { continue };
                        // On the notehead side, as a tie would be.
                        let up = sh.stem != Some(Dir::Up);
                        let sign = if up { -1.0 } else { 1.0 };
                        let edge = |e: &Event| {
                            let p = if up { e.heads.iter().map(|h| h.pos).max() } else { e.heads.iter().map(|h| h.pos).min() };
                            ypos(p.unwrap_or(0)) + sign * 0.8
                        };
                        let a = here.then(|| (ex + sh.head_w * 0.6, edge(e)));
                        let b = x.has(nx.measure).then(|| (self.ex(plan, si, vi, ei + 1) + self.shapes[si][vi][ei + 1].head_w * 0.4, edge(nx)));
                        self.angled_bend(c, plan, x, a, b, sign);
                    }
                    Technique::BendBy { quarters, release, scope } if here => {
                        let top = e.heads.iter().map(|h| h.pos).max().unwrap_or(0);
                        let (xa, ya) = (right(e.heads.len().saturating_sub(1)), ypos(top));
                        let peak = (xa + 1.2 * k, ya - 1.2 * k);
                        bend_curve(c, (xa, ya), peak, ts.bend_thickness);
                        if *release {
                            bend_curve(c, peak, (peak.0 + 1.2 * k, ya), ts.bend_thickness);
                        }
                        let ty = (peak.1 - 0.3).min(-staff_half_height(&self.s.staves[si]) - 0.4);
                        c.text_in(*scope, peak.0, ty, bend_text(*quarters as u32, &ts.bend_full), ts.size * k, "middle", "normal", "bend");
                    }
                    Technique::LetRing if here => {
                        let n = e.heads.len();
                        for (hi, h) in e.heads.iter().enumerate() {
                            let up = if n > 1 { hi * 2 >= n } else { sh.stem != Some(Dir::Up) };
                            self.open_tie(c, right(hi) - 0.1, ypos(h.pos) + if up { -0.55 } else { 0.55 }, up);
                        }
                    }
                    _ => {}
                }
                c.adjust(&mark, e.tweak(Obj::Technique(n)), None);
                c.link_to(from, (si, vi, ei), Drawn::Technique(n));
            }
        }
    }

    /// A short tie to nothing: laissez vibrer.
    fn open_tie(&self, c: &mut Canvas, x: f64, y: f64, up: bool) {
        let ss = &self.st.slurs;
        c.curve(x, y, x + 1.8, y, if up { -0.55 } else { 0.55 }, ss.tie_midpoint_thickness, ss.tie_endpoint_thickness);
    }

    /// The angled line of a bend on a notation staff, from note to note; an
    /// end in another system is `None`.
    pub(super) fn angled_bend(&self, c: &mut Canvas, plan: &SystemPlan, x: Extent, a: Option<(f64, f64)>, b: Option<(f64, f64)>, sign: f64) {
        let t = self.st.techniques.bend_thickness;
        let out = |p: f64, q: f64| if sign < 0.0 { p.min(q) - 0.9 } else { p.max(q) + 0.9 };
        match (a, b) {
            (Some(a), Some(b)) => {
                let m = ((a.0 + b.0) / 2.0, out(a.1, b.1));
                c.line(a.0, a.1, m.0, m.1, t);
                c.line(m.0, m.1, b.0, b.1, t);
            }
            (Some(a), None) => c.line(a.0, a.1, x.x_end - 0.4, out(a.1, a.1), t),
            (None, Some(b)) => c.line((x.x0 + plan.prefix - 0.6).min(b.0 - 1.0), out(b.1, b.1), b.0, b.1, t),
            _ => {}
        }
    }

    // ── tab ─────────────────────────────────────────────────────────────

    /// The slides, bends and open ties of a tab staff.
    pub(super) fn draw_tab_techniques(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, x: Extent) {
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        let ts = &self.st.techniques;
        let half = staff_half_height(st);
        let t = ts.bend_thickness;
        let rhythms = st.tab.as_ref().is_some_and(|t| t.rhythms);
        // How high the arrow stands at each bent note: a bend from a string
        // that is bent already goes one step higher.
        let base = -half - ts.bend_height;
        let mut tips = vec![base; v.events.len()];
        for i in 1..v.events.len() {
            let (a, b) = (&v.events[i - 1], &v.events[i]);
            let bent = |e: &Event| e.heads.iter().map(|h| h.bent).max().unwrap_or(0);
            if bent(a) > 0 && bent(b) > 0 && a.kind == EvKind::Note && b.kind == EvKind::Note && !Self::prebent(b) {
                tips[i] = if bent(b) > bent(a) { tips[i - 1] - 1.7 } else if bent(b) < bent(a) { (tips[i - 1] + 1.7).min(base) } else { tips[i - 1] };
            }
        }
        // The arrow at a note stands beside its stem, which goes the same way.
        let stemmed = |ei: usize| rhythms && v.events[ei].log >= 1 && self.tab_dir(si, vi, ei) == Dir::Up;
        let tip_x = |cx: f64, ei: usize| if stemmed(ei) { cx - 0.65 } else { cx };
        // Its amount is over it, and keeps to its side of the stem.
        let amount = |c: &mut Canvas, x: f64, y: f64, quarters: u32, scope: u32, stem: bool| {
            let (x, anchor) = if stem { (x + 0.45, "end") } else { (x, "middle") };
            c.text_in(scope, x, y - 0.3, bend_text(quarters, &ts.bend_full), ts.size, anchor, "normal", "bend");
        };
        for (ei, e) in v.events.iter().enumerate().filter(|(_, e)| e.kind == EvKind::Note) {
            let next = v.events.get(ei + 1).filter(|n| n.kind == EvKind::Note);
            let here = x.has(e.measure);
            if !here && !next.is_some_and(|n| x.has(n.measure)) {
                continue;
            }
            let cx = if here { self.tab_cx(plan, si, vi, ei) } else { 0.0 };
            let size = self.fret_size(e);
            let frets = self.frets_of(si, vi, ei);
            let there = next.filter(|n| x.has(n.measure)).map(|_| self.tab_cx(plan, si, vi, ei + 1));
            let next_frets = if next.is_some() { self.frets_of(si, vi, ei + 1) } else { vec![] };
            // A bent string held over a tie.
            if e.heads.iter().any(|h| h.bent > 0 && h.tie) && next.is_some_and(|n| n.heads.iter().any(|h| h.bent > 0)) {
                let xa = if here { tip_x(cx, ei) + 0.4 } else { x.x0 + plan.prefix - 0.6 };
                let xb = there.map_or(x.x_end - 0.4, |nx| tip_x(nx, ei + 1));
                if xb > xa + 0.4 {
                    c.dashed(xa, tips[ei], xb, tips[ei], t, 0.5, 0.4);
                }
            }
            for (n, (tech, _)) in e.techniques.iter().enumerate() {
                let from = c.boxes.len();
                let mark = c.mark();
                match tech {
                    Technique::Slide { wavy, .. } => {
                        let Some(nx) = next else { continue };
                        let mut top: Option<SlideSpan> = None;
                        let to: Vec<_> = nx.heads.iter().zip(&next_frets).collect();
                        for ((a, fa), (b, fb)) in e.heads.iter().zip(&frets).zip(to) {
                            let (mut ya, mut yb) = (fa.y, fb.y);
                            if ya == yb {
                                let lean = 0.4 * (b.pitch.semitones() - a.pitch.semitones()).signum() as f64;
                                (ya, yb) = (ya + lean, yb - lean);
                            }
                            let pb = there.map(|x| (x - fb.w / 2.0 - self.tab_grace_width(nx) - 0.2, yb));
                            let m = self.slide_line(c, plan, x, here.then_some((cx + fa.w / 2.0 + 0.2, ya)), pb, (ya, yb), *wavy);
                            if let Some(m) = m.filter(|m| top.is_none_or(|t| m.middle() < t.middle())) {
                                top = Some(m);
                            }
                        }
                        // Linked to a notation staff, whose slide has the text.
                        if st.tab.as_ref().is_some_and(|t| t.alone) {
                            self.slide_text(c, top, (e, n), (here, there.is_some()), -half + 0.2);
                        }
                    }
                    Technique::SlideIn { below, wavy, .. } if here => {
                        let d = if *below { 0.45 } else { -0.45 };
                        if let Some(f) = frets.last() {
                            self.draw_far_text(c, e.tweak(Obj::Technique(n)), tech.scope(), (cx - f.w / 2.0 - 0.2 - ts.slide_length, f.y + d), true);
                        }
                        for f in &frets {
                            let xb = cx - f.w / 2.0 - 0.2;
                            self.slide_look(*wavy).draw(c, (xb - ts.slide_length, f.y + d), (xb, f.y - d), false, false, (0.0, 1.0));
                        }
                    }
                    Technique::SlideOut { down, wavy, .. } if here => {
                        let d = if *down { 0.45 } else { -0.45 };
                        if let Some(f) = frets.last() {
                            self.draw_far_text(c, e.tweak(Obj::Technique(n)), tech.scope(), (cx + f.w / 2.0 + 0.2 + ts.slide_length, f.y + d), false);
                        }
                        for f in &frets {
                            let xa = cx + f.w / 2.0 + 0.2;
                            self.slide_look(*wavy).draw(c, (xa, f.y - d), (xa + ts.slide_length, f.y + d), false, false, (0.0, 1.0));
                        }
                    }
                    Technique::PreBend { quarters, scope } if here => {
                        let top = frets.iter().map(|f| f.y).fold(f64::INFINITY, f64::min) - size * 0.45;
                        // Upright from the number, unless a stem stands there.
                        let xt = tip_x(cx, ei);
                        c.line(xt, top, xt, tips[ei] + 0.6, t);
                        arrowhead(c, (xt, tips[ei]), true);
                        amount(c, xt, tips[ei], *quarters as u32, *scope, stemmed(ei));
                    }
                    Technique::BendBy { quarters, release, scope } if here => {
                        let w = frets.iter().map(|f| f.w).fold(0.0, f64::max);
                        let peak = (cx + w / 2.0 + 1.4, tips[ei]);
                        for f in &frets {
                            bend_curve(c, (cx + f.w / 2.0 + 0.15, f.y), (peak.0, peak.1 + 0.6), t);
                        }
                        arrowhead(c, peak, true);
                        amount(c, peak.0, peak.1, *quarters as u32, *scope, false);
                        if *release {
                            let y = frets.iter().map(|f| f.y).fold(f64::INFINITY, f64::min);
                            bend_curve(c, peak, (peak.0 + 1.3, y - 0.5), t);
                            arrowhead(c, (peak.0 + 1.3, y), false);
                        }
                    }
                    Technique::Bend { scope } => {
                        let Some(nx) = next else { continue };
                        let ups = e.heads.iter().zip(&nx.heads).map(|(a, b)| b.bent as i32 - a.bent as i32).collect::<Vec<_>>();
                        let change = ups.iter().copied().max_by_key(|d| d.abs()).unwrap_or(0);
                        if change == 0 {
                            continue;
                        }
                        let xb = there.map_or(x.x_end - 0.4, |nc| tip_x(nc, ei + 1));
                        let mid = |a: f64, b: f64| (a + b) / 2.0;
                        if change > 0 {
                            // Up: from the number, or from the arrow of the bend before.
                            let peak = (xb, tips[ei + 1]);
                            let bent = e.heads.iter().any(|h| h.bent > 0);
                            let starts: Vec<(f64, f64)> = if bent {
                                vec![(tip_x(cx, ei), tips[ei])]
                            } else {
                                frets.iter().zip(&ups).filter(|(_, d)| **d > 0).map(|(f, _)| (cx + f.w / 2.0 + 0.15, f.y)).collect()
                            };
                            for s in starts {
                                let s = if here { s } else { (x.x0 + plan.prefix - 0.6, mid(s.1, peak.1)) };
                                let end = if there.is_some() { (peak.0, peak.1 + 0.6) } else { (peak.0, mid(s.1, peak.1)) };
                                bend_curve(c, s, end, t);
                            }
                            if there.is_some() {
                                arrowhead(c, peak, true);
                                let up = nx.heads.iter().map(|h| h.bent).max().unwrap_or(0);
                                amount(c, peak.0, peak.1, up as u32 * 2, *scope, stemmed(ei + 1));
                            }
                        } else {
                            // Down, to the fret it returns to or to a smaller bend.
                            let released = nx.heads.iter().all(|h| h.bent == 0);
                            let y = if released { next_frets.iter().map(|f| f.y).fold(f64::INFINITY, f64::min) - size * 0.5 } else { tips[ei + 1] };
                            let y = if y < tips[ei] + 0.8 { tips[ei] + 0.8 } else { y };
                            let a = if here { (tip_x(cx, ei), tips[ei]) } else { (x.x0 + plan.prefix - 0.6, tips[ei]) };
                            if there.is_some() {
                                bend_curve(c, a, (xb, y - 0.6), t);
                                arrowhead(c, (xb, y), false);
                                if !released {
                                    let left = nx.heads.iter().map(|h| h.bent).max().unwrap_or(0);
                                    let gap = if stemmed(ei + 1) { 0.95 } else { 0.5 };
                                    c.text_in(*scope, xb + gap, y - 0.3, bend_text(left as u32 * 2, &ts.bend_full), ts.size, "start", "normal", "bend");
                                }
                            } else {
                                bend_curve(c, a, (xb, mid(tips[ei], y)), t);
                            }
                        }
                    }
                    Technique::LetRing if here => {
                        for f in &frets {
                            self.open_tie(c, cx + f.w / 2.0 + 0.1, f.y + size * 0.3, false);
                        }
                    }
                    _ => {}
                }
                c.adjust(&mark, e.tweak(Obj::Technique(n)), None);
                c.link_to(from, (si, vi, ei), Drawn::Technique(n));
            }
        }
    }

    pub(super) fn prebent(e: &Event) -> bool {
        e.techniques.iter().any(|t| matches!(t.0, Technique::PreBend { .. }))
    }

    /// The middle of an event's fret numbers.
    fn tab_cx(&self, plan: &SystemPlan, si: usize, vi: usize, ei: usize) -> f64 {
        self.ex(plan, si, vi, ei) + self.shapes[si][vi][ei].head_w / 2.0
    }

    /// Slurs between fret numbers (hammer-ons, pull-offs, phrases): over the
    /// numbers, or under them when stems go up.
    pub(super) fn draw_tab_slurs(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, x: Extent) {
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        let ss = &self.st.slurs;
        let rhythms = st.tab.as_ref().is_some_and(|t| t.rhythms);
        for (n, &(a, b)) in v.slurs.iter().enumerate() {
            let (ea, eb) = (&v.events[a], &v.events[b]);
            if eb.measure < x.m_first || ea.measure > x.m_last {
                continue;
            }
            let own = ea.tweak(Obj::Slur(v.slurs[..n].iter().filter(|s| s.0 == a).count()));
            let above = own.and_then(Tweak::above).unwrap_or(!(rhythms && self.tab_dir(si, vi, a) == Dir::Up));
            let sign = if above { -1.0 } else { 1.0 };
            let edge = |k: usize| -> Option<f64> {
                if self.tab_slash(&v.events[k]) {
                    return Some(sign * 1.2);
                }
                let ys = v.events[k].heads.iter().map(|h| self.tab_y(si, h));
                let y = if above { ys.reduce(f64::min) } else { ys.reduce(f64::max) }?;
                Some(y + sign * self.fret_size(&v.events[k]) * 0.5)
            };
            let (starts, ends) = (x.has(ea.measure), x.has(eb.measure));
            let (Some(ya), Some(yb)) = (edge(a), edge(b)) else { continue };
            let (x1, y1) = if starts { (self.tab_cx(plan, si, vi, a) + 0.1, ya) } else { (x.x0 + plan.prefix - 0.5, yb) };
            let (x2, y2) = if ends { (self.tab_cx(plan, si, vi, b) - 0.1, yb) } else { (x.x_end - 0.4, ya) };
            if x2 <= x1 + 0.5 {
                continue;
            }
            let mut h = ((x2 - x1) * ss.height_ratio).clamp(ss.min_height, ss.max_height);
            // Over the numbers between its ends.
            for k in a + 1..b {
                let (Some(y), true) = (edge(k), x.has(v.events[k].measure)) else { continue };
                let u = ((self.tab_cx(plan, si, vi, k) - x1) / (x2 - x1)).clamp(0.08, 0.92);
                let need = (y - (y1 + (y2 - y1) * u)) * sign;
                if need > 0.0 {
                    h = h.max(((need + 0.2) / (3.0 * u * (1.0 - u))).min(ss.max_height * 2.5));
                }
            }
            let color = Style::color(&ss.color);
            c.in_color(color, |c| c.linked((si, vi, 0), Drawn::Slur(n), |c| {
                c.tweaked(super::texts_follow(own).as_ref(), None, |c| self.draw_slur_texts(c, plan, (si, vi), (a, b), own, Curve { a: (x1, y1), b: (x2, y2), h: sign * h }, x));
                draw_curve(c, own, x1, y1, x2, y2, sign * h, ss.midpoint_thickness, ss.endpoint_thickness)
            }));
        }
        if self.st.tab.slur_letters {
            self.draw_slur_letters(c, plan, si, vi, x);
        }
    }

    /// H and P over each pair of slurred notes on one string.
    fn draw_slur_letters(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, x: Extent) {
        let v = &self.s.staves[si].voices[vi];
        let half = staff_half_height(&self.s.staves[si]);
        let size = self.st.techniques.size;
        let mut found: Vec<(usize, f64, &str)> = vec![];
        for &(a, b) in &v.slurs {
            for k in a..b {
                let (e, n) = (&v.events[k], &v.events[k + 1]);
                let other = e.techniques.iter().any(|t| t.0.to_next());
                if other || !x.has(e.measure) || !x.has(n.measure) || found.iter().any(|f| f.0 == k) {
                    continue;
                }
                let on_one = e.heads.iter().find_map(|h| n.heads.iter().filter_map(|m| Some((h.fret?, m.fret?))).find(|(p, q)| p.string == q.string));
                if let Some((p, q)) = on_one.filter(|(p, q)| p.fret != q.fret) {
                    let mid = (self.tab_cx(plan, si, vi, k) + self.tab_cx(plan, si, vi, k + 1)) / 2.0;
                    found.push((k, mid, if q.fret > p.fret { "H" } else { "P" }));
                }
            }
        }
        // On one level, clear of the slurs and stems under them.
        let y = found.iter().map(|f| c.top_over(f.1 - 0.5, f.1 + 0.5)).fold(-half, f64::min) - 0.5;
        for (k, mid, l) in found {
            c.text_in(v.events[k].scope, mid, y, l, size, "middle", "normal", "slur-letter");
        }
    }

    /// Tuplet numbers (and brackets) at the stems' ends of a tab staff.
    pub(super) fn draw_tab_tuplets(&self, c: &mut Canvas, si: usize, vi: usize, x: Extent, stems: &[Option<(f64, f64, f64)>], plan: &SystemPlan) {
        let ts = &self.st.tuplets;
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        for (n, t) in v.tuplets.iter().enumerate() {
            if !x.has(v.events[t.first].measure) || !x.has(v.events[t.last].measure) {
                continue;
            }
            let own = t.tweak.as_deref();
            let label = match own.and_then(|t| t.opt("number")).unwrap_or(&ts.number) {
                "ratio" => format!("{}:{}", t.num, t.den),
                "none" => String::new(),
                _ => t.num.to_string(),
            };
            let stems_above = self.tab_dir(si, vi, t.first) == Dir::Up;
            let above = own.and_then(Tweak::above).unwrap_or(stems_above);
            let sign = if above { -1.0 } else { 1.0 };
            let beam = self.shapes[si][vi][t.first].beam;
            let beamed = above == stems_above && beam.is_some_and(|g| {
                let g = &self.beams[si][vi][g].events;
                g.first() == Some(&t.first) && g.last() == Some(&t.last)
            });
            let bracket = match own.and_then(|t| t.opt("bracket")).unwrap_or(&ts.bracket) {
                "always" => true,
                "never" => false,
                _ => !beamed,
            };
            let ends: Vec<(f64, f64)> = (t.first..=t.last).filter_map(|i| stems[i].map(|s| (s.0, s.2))).collect();
            let staff_edge = sign * (staff_half_height(st) + self.st.tab.stem_length * Self::k(&v.events[t.first]));
            let outer = ends.iter().map(|s| s.1).fold(staff_edge, |a, b| if above { a.min(b) } else { a.max(b) });
            let xa = self.ex(plan, si, vi, t.first) - 0.2;
            let xb = self.ex(plan, si, vi, t.last) + self.shapes[si][vi][t.last].head_w + 0.2;
            let mid = match (ends.first(), ends.last()) {
                (Some(a), Some(b)) if beamed && !bracket => (a.0 + b.0) / 2.0,
                _ => (xa + xb) / 2.0,
            };
            let music = ts.number_font == "music";
            let scale = ts.size / 2.1;
            let lw = if music { digits_width_tuplet(&label) * scale } else { text_width(&label, ts.size, false) };
            let yb = outer + sign * 0.7;
            let from = c.boxes.len();
            let mark = c.mark();
            if bracket {
                let th = ts.bracket_thickness;
                let gap = if label.is_empty() { 0.0 } else { lw / 2.0 + 0.4 };
                let yb = outer + sign * 1.1;
                c.line(xa, yb, mid - gap, yb, th);
                c.line(mid + gap, yb, xb, yb, th);
                c.line(xa, yb, xa, yb - sign * 0.7, th);
                c.line(xb, yb, xb, yb - sign * 0.7, th);
            }
            if !label.is_empty() {
                let y = if bracket { outer + sign * 1.1 + 0.75 * scale } else if above { yb } else { yb + 1.5 * scale };
                if music {
                    draw_tuplet_digits(c, &label, mid - lw / 2.0, y, scale);
                } else {
                    c.with_fields(&super::tuplet_fields(t), |c| c.text_in(v.events[t.first].scope, mid, y, label, ts.size, "middle", "italic", "tuplet"));
                }
            }
            c.adjust(&mark, own, None);
            c.link_to(from, (si, vi, 0), Drawn::Tuplet(n));
        }
    }

    /// Articulations on a tab staff: those of the notehead on the side away
    /// from the stems (`near`), the others above everything.
    pub(super) fn draw_tab_articulations(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, x: Extent, near: bool) {
        let st = &self.s.staves[si];
        let Some(tab) = &st.tab else { return };
        let shown = match self.st.tab.articulations.as_str() {
            "on" => true,
            "off" => false,
            _ => tab.alone,
        };
        if !shown {
            return;
        }
        let a_st = &self.st.articulations;
        let sc = a_st.scale;
        let half = staff_half_height(st);
        for (ei, e) in st.voices[vi].events.iter().enumerate() {
            if e.arts.is_empty() || self.shapes[si][vi][ei].hidden || !x.has(e.measure) || !matches!(e.kind, EvKind::Note | EvKind::Rest) || (e.kind == EvKind::Rest && !tab.rhythms) {
                continue;
            }
            let cx = self.tab_cx(plan, si, vi, ei);
            let stems_up = tab.rhythms && self.tab_dir(si, vi, ei) == Dir::Up;
            // With another voice, each keeps its own side, outside its stems.
            let own_side = tab.rhythms && self.shapes[si][vi][ei].shared;
            let mut below = half + a_st.gap + 0.2;
            if (own_side && !stems_up) || !near {
                below = below.max(c.bottom_over(cx - 0.5, cx + 0.5) + a_st.gap);
            }
            let is_near = |a: Articulation| super::art_is_close(a) || a == Articulation::Marcato;
            let mut arts: Vec<Articulation> = e.arts.iter().copied().filter(|a| is_near(*a) == near).collect();
            arts.sort_by_key(|a| art_far_rank(*a));
            c.in_color(Style::color(&a_st.color), |c| {
                for a in arts {
                    if a == Articulation::Harmonic {
                        // Shown by the brackets round the fret.
                        continue;
                    }
                    let own = e.tweak(Obj::Art(a));
                    let sc = sc * own.map_or(1.0, Tweak::size);
                    let rest = own.map(Tweak::rest);
                    if let Some((g, up)) = break_glyph(a, own) {
                        let (gx, gy) = (cx + 1.4, -half - up);
                        c.tweaked(rest.as_ref(), Some((gx, gy)), |c| c.glyph_scaled(g, gx, gy, sc, sc));
                        continue;
                    }
                    let above = own.and_then(Tweak::above).unwrap_or(!near || stems_up == own_side);
                    let Some(gn) = art_glyph(a, above, own) else { continue };
                    let b = glyph(gn).bbox.map(|v| v * sc);
                    let gx = cx - (b[0] + b[2]) / 2.0;
                    if above {
                        // Glyph boxes have y up: its bottom goes on `y`.
                        let y = c.top_over(gx + b[0], gx + b[2]).min(-half) - a_st.gap;
                        c.tweaked(rest.as_ref(), Some((cx, y)), |c| c.glyph_scaled(gn, gx, y + b[1], sc, sc));
                    } else {
                        c.tweaked(rest.as_ref(), Some((cx, below)), |c| c.glyph_scaled(gn, gx, below + b[3], sc, sc));
                        below += b[3] - b[1] + a_st.stack_gap;
                    }
                }
            });
        }
    }

    // ── lines over the music ────────────────────────────────────────────

    /// Whether a text line is drawn on staff `si`: P.M., *let ring*, vibrato
    /// and P.H. go where `techniques.staves` says when notation and tab are
    /// both there.
    pub(super) fn text_line_shown(&self, si: usize, l: &TextLine) -> bool {
        let st = &self.s.staves[si];
        let technique = TECHNIQUE_LINES.contains(&l.role);
        let linked_tab = |i: usize| self.s.staves[i].tab.as_ref().is_some_and(|t| !t.alone);
        if linked_tab(si) {
            return technique && self.st.techniques.staves != "notation";
        }
        let has_tab = self.s.parts[st.part].staves.clone().any(linked_tab);
        !(technique && has_tab && self.st.techniques.staves == "tab")
    }

    /// The label of a technique's line, or the label itself for others.
    pub(super) fn text_line_label(&self, l: &TextLine) -> String {
        let ts = &self.st.techniques;
        match l.role {
            "vibrato" => String::new(),
            "palm-mute" => ts.palm_mute_text.clone(),
            "let-ring" => ts.let_ring_text.clone(),
            "harmonic" => ts.harmonic_text(&l.label),
            _ => l.label.clone(),
        }
    }

    /// The size of a text line's label.
    pub(super) fn text_line_size(&self, l: &TextLine) -> f64 {
        if l.role == "sul" || l.role == "barre" { self.st.text.expression_size } else { self.st.techniques.size }
    }

    /// The element of the texts beside a text line: its own, or that of lines
    /// for a vibrato, which has no text.
    pub(super) fn text_line_role(l: &TextLine) -> &'static str {
        if l.role == "vibrato" { "line" } else { l.role }
    }

    /// Whether a text of the width `w` goes behind the line, which ends at
    /// `xb` with a hook over the last note, rather than before its end: if it
    /// has a hook, as long as that fits in the system.
    fn text_behind(l: &TextLine, xb: f64, w: f64, x_end: f64) -> bool {
        l.end > l.start && !matches!(l.role, "sul" | "vibrato") && xb + TEXT_GAP + w <= x_end
    }

    /// The room of a text line with its texts, and where the line ends at the
    /// earliest to hold them.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn text_line_room(&self, l: &TextLine, label: &str, (xa, xb): (f64, f64), starts: bool, ends: bool, x_end: f64) -> (crate::measure::Extent, f64) {
        let size = self.text_line_size(l);
        let mut e = Text::plain(l.role, l.scope, label, size).extent();
        let mut x = xa + e.width;
        let mut behind = 0.0;
        if let Some(t) = tweak::texts(l.tweak.as_deref()) {
            let role = Self::text_line_role(l);
            for t in t.all() {
                let own = Text::line(role, l.scope, t, size).extent();
                (e.above, e.below) = (e.above.max(own.above), e.below.max(own.below));
            }
            let room = |t: &Option<LineText>, shown: bool| t.as_ref().filter(|_| shown).map_or(0.0, |t| self.mark_text_width(role, l.scope, t, size) + TEXT_GAP);
            x += room(&t.before, starts);
            let after = room(&t.after, ends);
            if Self::text_behind(l, x.max(xb), after - TEXT_GAP, x_end) {
                behind = after;
            } else if after > 0.0 {
                x += after + if l.end > l.start { 1.5 } else { 0.0 };
            }
        }
        e.width = x.max(xb) + behind - xa;
        (e, x.max(xb))
    }

    /// One text line from `xa` to `xb`, its text's baseline at `y`: the label,
    /// the line after it, and the texts before, along and after them.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_text_line(&self, c: &mut Canvas, plan: &SystemPlan, (si, vi): (usize, usize), l: &TextLine, label: String, (xa, xb, y): (f64, f64, f64), ex: Extent, ends: bool) {
        let size = self.text_line_size(l);
        let v = &self.s.staves[si].voices[vi];
        let vibrato = l.role == "vibrato";
        let role = Self::text_line_role(l);
        let width = |t: &LineText| self.mark_text_width(role, l.scope, t, size);
        let none = MarkTexts::default();
        let texts = tweak::texts(l.tweak.as_deref()).unwrap_or(&none);
        let mut wave = self.st.lines.clone();
        wave.wave_height = self.st.techniques.vibrato_height * if l.label == "wide" { 2.0 } else { 1.0 };
        let ly = if vibrato { y - wave.wave_height / 2.0 } else { y - size * 0.35 };
        let ty = if vibrato { ly + size * 0.35 } else { y };
        let text = |c: &mut Canvas, t: &LineText, x: f64, anchor: &'static str| c.markup_in(l.scope, x, ty, &t.text, t.markup, size, anchor, "normal", role, "");
        let mut x = xa;
        if let Some(t) = texts.before.as_ref().filter(|_| ex.has(v.events[l.start].measure)) {
            text(c, t, x, "start");
            x += width(t) + TEXT_GAP;
        }
        if !vibrato {
            let lw = Text::plain(l.role, l.scope, &label, size).width();
            c.text_in(l.scope, x, y, label, size, "start", "normal", l.role);
            x += lw + 0.4;
        }
        let after = texts.after.as_ref().filter(|_| ends);
        // A technique on one note has no line.
        let one = l.end == l.start && TECHNIQUE_LINES.contains(&l.role) && !vibrato;
        let mut end = xb;
        if let Some(t) = after {
            if one {
                text(c, t, x, "start");
            } else if Self::text_behind(l, xb, width(t), ex.x_end) {
                text(c, t, xb + TEXT_GAP, "start");
            } else {
                text(c, t, xb, "end");
                end = xb - width(t) - TEXT_GAP;
            }
        }
        let (lx, xb) = (x, end);
        if one || xb <= lx {
            return;
        }
        let along: Vec<_> = texts.places().map(|(f, t)| (f, t.clone())).collect();
        let stretch = Stretch { si, vi, start: l.start, end: l.end, until: v.events[l.end].end(), xa, xb: xb.max(xa), x_end: ex.x_end, m_first: ex.m_first, m_last: ex.m_last };
        let mut pieces = self.pieces_along(plan, &stretch, &along, &width);
        settle(&mut pieces, (lx + 0.4, xb - 0.4), 2.0 * TEXT_GAP + 0.5);
        for p in &pieces {
            text(c, &p.text, p.x, p.anchor);
        }
        let bow = l.role == "sul" || l.role == "barre";
        let t = if bow { self.ed.octave_line_thickness } else { LINE };
        for (a, b) in line_parts(&pieces, lx, xb, TEXT_GAP) {
            if !pieces.is_empty() && b < a + 0.3 {
                continue;
            }
            if vibrato {
                Look::plain("wavy", LINE * 1.25, None, wave.clone()).draw(c, (a, ly), (b, ly), false, false, (0.0, 1.0));
            } else if l.role == "barre" && self.st.barre.line == "solid" {
                c.line(a, ly, b, ly, t);
            } else {
                c.dashed(a, ly, b, ly, t, 0.6, 0.4);
            }
        }
        if ends && l.role == "barre" {
            c.line(xb, ly, xb, ly + 0.8, t);
        } else if ends && !bow && !vibrato {
            c.line(xb, ly - 0.45, xb, ly + 0.45, t);
        }
    }

    /// The technique lines of a tab staff under its notation staff.
    pub(super) fn draw_linked_tab_lines(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, x: Extent) {
        let st = &self.s.staves[si];
        let half = staff_half_height(st);
        for (vi, v) in st.voices.iter().enumerate().filter(|(_, v)| !v.cue) {
            for (n, l) in v.text_lines.iter().enumerate() {
                let Some((xa, xb, label, ends)) = self.text_line_extent(plan, si, vi, l, x) else { continue };
                let size = self.st.techniques.size;
                let (room, xb) = self.text_line_room(l, &label, (xa, xb), x.has(v.events[l.start].measure), ends, x.x_end);
                let top = c.top_over(xa - 0.2, xa + room.width + 0.2).min(-half);
                c.linked((si, vi, 0), Drawn::TextLine(n), |c| c.tweaked(l.tweak.as_deref(), None, |c| self.draw_text_line(c, plan, (si, vi), l, label, (xa, xb, top - 0.7 - room.lower(size)), x, ends)));
            }
        }
    }

    /// Where a text line goes in this system: its ends (not short of its
    /// label), the label and whether it ends here. `None` if not here.
    pub(super) fn text_line_extent(&self, plan: &SystemPlan, si: usize, vi: usize, l: &TextLine, x: Extent) -> Option<(f64, f64, String, bool)> {
        let v = &self.s.staves[si].voices[vi];
        let (ea, eb) = (&v.events[l.start], &v.events[l.end]);
        if eb.measure < x.m_first || ea.measure > x.m_last || !self.text_line_shown(si, l) {
            return None;
        }
        let (starts, ends) = (x.has(ea.measure), x.has(eb.measure));
        let xa = if starts { self.ex(plan, si, vi, l.start) } else { plan.unit_x[0] };
        let xb = if !ends {
            x.x_end - 0.5
        } else if l.role == "vibrato" {
            self.line_end_x(plan, si, vi, l.end)
        } else {
            self.ex(plan, si, vi, l.end) + self.shapes[si][vi][l.end].head_w
        };
        let label = self.text_line_label(l);
        let label = if starts || label.is_empty() { label } else { continued(&label) };
        Some((xa, xb.max(xa + 0.5), label, ends))
    }
}

/// A label said again after a system break.
pub(super) fn continued(label: &str) -> String {
    format!("({label})")
}

#[cfg(test)]
mod tests {
    use super::bend_text;
    use crate::render::SystemOut;
    use crate::{engrave, Options};

    fn engraved(src: &str) -> SystemOut {
        engrave(src, &Options::default()).unwrap_or_else(|d| panic!("{src}: {d:?}")).systems.remove(0)
    }

    /// The texts of these roles.
    fn texts(src: &str, roles: &[&str]) -> Vec<String> {
        engraved(src).texts.into_iter().filter(|t| roles.contains(&t.role)).map(|t| t.text).collect()
    }

    #[test]
    fn bend_amounts() {
        let t: Vec<String> = [1, 2, 3, 4, 6, 8, 10].iter().map(|&q| bend_text(q, "full")).collect();
        assert_eq!(t, ["¼", "½", "¾", "full", "1½", "2", "2½"]);
    }

    #[test]
    fn tab_shows_what_the_finger_holds() {
        let tab = |m: &str| texts(&format!("#part(guitar)[ {m} ]"), &["tab"]);
        // The goal of a bend has no fret of its own; the fret it returns to is in parentheses.
        assert_eq!(tab("8v2 4 #bend 10v2 #bend 8v2 r"), ["8", "(8)"]);
        assert_eq!(tab("12v2 4 #harmonic 5v3 #harmonic(artificial) 5v3 #harmonic(pinch) r"), ["<12>", "5(17)", "5"]);
        assert_eq!(texts("#set tab(natural-harmonics: plain, artificial-harmonics: hide)\n#part(guitar)[ 12v2 4 #harmonic 5v3 #harmonic(artificial) r2 ]", &["tab"]), ["12", "5"]);
        assert_eq!(texts("#part(guitar)[ 8v2 4 #bend 10v2 #bend(1/4) r2 ]", &["bend"]).iter().filter(|t| *t == "full").count(), 1);
    }

    #[test]
    fn technique_words_go_to_the_staves_chosen() {
        let count = |set: &str| texts(&format!("{set}\n#part(guitar)[ #palm-mute[ e8 e e e ] e4 #harmonic(pinch) r ]"), &["palm-mute", "harmonic"]).len();
        assert_eq!(count(""), 2);
        assert_eq!(count("#set techniques(staves: notation)"), 2);
        assert_eq!(count("#set techniques(staves: both)"), 4);
        // A staff shown alone has them whatever the setting.
        assert_eq!(count("#set tab(show: tab)\n#set techniques(staves: notation)"), 2);
        assert_eq!(count("#set tab(show: notation)"), 2);
        assert_eq!(texts("#part(violin)[ c4 #gliss(text: \"gliss.\") g' r2 ]", &["slide"]), ["gliss."]);
    }

    #[test]
    fn tuplet_numbers_and_slur_letters_on_tab() {
        let letters = "#set tab(slur-letters: true, show: tab)\n#part(guitar)[ (5v3 8 7v3 5v3) r r2 ]";
        assert_eq!(texts(letters, &["slur-letter"]), ["H", "P"]);
        assert!(texts(&letters.replace("true", "false"), &["slur-letter"]).is_empty());
        // Between rhythmic slashes, whatever their pitch, a slur is on the middle of the staff.
        let slashes = |m: &str| engraved(&format!("#part(guitar)[ #tab(show: tab) #notehead(slash)[ {m} ] ]")).svg;
        assert_eq!(slashes("(b4 b) #slide b r"), slashes("(g4 g) #slide g r"));
        let svg = |m: &str| engraved(&format!("#part(guitar)[ #tab(show: tab) {m} ]")).svg;
        let triplet = "#part(guitar)[ #tab(show: tab) #tuplet(3)[ 5v3 8 7v3 5v3 ] r4 r2 ]";
        assert_ne!(svg("(5v3 4 7v3) r2"), svg("5v3 4 7v3 r2"));
        assert_ne!(engraved(triplet).svg, engraved(&format!("#set tuplets(number: none)\n{triplet}")).svg);
    }
}
