//! Lines: `#line` over a stretch of music and `#vline` beside a chord.
//!
//! A line is a body (solid, dashed, dotted, wavy or zigzag) between two
//! points, with a cap at each end (an arrowhead, a hook, a bar) and text at
//! its start, middle and end. Lines that overlap are given lanes the way
//! hairpins are (see [`span_lanes`]), and placed outward from the staff in
//! lane order, so a line started earlier stays nearer the staff.

use super::{ypos, Engraver, SystemPlan};
use crate::ast::{LineSpec, VLineSpec};
use crate::model::Event;
use crate::render::{Canvas, Drawn};
use crate::style::{LineStyle, Style};

/// Lanes for spans over events, as `(start, end)`: spans that overlap get
/// different lanes, the one that starts first (and, of two that start
/// together, the longer) the lower lane. With `touching_shares`, spans that
/// only meet end to start share a lane (hairpins, whose ends sit on a note);
/// without, they don't (lines, which run to the right of their last note).
pub(super) fn span_lanes(spans: &[(usize, usize)], touching_shares: bool) -> Vec<usize> {
    let mut lanes = vec![0usize; spans.len()];
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|&i| (spans[i].0, std::cmp::Reverse(spans[i].1)));
    let mut placed: Vec<(usize, usize, usize)> = vec![];
    for &i in &order {
        let (s, e) = spans[i];
        let overlaps = |a: usize, b: usize| if touching_shares { a < e && s < b } else { a <= e && s <= b };
        let lane = (0..).find(|l| !placed.iter().any(|&(a, b, ll)| ll == *l && overlaps(a, b))).unwrap();
        placed.push((s, e, lane));
        lanes[i] = lane;
    }
    lanes
}

/// How one line is drawn: its arguments over the `lines` style.
#[derive(Clone, Debug)]
pub(super) struct Look {
    pub style: String,
    pub start: String,
    pub end: String,
    pub t: f64,
    pub color: Option<String>,
    st: LineStyle,
}

impl Look {
    pub fn of(spec: &LineSpec, st: &LineStyle) -> Look {
        Look {
            style: spec.style.clone().unwrap_or_else(|| st.style.clone()),
            start: spec.start_cap.clone().unwrap_or_else(|| st.start.clone()),
            end: spec.end_cap.clone().unwrap_or_else(|| st.end.clone()),
            t: spec.thickness.as_deref().and_then(|t| t.parse().ok()).unwrap_or(st.thickness),
            color: spec.color.as_deref().and_then(Style::color).or_else(|| Style::color(&st.color)),
            st: st.clone(),
        }
    }

    pub fn of_vertical(spec: &VLineSpec, st: &LineStyle) -> Look {
        Look {
            style: spec.style.clone().unwrap_or_else(|| st.style.clone()),
            start: spec.start_cap.clone().unwrap_or_else(|| "none".into()),
            end: spec.end_cap.clone().unwrap_or_else(|| "none".into()),
            t: spec.thickness.as_deref().and_then(|t| t.parse().ok()).unwrap_or(st.thickness),
            color: spec.color.as_deref().and_then(Style::color).or_else(|| Style::color(&st.color)),
            st: st.clone(),
        }
    }

    /// How far the body reaches either side of its centre line.
    pub fn half_width(&self) -> f64 {
        let body = match self.style.as_str() {
            "wavy" | "zigzag" => self.st.wave_height / 2.0 + self.t / 2.0,
            "dotted" => self.dot_radius(),
            _ => self.t / 2.0,
        };
        let cap = |c: &str| if c.contains("arrow") { self.st.arrow_width / 2.0 } else if c == "bar" { self.st.hook_length / 2.0 } else { 0.0 };
        body.max(cap(&self.start)).max(cap(&self.end))
    }

    fn dot_radius(&self) -> f64 {
        (self.t * 0.8).max(0.1)
    }

    /// How far the caps reach above (`up`) and below the line, for a level
    /// line whose plain `hook` bends `toward` (+1 down, -1 up).
    pub fn cap_reach(&self, toward: f64, starts: bool, ends: bool) -> (f64, f64) {
        let h = self.st.hook_length;
        let mut reach = (0.0f64, 0.0f64);
        for (cap, shown) in [(&self.start, starts), (&self.end, ends)] {
            if !shown {
                continue;
            }
            let dir = match cap.as_str() {
                "hook" => toward,
                "hook-up" => -1.0,
                "hook-down" => 1.0,
                _ => 0.0,
            };
            if dir < 0.0 {
                reach.0 = reach.0.max(h);
            } else if dir > 0.0 {
                reach.1 = reach.1.max(h);
            }
        }
        reach
    }

    /// Draw the line from `a` to `b` with its caps: the start cap if
    /// `starts`, the end cap if `ends` (a line broken by a system break has
    /// none at the break). `hook` is the direction of a plain `hook`, as a
    /// unit vector; `hook-up` and `hook-down` are always up and down.
    pub fn draw(&self, c: &mut Canvas, a: (f64, f64), b: (f64, f64), starts: bool, ends: bool, hook: (f64, f64)) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.05 {
            return;
        }
        let u = (dx / len, dy / len);
        c.in_color(self.color.clone(), |c| {
            // Arrowheads cover the end of the body, so it stops inside them.
            let trim = |cap: &str, shown: bool| if shown && cap == "arrow" { self.st.arrow_length * 0.7 } else { 0.0 };
            let (ta, tb) = (trim(&self.start, starts), trim(&self.end, ends));
            if len > ta + tb + 0.05 {
                let a2 = (a.0 + u.0 * ta, a.1 + u.1 * ta);
                let b2 = (b.0 - u.0 * tb, b.1 - u.1 * tb);
                self.body(c, a2, b2);
            }
            if starts {
                self.cap(c, &self.start, a, (-u.0, -u.1), hook);
            }
            if ends {
                self.cap(c, &self.end, b, u, hook);
            }
        });
    }

    /// The body alone, from `a` to `b`.
    fn body(&self, c: &mut Canvas, a: (f64, f64), b: (f64, f64)) {
        let st = &self.st;
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        let u = (dx / len, dy / len);
        let n = (-u.1, u.0);
        match self.style.as_str() {
            "dashed" => {
                // Dashes that start and end on a dash: stretch the gaps to fit.
                let (on, off) = (st.dash_length.max(0.05), st.dash_gap.max(0.05));
                let k = ((len + off) / (on + off)).round().max(1.0);
                let off = if k > 1.0 { ((len - k * on) / (k - 1.0)).max(0.05) } else { off };
                c.dashed(a.0, a.1, b.0, b.1, self.t, on, off);
            }
            "dotted" => {
                let r = self.dot_radius();
                let k = (len / st.dot_gap.max(0.1)).round().max(1.0);
                let step = len / k;
                for i in 0..=(k as usize) {
                    let s = i as f64 * step;
                    let (x, y) = (a.0 + u.0 * s, a.1 + u.1 * s);
                    c.poly((0..12).map(|j| {
                        let ang = j as f64 * std::f64::consts::TAU / 12.0;
                        (x + r * ang.cos(), y + r * ang.sin())
                    }).collect());
                }
            }
            "wavy" | "zigzag" => {
                // Whole waves, stretched to fit; a band of the line's
                // thickness round the curve, measured across the curve.
                let amp = st.wave_height / 2.0;
                let waves = (len / st.wave_length.max(0.2)).round().max(1.0);
                let wl = len / waves;
                let zig = self.style == "zigzag";
                let steps = (waves as usize) * if zig { 4 } else { 16 };
                let wave = |s: f64| -> (f64, f64) {
                    let p = s / wl;
                    if zig {
                        // A triangle wave: up a quarter, down a half, up a quarter.
                        let f = p.fract();
                        let v = if f < 0.25 { 4.0 * f } else if f < 0.75 { 2.0 - 4.0 * f } else { 4.0 * f - 4.0 };
                        let d = if f < 0.25 || f >= 0.75 { 4.0 } else { -4.0 };
                        (amp * v, amp * d / wl)
                    } else {
                        let w = p * std::f64::consts::TAU;
                        (amp * w.sin(), amp * w.cos() * std::f64::consts::TAU / wl)
                    }
                };
                let half = self.t / 2.0;
                let mut upper = vec![];
                let mut lower = vec![];
                for i in 0..=steps {
                    let s = len * i as f64 / steps as f64;
                    let (off, slope) = wave(s);
                    // At a zigzag's corner, use the mean of the slopes either side.
                    let slope = if zig && i % 2 == 1 { 0.0 } else { slope };
                    let (px, py) = (a.0 + u.0 * s + n.0 * off, a.1 + u.1 * s + n.1 * off);
                    // The curve's normal: across its tangent (u + n·slope).
                    let (tx, ty) = (u.0 + n.0 * slope, u.1 + n.1 * slope);
                    let tl = (tx * tx + ty * ty).sqrt();
                    let (nx, ny) = (-ty / tl, tx / tl);
                    // At a corner (a mitre) the band is wider, so the strokes either side keep their width.
                    let k = if zig && i % 2 == 1 { (1.0 + slope_at(amp, wl).powi(2)).sqrt() } else { 1.0 };
                    upper.push((px + nx * half * k, py + ny * half * k));
                    lower.push((px - nx * half * k, py - ny * half * k));
                }
                lower.reverse();
                upper.extend(lower);
                c.poly(upper);
            }
            _ => c.line(a.0, a.1, b.0, b.1, self.t),
        }
    }

    /// A cap at `p`, `u` pointing out of the line.
    fn cap(&self, c: &mut Canvas, cap: &str, p: (f64, f64), u: (f64, f64), hook: (f64, f64)) {
        let st = &self.st;
        let n = (-u.1, u.0);
        let (l, w) = (st.arrow_length, st.arrow_width / 2.0);
        let base = (p.0 - u.0 * l, p.1 - u.1 * l);
        match cap {
            "arrow" => c.poly(vec![p, (base.0 + n.0 * w, base.1 + n.1 * w), (base.0 - n.0 * w, base.1 - n.1 * w)]),
            "open-arrow" => {
                // The two strokes meet at the tip, inside it by their half thickness.
                let tip = (p.0 - u.0 * self.t * 0.6, p.1 - u.1 * self.t * 0.6);
                c.line(tip.0, tip.1, base.0 + n.0 * w, base.1 + n.1 * w, self.t);
                c.line(tip.0, tip.1, base.0 - n.0 * w, base.1 - n.1 * w, self.t);
            }
            "hook" | "hook-up" | "hook-down" => {
                let d = match cap {
                    "hook-up" => (0.0, -1.0),
                    "hook-down" => (0.0, 1.0),
                    _ => hook,
                };
                let h = st.hook_length;
                // From the line's end, back by half the thickness so the corner is square.
                let q = (p.0 - u.0 * self.t / 2.0, p.1 - u.1 * self.t / 2.0);
                c.line(q.0 - d.0 * self.t / 2.0, q.1 - d.1 * self.t / 2.0, q.0 + d.0 * h, q.1 + d.1 * h, self.t);
            }
            "bar" => {
                let h = st.hook_length / 2.0;
                c.line(p.0 + n.0 * h, p.1 + n.1 * h, p.0 - n.0 * h, p.1 - n.1 * h, self.t);
            }
            _ => {}
        }
    }
}

/// The slope of a zigzag's strokes.
fn slope_at(amp: f64, wl: f64) -> f64 {
    4.0 * amp / wl
}

impl Engraver<'_> {
    /// Lines from notehead to notehead (`attach: notes`), and vertical lines
    /// beside chords, in one staff of a system. They are drawn with the
    /// music, so text placed later keeps clear of them.
    pub(super) fn draw_note_lines(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize, x0: f64, x_end: f64) {
        let st = &self.s.staves[si];
        let ls = &self.st.lines;
        let in_sys = |m: usize| m >= m_first && m <= m_last;
        let head_y = |e: &Event, top: bool| -> f64 {
            let p = if top { e.heads.iter().map(|h| h.pos).max() } else { e.heads.iter().map(|h| h.pos).min() };
            ypos(p.unwrap_or(0))
        };
        for (vi, v) in st.voices.iter().enumerate() {
            for (n, l) in v.lines.iter().enumerate().filter(|(_, l)| l.spec.notes) {
                let (ea, eb) = (&v.events[l.start], &v.events[l.end]);
                if eb.measure < m_first || ea.measure > m_last {
                    continue;
                }
                let look = Look::of(&l.spec, ls);
                let (starts, ends) = (in_sys(ea.measure), in_sys(eb.measure));
                let top = l.spec.placement != crate::ast::Placement::Below;
                let (ya, yb) = (head_y(ea, top), head_y(eb, top));
                let xa = if starts { self.ex(plan, si, vi, l.start) + self.shapes[si][vi][l.start].head_w + 0.35 } else { x0 + plan.prefix };
                let xb = if ends && l.end > l.start { self.ex(plan, si, vi, l.end) - 0.35 } else if ends { xa + 2.0 } else { x_end - 0.5 };
                if xb <= xa + 0.3 {
                    continue;
                }
                let (ya, yb) = (if starts { ya } else { yb }, if ends { yb } else { ya });
                let toward = if top { (0.0, 1.0) } else { (0.0, -1.0) };
                let from = c.boxes.len();
                look.draw(c, (xa, ya), (xb, yb), starts, ends, toward);
                // Its texts: above (or below) the line at its start, middle and end.
                let size = self.st.text.expression_size;
                let dy = if top { -look.half_width() - ls.text_gap } else { look.half_width() + ls.text_gap + size * 0.75 };
                let texts = [(&l.spec.text, xa, ya, "start", starts), (&l.spec.middle, (xa + xb) / 2.0, (ya + yb) / 2.0, "middle", true), (&l.spec.end_text, xb, yb, "end", ends)];
                for (t, x, y, anchor, shown) in texts {
                    if let (Some(t), true) = (t, shown) {
                        c.markup_in(l.spec.scope, x, y + dy, &t.text, t.markup, size, anchor, "normal", "line", "");
                    }
                }
                c.link_to(from, (si, vi, 0), Drawn::Line(n));
            }
            for (n, vl) in v.vlines.iter().enumerate() {
                let e = &v.events[vl.at];
                if !in_sys(e.measure) || e.heads.is_empty() {
                    continue;
                }
                let sh = &self.shapes[si][vi][vl.at];
                let k = Self::k(e);
                let x = self.ex(plan, si, vi, vl.at);
                let gap = 0.45 * k;
                let (lx, toward) = if vl.spec.right {
                    let head_right = sh.head_dx.iter().cloned().fold(0.0, f64::max) + sh.head_w;
                    (x + head_right + gap, (-1.0, 0.0))
                } else {
                    (x + sh.left.min(sh.head_dx.iter().cloned().fold(0.0, f64::min)) - gap, (1.0, 0.0))
                };
                let reach = 0.55 * k;
                let (top, bot) = (head_y(e, true) - reach, head_y(e, false) + reach);
                let look = Look::of_vertical(&vl.spec, ls);
                c.linked((si, vi, 0), Drawn::VLine(n), |c| look.draw(c, (lx, top), (lx, bot), true, true, toward));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::span_lanes;

    #[test]
    fn lanes_stack_overlapping_spans() {
        // Hairpins that meet end to start share a lane; lines don't.
        assert_eq!(span_lanes(&[(0, 2), (2, 4)], true), vec![0, 0]);
        assert_eq!(span_lanes(&[(0, 2), (2, 4)], false), vec![0, 1]);
        assert_eq!(span_lanes(&[(0, 4), (1, 2), (3, 5)], false), vec![0, 1, 1]);
        assert_eq!(span_lanes(&[(0, 1), (3, 4)], false), vec![0, 0]);
    }
}
