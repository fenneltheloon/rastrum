//! The texts before, after and along (see [`MarkTexts`]) slurs, slides,
//! pedals, endings, vertical lines and bar counts.
//!
//! Those of hairpins and lines are in `lines.rs`, those of technique lines in
//! `techniques.rs`.

use super::lines::{settle, Piece, Stretch};
use super::techniques::Extent;
use super::{events_in, DynamicPlace, Engraver, SystemPlan};
use crate::ast::{LineText, Technique};
use crate::glyphs::glyph;
use crate::measure::Text;
use crate::model::{BarCount, Event, Voice};
use crate::render::Canvas;
use crate::tweak::{self, MarkTexts, Obj, Tweak};

/// The gap between an object and the texts beside it.
pub(super) const GAP: f64 = 0.4;

/// The least gap between two texts of one object.
const APART: f64 = 0.6;

/// A curve from one point to another, arched by `h`, as [`Canvas::curve`]
/// draws it.
#[derive(Clone, Copy)]
pub(super) struct Curve {
    pub a: (f64, f64),
    pub b: (f64, f64),
    pub h: f64,
}

impl Curve {
    /// How far it goes on the side it arches to, between `x0` and `x1`.
    fn reach(&self, x0: f64, x1: f64) -> f64 {
        let ((xa, ya), (xb, yb)) = (self.a, self.b);
        let n = 32;
        let point = |i: usize| {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            let mix = |p: [f64; 4]| u * u * u * p[0] + 3.0 * u * u * t * p[1] + 3.0 * u * t * t * p[2] + t * t * t * p[3];
            let (dx, dy) = ((xb - xa) * 0.25, (yb - ya) * 0.25);
            (mix([xa, xa + dx, xb - dx, xb]), mix([ya, ya + dy + self.h, yb - dy + self.h, yb]))
        };
        let furthest = if self.h < 0.0 { f64::min } else { f64::max };
        // (A step more at either end than is strictly over the text.)
        let step = (xb - xa) / n as f64 * 1.5;
        (0..=n).map(point).filter(|p| p.0 >= x0 - step && p.0 <= x1 + step).map(|p| p.1).reduce(furthest).unwrap_or(if (x0 - xa).abs() < (x1 - xb).abs() { ya } else { yb })
    }
}

/// The straight lines of a slide over its chord's notes: the highest.
#[derive(Clone, Copy)]
pub(super) struct SlideSpan {
    pub a: (f64, f64),
    pub b: (f64, f64),
}

impl SlideSpan {
    pub fn middle(&self) -> f64 {
        (self.a.1 + self.b.1) / 2.0
    }

    /// The top of the line between `x0` and `x1`.
    fn top(&self, x0: f64, x1: f64) -> f64 {
        let at = |x: f64| self.a.1 + (self.b.1 - self.a.1) * ((x - self.a.0) / (self.b.0 - self.a.0)).clamp(0.0, 1.0);
        at(x0).min(at(x1))
    }
}

/// The texts of a slide to the next note, in order: what `text:` says is one
/// of those along it.
fn slide_texts(own: Option<&Tweak>, text: &str) -> MarkTexts {
    let mut all = tweak::texts(own).cloned().unwrap_or_default();
    if !text.is_empty() {
        all.along.push(("50".into(), LineText { text: text.to_string(), markup: false }));
    }
    all
}

/// The event where the pedal pressed at `ei` comes up or is changed.
pub(crate) fn pedal_end(v: &Voice, ei: usize) -> usize {
    (ei + 1..v.events.len()).find(|&i| v.events[i].pedal.is_some()).unwrap_or(v.events.len() - 1)
}

impl Engraver<'_> {
    fn beside_width(&self, role: &str, scope: u32, t: &Option<LineText>, size: f64) -> f64 {
        t.as_ref().map_or(0.0, |t| self.mark_text_width(role, scope, t, size) + GAP)
    }

    fn piece(&self, (role, scope, size): (&str, u32, f64), t: &LineText, x: f64, anchor: &'static str) -> Piece {
        Piece { x, anchor, w: self.mark_text_width(role, scope, t, size), text: t.clone() }
    }

    // ── slurs ───────────────────────────────────────────────────────────

    /// The texts of a slur, just outside its curve: where it starts, where it
    /// ends and along it. Drawn before the curve, whose box is as high as its
    /// top from end to end.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_slur_texts(&self, c: &mut Canvas, plan: &SystemPlan, (si, vi): (usize, usize), (a, b): (usize, usize), own: Option<&Tweak>, curve: Curve, x: Extent) {
        let Some(texts) = tweak::texts(own) else { return };
        let v = &self.s.staves[si].voices[vi];
        let (ea, eb) = (&v.events[a], &v.events[b]);
        let h = own.and_then(|t| t.number("height")).map_or(curve.h, |h| h.abs().copysign(curve.h));
        let curve = Curve { h, ..curve };
        let (xa, xb) = (curve.a.0, curve.b.0);
        let size = self.st.text.expression_size;
        let of = ("expression", ea.scope, size);
        let along: Vec<_> = texts.places().map(|(f, t)| (f, t.clone())).collect();
        let stretch = Stretch { si, vi, start: a, end: b, until: eb.time, xa, xb, x_end: x.x_end, m_first: x.m_first, m_last: x.m_last };
        let mut pieces = self.pieces_along(plan, &stretch, &along, &|t| self.mark_text_width(of.0, of.1, t, size));
        pieces.extend(texts.before.iter().filter(|_| x.has(ea.measure)).map(|t| self.piece(of, t, xa, "start")));
        pieces.extend(texts.after.iter().filter(|_| x.has(eb.measure)).map(|t| self.piece(of, t, xb, "end")));
        settle(&mut pieces, (xa, xb), APART);
        for p in &pieces {
            let (l, r) = (p.left(), p.right());
            let e = Text::line(of.0, of.1, &p.text, size).extent();
            let y = if h < 0.0 { curve.reach(l, r).min(c.top_over(l, r)) - GAP - e.below } else { curve.reach(l, r).max(c.bottom_over(l, r)) + GAP + e.above };
            c.markup_in(of.1, p.x, y, &p.text.text, p.text.markup, size, p.anchor, "normal", of.0, "");
        }
    }

    // ── slides ──────────────────────────────────────────────────────────

    /// The room the texts of a slide need left and right of its note.
    pub(super) fn slide_room(&self, e: &Event, n: usize) -> (f64, f64) {
        let size = self.st.techniques.size;
        let own = e.tweak(Obj::Technique(n));
        let texts = tweak::texts(own).cloned().unwrap_or_default();
        let (_, scope) = (own, e.techniques[n].0.scope());
        match &e.techniques[n].0 {
            Technique::SlideIn { .. } => (self.beside_width("slide", scope, &texts.before, size), 0.0),
            Technique::SlideOut { .. } => (0.0, self.beside_width("slide", scope, &texts.after, size)),
            Technique::Slide { .. } if !texts.is_empty() => (0.0, texts.all().map(|t| self.mark_text_width("slide", scope, t, size) + APART).sum::<f64>()),
            _ => (0.0, 0.0),
        }
    }

    /// The texts of a slide to the next note, over its line, at `limit` or
    /// higher. `ends`: whether its start and its end are in this system.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_slide_texts(&self, c: &mut Canvas, at: Option<SlideSpan>, own: Option<&Tweak>, text: &str, scope: u32, wavy: bool, ends: (bool, bool), limit: f64) {
        let Some(line) = at else { return };
        let size = self.st.techniques.size;
        let texts = slide_texts(own, text);
        let of = ("slide", scope, size);
        let (xa, xb) = (line.a.0, line.b.0);
        let mut pieces: Vec<Piece> = vec![];
        if ends.0 {
            pieces.extend(texts.before.iter().map(|t| self.piece(of, t, xa, "start")));
            pieces.extend(texts.places().map(|(f, t)| self.piece(of, t, xa + (xb - xa) * f, "middle")));
        }
        if ends.1 {
            pieces.extend(texts.after.iter().map(|t| self.piece(of, t, xb, "end")));
        }
        // (`text:` alone stays in the middle, whatever its width.)
        if pieces.len() > 1 || texts.before.is_some() || texts.after.is_some() {
            settle(&mut pieces, (xa, xb), APART);
        }
        for p in &pieces {
            // The higher the steeper the line, whose upper half is under it.
            let y = line.top(p.left(), p.right()).min(limit) - if wavy { 0.95 } else { 0.6 };
            c.markup_in(scope, p.x, y, &p.text.text, p.text.markup, size, p.anchor, "normal", "slide", "");
        }
    }

    /// The text beside a slide from or to nowhere, whose far end is at `p`.
    pub(super) fn draw_far_text(&self, c: &mut Canvas, own: Option<&Tweak>, scope: u32, p: (f64, f64), into: bool) {
        let Some(texts) = tweak::texts(own) else { return };
        let size = self.st.techniques.size;
        let (t, x, anchor) = if into { (&texts.before, p.0 - GAP, "end") } else { (&texts.after, p.0 + GAP, "start") };
        if let Some(t) = t {
            c.markup_in(scope, x, p.1 + size * 0.25, &t.text, t.markup, size, anchor, "normal", "slide", "");
        }
    }

    // ── pedals ──────────────────────────────────────────────────────────

    /// The sign of a pedal event and where it goes, from the x of its note.
    fn pedal_sign(down: bool) -> (&'static str, f64) {
        if down { ("keyboardPedalPed", -0.3) } else { ("keyboardPedalUp", 0.0) }
    }

    /// The pedal sign at an event as the spacing sees it.
    pub(super) fn pedal_place(&self, si: usize, vi: usize, ei: usize) -> Option<((usize, usize, Option<bool>), DynamicPlace)> {
        let v = &self.s.staves[si].voices[vi];
        let e = v.events.get(ei)?;
        let (g, dx) = Self::pedal_sign(e.pedal?);
        let texts = tweak::texts(e.tweak(Obj::Pedal));
        let none = MarkTexts::default();
        let t = texts.unwrap_or(&none);
        let size = self.st.text.expression_size;
        let width = |t: &LineText| self.mark_text_width("expression", e.scope, t, size);
        let along = t.along.iter().map(|a| width(&a.1) + APART).sum::<f64>();
        let (before, after) = (self.beside_width("expression", e.scope, &t.before, size), self.beside_width("expression", e.scope, &t.after, size));
        Some(((si, usize::MAX, None), DynamicPlace { time: e.time, left: before - dx, right: dx + glyph(g).width() + after + along, texts: texts.is_some(), gap: 0.5, next_bar: None }))
    }

    /// The pedal sign at an event, on the baseline `y`, with its texts.
    pub(super) fn draw_pedal_sign(&self, c: &mut Canvas, plan: &SystemPlan, (si, vi, ei): (usize, usize, usize), down: bool, y: f64, ex: Extent) {
        let v = &self.s.staves[si].voices[vi];
        let e = &v.events[ei];
        let own = e.tweak(Obj::Pedal);
        let (g, dx) = Self::pedal_sign(down);
        let size = self.st.text.expression_size;
        let of = ("expression", e.scope, size);
        let put = |c: &mut Canvas, p: &Piece| c.markup_in(e.scope, p.x, y, &p.text.text, p.text.markup, size, p.anchor, "normal", of.0, "");
        let none = MarkTexts::default();
        let texts = tweak::texts(own).unwrap_or(&none);
        let here = ex.has(e.measure);
        let mut from = ex.x0 + plan.prefix;
        if here {
            let x = self.ex(plan, si, vi, ei) + dx;
            let right = x + glyph(g).width();
            from = right + self.beside_width(of.0, of.1, &texts.after, size) + GAP;
            c.tweaked(own, Some((x - dx, y)), |c| {
                c.glyph(g, x, y);
                texts.before.iter().for_each(|t| put(c, &self.piece(of, t, x - GAP, "end")));
                texts.after.iter().for_each(|t| put(c, &self.piece(of, t, right + GAP, "start")));
            });
        }
        if texts.along.is_empty() {
            return;
        }
        // Along: to where the pedal comes up, which may be in a later system.
        let end = pedal_end(v, ei);
        let last = &v.events[end];
        let to = if ex.has(last.measure) {
            let before = last.pedal.and_then(|_| tweak::texts(last.tweak(Obj::Pedal))).map_or(0.0, |t| self.beside_width("expression", last.scope, &t.before, size));
            self.ex(plan, si, vi, end) + last.pedal.map_or(0.0, |p| Self::pedal_sign(p).1) - before - GAP
        } else {
            ex.x_end - GAP
        };
        let along: Vec<_> = texts.places().map(|(f, t)| (f, t.clone())).collect();
        let until = if last.pedal.is_some() { last.time } else { last.end() };
        let stretch = Stretch { si, vi, start: ei, end, until, xa: from, xb: to.max(from), x_end: ex.x_end, m_first: ex.m_first, m_last: ex.m_last };
        let mut pieces = self.pieces_along(plan, &stretch, &along, &|t| self.mark_text_width(of.0, of.1, t, size));
        settle(&mut pieces, (from, to), APART);
        c.tweaked(own, pieces.first().map(|p| (p.x, y)), |c| pieces.iter().for_each(|p| put(c, p)));
    }

    // ── endings ─────────────────────────────────────────────────────────

    /// The label and the texts of an ending, whose bracket goes from `xa` to
    /// `xb`, on the baseline `y`.
    pub(super) fn draw_volta_texts(&self, c: &mut Canvas, mi: usize, (xa, xb, y): (f64, f64, f64)) {
        let m = &self.s.measures[mi];
        let Some(label) = &m.volta else { return };
        let (scope, size) = (m.volta_scope, self.st.text.volta_size);
        let Some(texts) = tweak::texts(tweak::at(&self.s.tweaks, m.start, Obj::Volta)) else {
            c.text_in(scope, xa + 0.5, y, label.clone(), size, "start", "bold", "volta");
            return;
        };
        let width = |t: &LineText| Text::line("volta", scope, t, size).styled("bold").width();
        let label = LineText { text: label.clone(), markup: false };
        let mut pieces = vec![];
        let mut x = xa + 0.5;
        for t in texts.before.iter().chain([&label]) {
            pieces.push(Piece { x, anchor: "start", w: width(t), text: t.clone() });
            x += width(t) + GAP;
        }
        let first = pieces.len();
        pieces.extend(texts.places().map(|(f, t)| Piece { x: xa + (xb - xa) * f, anchor: "middle", w: width(t), text: t.clone() }));
        pieces.extend(texts.after.iter().map(|t| Piece { x: xb - 0.5, anchor: "end", w: width(t), text: t.clone() }));
        settle(&mut pieces[first..], (x, xb - 0.5), APART);
        for p in &pieces {
            c.markup_in(scope, p.x, y, &p.text.text, p.text.markup, size, p.anchor, "bold", "volta", "");
        }
    }

    /// The width the texts of the ending that starts at measure `mi` need.
    pub(super) fn volta_room(&self, mi: usize) -> f64 {
        let m = &self.s.measures[mi];
        let (Some(label), Some(texts)) = (&m.volta, tweak::texts(tweak::at(&self.s.tweaks, m.start, Obj::Volta))) else { return 0.0 };
        let size = self.st.text.volta_size;
        let width = |t: &LineText| Text::line("volta", m.volta_scope, t, size).styled("bold").width();
        1.0 + width(&LineText { text: label.clone(), markup: false }) + texts.all().map(|t| width(t) + APART).sum::<f64>()
    }

    // ── vertical lines ──────────────────────────────────────────────────

    /// The room the vertical lines at an event need on its left or right, with
    /// the texts along them.
    pub(super) fn vline_room(&self, v: &Voice, e: &Event, right: bool) -> f64 {
        let size = self.st.text.expression_size;
        let scope = e.scope;
        let here = v.vlines.iter().filter(|l| v.events[l.at].time == e.time && (l.spec.right == Some(true)) == right);
        here.filter_map(|l| tweak::texts(l.tweak.as_deref()).filter(|t| !t.along.is_empty()))
            .map(|t| 0.45 + GAP + 0.3 + t.along.iter().map(|a| self.mark_text_width("line", scope, &a.1, size)).fold(0.0, f64::max))
            .fold(0.0, f64::max)
    }

    /// The texts of a vertical line at `x` from `top` to `bottom`: above it,
    /// below it, and along it on the side away from the chord.
    pub(super) fn draw_vline_texts(&self, c: &mut Canvas, texts: &MarkTexts, scope: u32, (x, top, bottom): (f64, f64, f64), right: bool) {
        let size = self.st.text.expression_size;
        let put = |c: &mut Canvas, t: &LineText, x: f64, y: f64, anchor: &'static str| c.markup_in(scope, x, y, &t.text, t.markup, size, anchor, "normal", "line", "");
        let extent = |t: &LineText| Text::line("line", scope, t, size).extent();
        for (f, t) in texts.places() {
            let (x, anchor) = if right { (x + GAP + 0.1, "start") } else { (x - GAP - 0.1, "end") };
            put(c, t, x, top + (bottom - top) * f + size * 0.25, anchor);
        }
        if let Some(t) = &texts.before {
            let e = extent(t);
            put(c, t, x, top.min(c.top_over(x - e.width / 2.0, x + e.width / 2.0)) - GAP - e.below, "middle");
        }
        if let Some(t) = &texts.after {
            let e = extent(t);
            put(c, t, x, bottom.max(c.bottom_over(x - e.width / 2.0, x + e.width / 2.0)) + GAP + e.above, "middle");
        }
    }

    // ── bar counts ──────────────────────────────────────────────────────

    /// The texts of a bar count in this system, on the line of its numbers:
    /// `numbers` are those printed here, each with its left edge, right edge and
    /// baseline. `top` is that of the staff.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_count_texts(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, count: &BarCount, numbers: &[(u32, f64, f64, f64)], every: u32, (m_first, m_last): (usize, usize), top: f64) {
        let Some(texts) = tweak::texts(count.tweak.as_deref()) else { return };
        let size = self.st.count.size;
        let of = ("count", count.scope, size);
        let mut pieces = vec![];
        let bars: Vec<_> = self.s.staves[si].bars.iter().filter(|b| b.start >= count.start && b.start < count.end).collect();
        // The first and the last number of all of it that are printed.
        let (from, total) = count.whole.unwrap_or((count.from, bars.len() as u32));
        let (first, last) = (from.next_multiple_of(every), (from + total).saturating_sub(1) / every * every);
        if let (Some(t), Some(n)) = (&texts.before, numbers.iter().find(|n| n.0 == first)) {
            pieces.push((self.piece(of, t, n.1 - GAP, "end"), n.3));
        }
        if let (Some(t), Some(n)) = (&texts.after, numbers.iter().find(|n| n.0 == last)) {
            pieces.push((self.piece(of, t, n.2 + GAP, "start"), n.3));
        }
        // A place along it is one in its bars, which are all worth the same.
        for (f, t) in texts.places() {
            let at = f * total as f64;
            let k = (at.floor() as u32).min(total.saturating_sub(1));
            let Some(b) = (from + k).checked_sub(count.from).and_then(|i| bars.get(i as usize)) else { continue };
            let mi = self.s.measure_at(b.start);
            if mi < m_first || mi > m_last {
                continue;
            }
            let (start, end) = self.bar_extent(plan, b, mi);
            pieces.push((self.piece(of, t, start + (end - start) * (at - k as f64), "middle"), f64::INFINITY));
        }
        for (p, line) in pieces {
            let e = Text::line(of.0, of.1, &p.text, size).extent();
            let y = (c.top_over(p.left(), p.right()).min(top) - self.st.count.gap - if line.is_finite() { 0.0 } else { e.below }).min(line);
            c.markup_in(of.1, p.x, y, &p.text.text, p.text.markup, size, p.anchor, "normal", of.0, "");
        }
    }

    // ── measuring ───────────────────────────────────────────────────────

    /// The texts of the objects of a voice that the layout asks the size of.
    pub(super) fn measured_object_texts(&self, c: &mut Canvas, v: &Voice) {
        let ts = &self.st.text;
        let mut put = |role: &'static str, scope: u32, size: f64, t: Option<&Tweak>| {
            tweak::texts(t).into_iter().flat_map(|t| t.all()).for_each(|t| c.markup_in(scope, 0.0, 0.0, &t.text, t.markup, size, "start", "normal", role, ""));
        };
        for e in &v.events {
            for (obj, t) in &e.tweaks {
                match obj {
                    Obj::Slur(_) | Obj::Pedal => put("expression", e.scope, ts.expression_size, Some(t)),
                    Obj::Technique(n) => {
                        if let Some(Technique::Slide { .. } | Technique::SlideIn { .. } | Technique::SlideOut { .. }) = e.techniques.get(*n).map(|t| &t.0) {
                            put("slide", e.techniques[*n].0.scope(), self.st.techniques.size, Some(t));
                        }
                    }
                    _ => {}
                }
            }
        }
        for l in &v.vlines {
            put("line", v.events[l.at].scope, ts.expression_size, l.tweak.as_deref());
        }
        for n in &v.counts {
            put("count", n.scope, self.st.count.size, n.tweak.as_deref());
        }
        for (e, (t, _)) in v.events.iter().flat_map(|e| e.techniques.iter().map(move |t| (e, t))) {
            if let Technique::Slide { text, scope, .. } = t {
                let text = text.as_ref().unwrap_or(&self.st.techniques.slide_text);
                if !text.is_empty() && e.kind == crate::model::EvKind::Note {
                    c.text_in(*scope, 0.0, 0.0, text.as_str(), self.st.techniques.size, "start", "normal", "slide");
                }
            }
        }
    }

    /// Those of the endings.
    pub(super) fn measured_volta_texts(&self, c: &mut Canvas) {
        for m in &self.s.measures {
            let (Some(label), Some(texts)) = (&m.volta, tweak::texts(tweak::at(&self.s.tweaks, m.start, Obj::Volta))) else { continue };
            let size = self.st.text.volta_size;
            c.markup_in(m.volta_scope, 0.0, 0.0, label, false, size, "start", "bold", "volta", "");
            texts.all().for_each(|t| c.markup_in(m.volta_scope, 0.0, 0.0, &t.text, t.markup, size, "start", "bold", "volta", ""));
        }
    }

    /// The pedals of a voice that were pressed before this system, with texts
    /// along them that may fall in it.
    pub(super) fn pedals_held(v: &Voice, m_first: usize) -> Option<usize> {
        let first = events_in(v, m_first).start;
        let ei = (0..first.min(v.events.len())).rev().find(|&i| v.events[i].pedal.is_some())?;
        let e = &v.events[ei];
        (e.pedal == Some(true) && tweak::texts(e.tweak(Obj::Pedal)).is_some_and(|t| !t.along.is_empty())).then_some(ei)
    }
}

