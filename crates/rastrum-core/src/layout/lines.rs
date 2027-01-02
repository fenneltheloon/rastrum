//! Lines: `#line` over a stretch of music and `#vline` beside a chord.
//!
//! A line is a body (solid, dashed, dotted, wavy or zigzag) between two
//! points, with a cap at each end (an arrowhead, a hook, a bar) and text at
//! its start, middle and end. Lines that overlap are given lanes the way
//! hairpins are (see [`span_lanes`]), and placed outward from the staff in
//! lane order, so a line started earlier stays nearer the staff.

use super::{ypos, Engraver, SystemPlan};
use crate::ast::{CrescSpec, LineBody, LineSpec, LineText, VLineSpec};
use crate::glyphs::glyph;
use crate::model::{Event, Hairpin};
use crate::measure::Text;
use crate::render::{Canvas, Drawn};
use crate::pitch::Frac;
use crate::style::{CrescStyle, LineStyle, Style};
use crate::tweak::{self, Tweak};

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
    /// A dash pattern: dash, gap, dash, …
    dash: Vec<f64>,
    glyph: Option<&'static str>,
    st: LineStyle,
}

/// The distance between the two lines of a double line, edge to edge.
const DOUBLE_GAP: f64 = 0.3;

fn spaces(v: &Option<String>) -> Option<f64> {
    v.as_deref().and_then(|t| t.parse().ok())
}

impl Look {
    pub fn of(spec: &LineSpec, st: &LineStyle) -> Look {
        let l = Look::plain("", spaces(&spec.thickness).unwrap_or(st.thickness), spec.color.as_deref().and_then(Style::color).or_else(|| Style::color(&st.color)), st.clone());
        Look {
            start: spec.start_cap.clone().unwrap_or_else(|| st.start.clone()),
            end: spec.end_cap.clone().unwrap_or_else(|| st.end.clone()),
            ..l.with_body(&spec.style, &spec.body)
        }
    }

    pub fn of_vertical(spec: &VLineSpec, st: &LineStyle) -> Look {
        let l = Look::plain("", spaces(&spec.thickness).unwrap_or(st.thickness), spec.color.as_deref().and_then(Style::color).or_else(|| Style::color(&st.color)), st.clone());
        Look {
            start: spec.start_cap.clone().unwrap_or_else(|| "none".into()),
            end: spec.end_cap.clone().unwrap_or_else(|| "none".into()),
            ..l.with_body(&spec.style, &spec.body)
        }
    }

    /// With the style and the body of a line's options.
    fn with_body(mut self, style: &Option<String>, b: &LineBody) -> Look {
        let dashes = !b.dash.is_empty() || b.dash_length.is_some() || b.dash_gap.is_some();
        // (Dashes or dots of its own say what its style is.)
        self.style = style.clone().unwrap_or_else(|| if dashes { "dashed".into() } else if b.dot_gap.is_some() { "dotted".into() } else { self.st.style.clone() });
        self.dash = b.dash.iter().filter_map(|d| d.parse().ok()).collect();
        self.glyph = b.glyph;
        let st = &mut self.st;
        for (slot, v) in [(&mut st.dash_length, &b.dash_length), (&mut st.dash_gap, &b.dash_gap), (&mut st.dot_gap, &b.dot_gap)] {
            *slot = spaces(v).unwrap_or(*slot);
        }
        self
    }

    /// A plain body (no caps) of `style`, with the dashes and dots of `st`.
    pub fn plain(style: &str, t: f64, color: Option<String>, st: LineStyle) -> Look {
        Look { style: style.to_string(), start: "none".into(), end: "none".into(), t, color, dash: vec![], glyph: None, st }
    }

    /// How far the body reaches either side of its centre line.
    pub fn half_width(&self) -> f64 {
        let body = match self.style.as_str() {
            _ if self.glyph.is_some() => self.glyph.map_or(0.0, |g| glyph(g).bbox[3] - glyph(g).bbox[1]) / 2.0,
            "double" => DOUBLE_GAP / 2.0 + self.t,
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
        if let Some(name) = self.glyph {
            self.glyphs(c, name, a, b, len);
            return;
        }
        match self.style.as_str() {
            "none" => {}
            "double" => {
                let d = (DOUBLE_GAP + self.t) / 2.0;
                for d in [-d, d] {
                    c.line(a.0 + n.0 * d, a.1 + n.1 * d, b.0 + n.0 * d, b.1 + n.1 * d, self.t);
                }
            }
            "dashed" if self.dash.len() > 1 => {
                // Whole patterns, without the gap after the last, stretched to fit.
                let whole: f64 = self.dash.iter().sum();
                let gap = *self.dash.last().unwrap();
                let k = ((len + gap) / whole).round().max(1.0);
                let stretch = len / (k * whole - gap);
                let mut at = 0.0;
                for (i, d) in (0..k as usize).flat_map(|_| self.dash.iter().enumerate()) {
                    let to = at + d * stretch;
                    if i % 2 == 0 {
                        c.line(a.0 + u.0 * at, a.1 + u.1 * at, a.0 + u.0 * to, a.1 + u.1 * to, self.t);
                    }
                    at = to;
                }
            }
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

    /// A glyph of the music font as often as it goes between `a` and `b`,
    /// `len` apart, a little wider or narrower to fit.
    fn glyphs(&self, c: &mut Canvas, name: &str, a: (f64, f64), b: (f64, f64), len: f64) {
        let g = glyph(name);
        let advance = if g.advance > 0.05 { g.advance } else { g.width().max(0.2) };
        let k = (len / advance).round().max(1.0);
        let sx = len / (k * advance);
        let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        // Level, its middle on the line's, then turned about that.
        let y = mid.1 + (g.bbox[1] + g.bbox[3]) / 2.0;
        let angle = (b.1 - a.1).atan2(b.0 - a.0).to_degrees();
        let turn = Tweak { rotate: angle, ..Tweak::default() };
        c.tweaked((angle.abs() > 0.01).then_some(&turn), None, |c| {
            for i in 0..k as usize {
                c.glyph_scaled(name, mid.0 - len / 2.0 + i as f64 * advance * sx, y, sx, 1.0);
            }
        });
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

/// Where a crescendo or diminuendo goes in a system: its staff, voice and
/// number, its ends and the height of its middle, whether it starts and
/// ends in the system, and the system's right edge.
pub(super) struct CrescPlace {
    pub si: usize,
    pub vi: usize,
    pub hi: usize,
    pub xa: f64,
    pub xb: f64,
    pub yc: f64,
    pub starts: bool,
    pub ends: bool,
    pub x_end: f64,
    pub m_first: usize,
    pub m_last: usize,
}

/// A text along a span: where it is anchored, how, and its extent.
pub(super) struct Piece {
    pub x: f64,
    pub anchor: &'static str,
    pub text: LineText,
    pub w: f64,
}

impl Piece {
    pub fn left(&self) -> f64 {
        match self.anchor {
            "start" => self.x,
            "end" => self.x - self.w,
            _ => self.x - self.w / 2.0,
        }
    }
    pub fn right(&self) -> f64 {
        self.left() + self.w
    }
}

/// Whether a crescendo is written out in words.
pub(super) fn cresc_in_text(h: &Hairpin, cs: &CrescStyle) -> bool {
    h.look.as_ref().is_some_and(|l| l.form.as_deref().unwrap_or(&cs.form) == "text")
}

/// The texts of a `#line` at its start and end, with those of its `before:`
/// and `after:`, and along it. (`spec.text` alone is said again after a
/// system break.)
pub(super) struct LineTexts {
    pub start: Option<LineText>,
    pub end: Option<LineText>,
    pub along: Vec<(f64, LineText)>,
    /// A text repeated over the whole line, and the gap between two.
    pub repeat: Option<(LineText, f64)>,
}

/// The gap between two repeated texts, unless the line says.
const REPEAT_GAP: f64 = 4.0;

/// Words spread evenly over a line. Without a text before them the first
/// one starts it.
pub(crate) fn spread_words(t: &Option<LineText>, starts: bool) -> Vec<(f64, LineText)> {
    let Some(t) = t else { return vec![] };
    let words: Vec<&str> = t.text.split_whitespace().collect();
    let n = words.len() as f64;
    words.iter().enumerate().map(|(k, w)| ((k as f64 + if starts { 0.0 } else { 0.5 }) / n, LineText { text: w.to_string(), markup: t.markup })).collect()
}

/// A text `width` wide repeated between `a` and `b`, about `gap` apart.
pub(super) fn repeated((t, gap): &(LineText, f64), width: f64, (a, b): (f64, f64)) -> Vec<Piece> {
    let n = ((b - a) / (width + gap)).floor().max(1.0);
    (0..n as usize).map(|k| Piece { x: a + (b - a) * (k as f64 + 0.5) / n, anchor: "middle", w: width, text: t.clone() }).collect()
}

impl LineTexts {
    pub fn of(l: &crate::model::Line) -> Self {
        let own = l.tweak.as_ref().map(|t| t.texts.clone()).unwrap_or_default();
        let along = own.places().map(|(f, t)| (f, t.clone())).chain(spread_words(&l.spec.spread, l.spec.text.is_none() && own.before.is_none())).collect();
        let repeat = l.spec.repeat.clone().map(|t| (t, spaces(&l.spec.repeat_gap).unwrap_or(REPEAT_GAP)));
        LineTexts { along, repeat, start: join(own.before, l.spec.text.clone()), end: join(l.spec.end_text.clone(), own.after) }
    }

    /// Those that are not at its ends.
    pub fn inner(&self) -> impl Iterator<Item = &LineText> {
        self.along.iter().map(|a| &a.1).chain(self.repeat.iter().map(|r| &r.0))
    }
}

/// The text of a line said again after a system break.
pub(super) fn continued(t: &LineText) -> LineText {
    LineText { text: format!("({})", t.text), markup: t.markup }
}

/// The texts of a crescendo written out: the word (and *poco a poco*), the
/// middle, the words spread along it, and the end.
pub(super) struct CrescTexts {
    /// The word alone, which a system break repeats.
    pub word: Option<LineText>,
    pub start: Option<LineText>,
    pub middle: Option<LineText>,
    pub end: Option<LineText>,
    pub spread: Vec<LineText>,
    /// The texts at places of their own (`along:`).
    pub along: Vec<(f64, LineText)>,
}

impl CrescTexts {
    pub fn of(h: &Hairpin, cs: &CrescStyle) -> Self {
        let spec = h.look.as_deref().expect("a written-out crescendo has a look");
        let plain = |t: &str| (!t.is_empty()).then(|| LineText { text: t.to_string(), markup: false });
        let nonempty = |t: &Option<LineText>| t.clone().filter(|t| !t.text.trim().is_empty());
        let word = match &spec.text {
            Some(t) => nonempty(&Some(t.clone())),
            None if spec.word == "decresc" => plain("decresc."),
            None => plain(if h.cresc { &cs.cresc_text } else { &cs.dim_text }),
        };
        let poco_at = spec.poco.as_ref().unwrap_or(&cs.poco);
        let poco = plain(&cs.poco_text);
        let pick = |at: &str| if poco_at == at { poco.clone() } else { None };
        let own = h.tweak.as_ref().map(|t| t.texts.clone()).unwrap_or_default();
        let start = join(own.before.clone(), join(word.clone(), pick("start")));
        let middle = join(nonempty(&spec.middle), pick("middle"));
        let end = join(join(pick("end"), nonempty(&spec.end_text)), own.after.clone());
        let along = own.places().map(|(f, t)| (f, t.clone())).collect();
        let mut spread: Vec<LineText> = vec![];
        for t in [nonempty(&spec.spread), pick("spread")].into_iter().flatten() {
            spread.extend(t.text.split_whitespace().map(|w| LineText { text: w.to_string(), markup: t.markup }));
        }
        CrescTexts { word, start, middle, end, spread, along }
    }
}

/// The texts of a hairpin: before it, along it and after it.
#[derive(Default)]
pub(super) struct HairpinTexts {
    pub before: Option<LineText>,
    pub along: Vec<(f64, LineText)>,
    pub after: Option<LineText>,
}

impl HairpinTexts {
    /// Those of its options; and for `#cresc(hairpin)`, those that the words
    /// of a `#cresc` have, without the word *cresc.* that the hairpin says.
    pub fn of(h: &Hairpin, cs: &CrescStyle) -> Self {
        let Some(spec) = h.look.as_deref().filter(|l| !l.word.is_empty()) else {
            let Some(t) = tweak::texts(h.tweak.as_deref()) else { return Self::default() };
            return HairpinTexts { before: t.before.clone(), along: t.places().map(|(f, t)| (f, t.clone())).collect(), after: t.after.clone() };
        };
        let h = match spec.text {
            Some(_) => h.clone(),
            None => Hairpin { look: Some(Box::new(CrescSpec { text: Some(LineText::default()), ..spec.clone() })), ..h.clone() },
        };
        let t = CrescTexts::of(&h, cs);
        let mut along = t.along;
        let middle_at = spec.middle_at.as_deref().and_then(|v| v.parse::<f64>().ok()).unwrap_or(cs.middle_at) / 100.0;
        along.extend(t.middle.map(|m| (middle_at, m)));
        let n = t.spread.len() as f64;
        along.extend(t.spread.into_iter().enumerate().map(|(k, w)| ((k as f64 + 0.5) / n, w)));
        HairpinTexts { before: t.start, along, after: t.end }
    }

    pub fn all(&self) -> impl Iterator<Item = &LineText> {
        self.before.iter().chain(self.along.iter().map(|a| &a.1)).chain(&self.after)
    }
}

/// Texts of a hairpin to go outside it, between `bounds` if there is room,
/// beyond the height `edge` from the staff.
pub(super) struct OutsideTexts {
    pub hi: usize,
    pub below: bool,
    pub edge: f64,
    pub bounds: (f64, f64),
    /// The right edge of the system, which they never pass.
    pub x_end: f64,
    pub pieces: Vec<Piece>,
}

/// A span from one event to another, in one system: where it goes there, and
/// the time where all of it ends.
pub(super) struct Stretch {
    pub si: usize,
    pub vi: usize,
    pub start: usize,
    pub end: usize,
    pub until: Frac,
    pub xa: f64,
    pub xb: f64,
    /// The right edge of the system, and its measures.
    pub x_end: f64,
    pub m_first: usize,
    pub m_last: usize,
}

impl Stretch {
    fn has(&self, m: usize) -> bool {
        m >= self.m_first && m <= self.m_last
    }
}

/// Keep texts within `bounds` as far as they fit, and `gap` apart.
pub(super) fn settle(pieces: &mut [Piece], (lo, hi): (f64, f64), gap: f64) {
    for p in pieces.iter_mut() {
        p.x += (hi - p.right()).min(0.0);
        p.x += (lo - p.left()).max(0.0);
    }
    pieces.sort_by(|a, b| a.left().total_cmp(&b.left()));
    for i in 1..pieces.len() {
        pieces[i].x += (pieces[i - 1].right() + gap - pieces[i].left()).max(0.0);
    }
    // Pushed out at the end: back again, as far as the start allows.
    let mut limit = hi;
    for p in pieces.iter_mut().rev() {
        p.x += (limit - p.right()).min(0.0);
        limit = p.left() - gap;
    }
    let out = pieces.first().map_or(0.0, |p| (lo - p.left()).max(0.0));
    pieces.iter_mut().for_each(|p| p.x += out);
}

/// The parts of a line from `a` to `b` that its texts leave.
pub(super) fn line_parts(pieces: &[Piece], a: f64, b: f64, gap: f64) -> Vec<(f64, f64)> {
    let starts = std::iter::once(a).chain(pieces.iter().map(|p| p.right() + gap));
    let ends = pieces.iter().map(|p| p.left() - gap).chain(std::iter::once(b));
    starts.zip(ends).collect()
}

/// Two texts joined with a space, as markup if either is.
pub(super) fn join(a: Option<LineText>, b: Option<LineText>) -> Option<LineText> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let markup = a.markup || b.markup;
            let esc = |t: &LineText| if markup && !t.markup { escape_markup(&t.text) } else { t.text.clone() };
            Some(LineText { text: format!("{} {}", esc(&a), esc(&b)), markup })
        }
        (a, b) => a.or(b),
    }
}

/// Plain text as Typst markup that prints it as written.
fn escape_markup(t: &str) -> String {
    let mut out = String::new();
    for ch in t.chars() {
        if "\\#*_`$<>@[]~/'\"=-+".contains(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// One parenthesis round a hairpin, at `x`, centred on `y`, `h` high:
/// bulging left for the opening one.
pub(super) fn parenthesis(c: &mut Canvas, x: f64, y: f64, h: f64, open: bool) {
    let (bulge, w) = (0.3 * (h / 2.0).clamp(0.6, 1.6), 0.16);
    let dir = if open { -1.0 } else { 1.0 };
    let n = 16;
    let mut pts = vec![];
    for i in 0..=n {
        let u = -1.0 + 2.0 * i as f64 / n as f64;
        let k = 1.0 - u * u;
        pts.push((x + dir * (bulge + w) * k, y + u * h / 2.0));
    }
    for i in (0..=n).rev() {
        let u = -1.0 + 2.0 * i as f64 / n as f64;
        let k = 1.0 - u * u;
        pts.push((x + dir * bulge * k + dir * 0.02, y + u * h / 2.0 * 0.97));
    }
    c.poly(pts);
}

/// The slope of a zigzag's strokes.
fn slope_at(amp: f64, wl: f64) -> f64 {
    4.0 * amp / wl
}

impl Engraver<'_> {
    /// The `lines` style with the dashes and dots of the `cresc` group and
    /// of a crescendo's options.
    fn cresc_dashes(&self, spec: &CrescSpec) -> LineStyle {
        let cs = &self.st.cresc;
        let num = |v: &Option<String>, d: f64| v.as_deref().and_then(|t| t.parse().ok()).unwrap_or(d);
        let mut st = self.st.lines.clone();
        st.dash_length = num(&spec.dash_length, cs.dash_length);
        st.dash_gap = num(&spec.dash_gap, cs.dash_gap);
        st.dot_gap = num(&spec.dot_gap, cs.dot_gap);
        st
    }

    /// The colour of a crescendo's lines: its own, the `cresc` group's or
    /// the `dynamics` group's.
    fn cresc_color(&self, spec: &CrescSpec) -> Option<String> {
        let own = spec.color.as_deref().and_then(Style::color);
        // `#dynamic(…)[<]` takes its defaults from the hairpins, `#cresc` from `cresc`.
        let group = if spec.word.is_empty() { None } else { Style::color(&self.st.cresc.color) };
        own.or(group).or_else(|| Style::color(&self.st.dynamics.color))
    }

    /// A hairpin of `#cresc(hairpin)`, `#dim(hairpin)` or `#dynamic(…)[<]`: dashed or
    /// dotted, in parentheses, coloured. `x` is its left end, right end and
    /// middle height; `open` its half openings at either end. It is broken
    /// round `texts`, at the same angle either side of them (Gould, p. 107).
    pub(super) fn draw_styled_hairpin(&self, c: &mut Canvas, spec: &CrescSpec, x: (f64, f64, f64), open: (f64, f64), shown: (bool, bool), texts: &[Piece]) {
        let (mut xa, mut xb, yc) = x;
        let (open_l, open_r) = open;
        let ours = !spec.word.is_empty();
        let style = spec.style.clone().unwrap_or_else(|| if ours { self.st.cresc.hairpin_style.clone() } else { "solid".into() });
        let t = spec.thickness.as_deref().and_then(|t| t.parse().ok()).unwrap_or(self.st.dynamics.hairpin_thickness);
        let parens = spec.parentheses.unwrap_or(ours && self.st.cresc.parentheses);
        // Parentheses go inside the hairpin's room, clear of the dynamics either side.
        if parens && xb - xa > 3.0 {
            if shown.0 {
                xa += 0.6;
            }
            if shown.1 {
                xb -= 0.6;
            }
        }
        let color = self.cresc_color(spec);
        let look = Look::plain(&style, t, None, self.cresc_dashes(spec));
        c.in_color(color, |c| {
            for (a, b) in line_parts(texts, xa, xb, self.st.dynamics.text_gap) {
                // (Without texts, the whole.)
                if !texts.is_empty() && b < a + 0.3 {
                    continue;
                }
                let at = |x: f64| open_l + (open_r - open_l) * (x - xa) / (xb - xa);
                let (oa, ob) = (if a == xa { open_l } else { at(a) }, if b == xb { open_r } else { at(b) });
                if style == "solid" {
                    c.line(a, yc - oa, b, yc - ob, t);
                    c.line(a, yc + oa, b, yc + ob, t);
                } else {
                    look.body(c, (a, yc - oa), (b, yc - ob));
                    look.body(c, (a, yc + oa), (b, yc + ob));
                }
            }
            if parens {
                let h = 2.0 * open_l.max(open_r) + 0.9;
                if shown.0 {
                    parenthesis(c, xa - 0.3, yc, h, true);
                }
                if shown.1 {
                    parenthesis(c, xb + 0.3, yc, h, false);
                }
            }
        });
    }

    /// x at time `t` within a span, in this system: between the events either
    /// side of it. `None` if it falls in another system.
    fn time_x(&self, plan: &SystemPlan, s: &Stretch, t: Frac) -> Option<f64> {
        let v = &self.s.staves[s.si].voices[s.vi];
        let k = (s.start..=s.end).rev().find(|&k| v.events[k].time <= t).unwrap_or(s.start);
        let e = &v.events[k];
        if !s.has(e.measure) {
            return None;
        }
        let x0 = if k == s.start { s.xa } else { self.ex(plan, s.si, s.vi, k) };
        let (x1, until) = if k == s.end {
            (s.xb, s.until)
        } else {
            let next = &v.events[k + 1];
            let x1 = if !s.has(next.measure) { s.x_end - 0.5 } else if k + 1 == s.end && s.until == next.time { s.xb } else { self.ex(plan, s.si, s.vi, k + 1) };
            (x1, next.time)
        };
        let dt = (until - e.time).f64();
        if dt <= 0.0 {
            return Some(x1);
        }
        Some(x0 + (x1 - x0) * ((t - e.time).f64() / dt).clamp(0.0, 1.0))
    }

    /// x at the fraction `f` of a span: of its length where it is all in this
    /// system, else of its time, so that what is there stays with its music.
    /// `None` if it falls in another system.
    pub(super) fn part_x(&self, plan: &SystemPlan, s: &Stretch, f: f64) -> Option<f64> {
        let v = &self.s.staves[s.si].voices[s.vi];
        let (ea, eb) = (&v.events[s.start], &v.events[s.end]);
        if s.has(ea.measure) && s.has(eb.measure) {
            return Some(s.xa + (s.xb - s.xa) * f);
        }
        let n = 10_000i64;
        self.time_x(plan, s, ea.time + (s.until - ea.time) * Frac::new((f * n as f64).round() as i64, n))
    }

    /// The texts along a span that fall in this system, centred on their places.
    pub(super) fn pieces_along(&self, plan: &SystemPlan, s: &Stretch, along: &[(f64, LineText)], width: &dyn Fn(&LineText) -> f64) -> Vec<Piece> {
        along.iter().filter_map(|(f, t)| Some(Piece { x: self.part_x(plan, s, *f)?, anchor: "middle", w: width(t), text: t.clone() })).collect()
    }

    /// The width of a text in the element `role`.
    pub(super) fn mark_text_width(&self, role: &str, scope: u32, t: &LineText, size: f64) -> f64 {
        let d = Text::line(role, scope, t, size);
        // (Markup is estimated in the upright style.)
        d.measured().map_or_else(|| d.estimate() * if t.markup { 1.12 } else { 1.0 }, |e| e.width)
    }

    /// The texts of hairpins that go outside them, drawn after the hairpins
    /// of a voice so that they clear them all. Returns how far down they
    /// reach.
    pub(super) fn draw_outside_texts(&self, c: &mut Canvas, at: (usize, usize), texts: Vec<OutsideTexts>) -> f64 {
        let mut reach = f64::NEG_INFINITY;
        for mut o in texts {
            let h = &self.s.staves[at.0].voices[at.1].hairpins[o.hi];
            let size = self.st.text.expression_size;
            settle(&mut o.pieces, o.bounds, 0.5);
            let over = o.pieces.last().map_or(0.0, |p| (p.right() - o.x_end).max(0.0));
            o.pieces.iter_mut().for_each(|p| p.x -= over);
            let (role, scope) = self.hairpin_role(at, h);
            let extent = |p: &Piece| Text::line(role, scope, &p.text, size).extent();
            let each = |f: &dyn Fn(&Piece) -> f64, pick: fn(f64, f64) -> f64, none: f64| o.pieces.iter().map(f).fold(none, pick);
            let y = if o.below {
                let over = each(&|p| c.bottom_over(p.left() - 0.2, p.right() + 0.2), f64::max, o.edge);
                over + 0.25 + each(&|p| extent(p).above, f64::max, 0.0)
            } else {
                let over = each(&|p| c.top_over(p.left() - 0.2, p.right() + 0.2), f64::min, o.edge);
                over - 0.25 - each(&|p| extent(p).below, f64::max, 0.0)
            };
            let (from, mark) = (c.boxes.len(), c.mark());
            for p in &o.pieces {
                if o.below {
                    reach = reach.max(y + extent(p).below);
                }
                c.markup_in(scope, p.x, y, &p.text.text, p.text.markup, size, p.anchor, "normal", role, "");
            }
            // It follows the hairpin, which has been moved already.
            let own = h.tweak.as_deref().map(|t| Tweak { dx: t.dx, color: t.color.clone(), opacity: t.opacity, hide: t.hide, ..Tweak::default() });
            c.adjust(&mark, own.as_ref(), None);
            c.link_to(from, (at.0, at.1, 0), Drawn::Hairpin(o.hi));
        }
        reach
    }

    /// The element of the texts of a hairpin, and the rules they are under.
    pub(super) fn hairpin_role(&self, (si, vi): (usize, usize), h: &Hairpin) -> (&'static str, u32) {
        match h.look.as_deref() {
            Some(l) => (if l.word.is_empty() { "dynamics" } else { "cresc" }, l.scope),
            None => ("dynamics", self.s.staves[si].voices[vi].events[h.start].scope),
        }
    }

    /// `#cresc` and `#dim` written out: *cresc.*, the texts along it and
    /// the line between them.
    pub(super) fn draw_cresc_text(&self, c: &mut Canvas, plan: &SystemPlan, h: &Hairpin, p: &CrescPlace) {
        let spec = h.look.as_deref().expect("a written-out crescendo has a look");
        let cs = &self.st.cresc;
        let size = self.st.text.expression_size;
        let gap = cs.text_gap;
        let width = |t: &LineText| self.mark_text_width("cresc", spec.scope, t, size);
        let CrescTexts { word, start, middle, end, spread, along } = CrescTexts::of(h, cs);

        // Where they go. A crescendo in one system spreads its texts evenly
        // along it; one across a break places them by time.
        let v = &self.s.staves[p.si].voices[p.vi];
        let eb = &v.events[h.end];
        let one_system = p.starts && p.ends;
        let stretch = Stretch { si: p.si, vi: p.vi, start: h.start, end: h.end, until: eb.time, xa: p.xa, xb: p.xb, x_end: p.x_end, m_first: p.m_first, m_last: p.m_last };
        // After a break, the word again in parentheses, if it fits before the end.
        let start_shown = if p.starts {
            start.clone()
        } else if cs.continuation_text {
            word.as_ref().map(continued).filter(|t| p.xa + width(t) + gap < p.xb)
        } else {
            None
        };
        let xb = p.xb.max(p.xa + start_shown.as_ref().map_or(0.0, &width) + 0.5);
        let mut pieces: Vec<Piece> = vec![];
        if let Some(t) = start_shown {
            pieces.push(Piece { x: p.xa, anchor: "start", w: width(&t), text: t });
        }
        let first_free = pieces.first().map_or(p.xa, |q| q.right() + gap);
        // The end text and the line keep clear of a dynamic at the end.
        let xb = if p.ends { xb - 0.3 } else { xb };
        let end_piece = end.filter(|_| p.ends).map(|t| Piece { x: xb, anchor: "end", w: width(&t), text: t });
        let last_free = end_piece.as_ref().map_or(xb, |q| q.left() - gap);
        let at = |f: f64| -> Option<f64> {
            if one_system {
                Some(first_free + (last_free - first_free).max(0.0) * f)
            } else {
                self.part_x(plan, &stretch, f)
            }
        };
        if let Some(t) = middle {
            let f = spec.middle_at.as_deref().and_then(|v| v.parse::<f64>().ok()).unwrap_or(cs.middle_at) / 100.0;
            // Of the whole length, from the start of the crescendo.
            let x = if one_system { Some(p.xa + (xb - p.xa) * f) } else { at(f) };
            if let Some(x) = x {
                pieces.push(Piece { x, anchor: "middle", w: width(&t), text: t });
            }
        }
        let n = spread.len();
        let lead = word.is_some();
        for (k, t) in spread.into_iter().enumerate() {
            // After the word, the words share the rest with a line after each;
            // with no word, the first starts the crescendo.
            let f = if lead { (k + 1) as f64 / (n + 1) as f64 } else { k as f64 / n as f64 };
            let f = if one_system && lead { k as f64 / n as f64 + 0.5 / n as f64 } else { f };
            if let Some(x) = at(f) {
                let anchor = if !lead && k == 0 { "start" } else { "middle" };
                pieces.push(Piece { x, anchor, w: width(&t), text: t });
            }
        }
        for mut q in self.pieces_along(plan, &stretch, &along, &width) {
            // Clear of the texts at the ends.
            q.x = q.x.min(last_free - q.w / 2.0).max(first_free + q.w / 2.0);
            pieces.push(q);
        }
        pieces.sort_by(|a, b| a.left().total_cmp(&b.left()));
        // Texts never touch: each one starts after the one before it.
        for i in 1..pieces.len() {
            let room = pieces[i - 1].right() + gap * 1.5;
            if pieces[i].left() < room {
                let d = room - pieces[i].left();
                pieces[i].x += d;
            }
        }
        if let Some(e) = end_piece {
            pieces.push(e);
        }

        let style = spec.style.clone().unwrap_or_else(|| cs.style.clone());
        let t = spec.thickness.as_deref().and_then(|t| t.parse().ok()).unwrap_or(cs.thickness);
        let look = Look::plain(&style, t, None, self.cresc_dashes(spec));
        let ty = p.yc + size * 0.35;
        let from = c.boxes.len();
        for q in &pieces {
            c.markup_in(spec.scope, q.x, ty, &q.text.text, q.text.markup, size, q.anchor, "normal", "cresc", "");
        }
        if style != "none" {
            // The line in the gaps between the texts, and after the last.
            let mut x = if p.starts { None } else { Some(p.xa) };
            let mut segs = vec![];
            for q in &pieces {
                let a = x.unwrap_or(f64::NAN);
                if !a.is_nan() {
                    segs.push((a, q.left() - gap));
                }
                x = Some(q.right() + gap);
            }
            let tail_end = pieces.last().filter(|q| q.anchor == "end" && p.ends).map(|_| None).unwrap_or(Some(xb));
            if let (Some(a), Some(b)) = (x.or(Some(p.xa)), tail_end) {
                segs.push((a, b));
            }
            c.in_color(self.cresc_color(spec), |c| {
                for (a, b) in segs {
                    if b > a + 0.4 {
                        look.body(c, (a, p.yc), (b, p.yc));
                    }
                }
            });
        }
        c.link_to(from, (p.si, p.vi, 0), Drawn::Hairpin(p.hi));
    }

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
            for (n, l) in v.lines.iter().enumerate().filter(|(_, l)| l.spec.notes == Some(true)) {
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
                let mark = c.mark();
                look.draw(c, (xa, ya), (xb, yb), starts, ends, toward);
                // Its texts: above (or below) the line at its start, middle and end.
                let size = self.st.text.expression_size;
                let LineTexts { start, end, along, repeat } = LineTexts::of(l);
                let mut texts = vec![(start, xa, ya, "start", starts), (l.spec.middle.clone(), (xa + xb) / 2.0, (ya + yb) / 2.0, "middle", true), (end, xb, yb, "end", ends)];
                let stretch = Stretch { si, vi, start: l.start, end: l.end, until: eb.time, xa, xb, x_end, m_first, m_last };
                for (f, t) in along {
                    if let Some(x) = self.part_x(plan, &stretch, f) {
                        texts.push((Some(t), x, ya + (yb - ya) * (x - xa) / (xb - xa), "middle", true));
                    }
                }
                if let Some(r) = &repeat {
                    let w = Text::line("line", l.spec.scope, &r.0, size).width();
                    texts.extend(repeated(r, w, (xa, xb)).into_iter().map(|p| (Some(p.text), p.x, ya + (yb - ya) * (p.x - xa) / (xb - xa), "middle", true)));
                }
                for (t, x, y, anchor, shown) in texts {
                    if let (Some(t), true) = (&t, shown) {
                        let e = Text::line("line", l.spec.scope, t, size).extent();
                        // (Over the whole of its width where the line is angled.)
                        let rise = if anchor == "middle" { ((yb - ya) / (xb - xa)).abs() * e.width / 2.0 } else { 0.0 };
                        let y = if top { y - rise } else { y + rise };
                        let dy = if top { -look.half_width() - ls.text_gap - e.lower(size) } else { look.half_width() + ls.text_gap + e.above };
                        c.markup_in(l.spec.scope, x, y + dy, &t.text, t.markup, size, anchor, "normal", "line", "");
                    }
                }
                c.adjust(&mark, l.tweak.as_deref(), None);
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
                let (lx, toward) = if vl.spec.right == Some(true) {
                    let head_right = sh.head_dx.iter().cloned().fold(0.0, f64::max) + sh.head_w;
                    (x + head_right + gap, (-1.0, 0.0))
                } else {
                    (x - sh.vline_left - gap, (1.0, 0.0))
                };
                let reach = 0.55 * k;
                let (top, bot) = (head_y(e, true) - reach, head_y(e, false) + reach);
                let look = Look::of_vertical(&vl.spec, ls);
                c.linked((si, vi, 0), Drawn::VLine(n), |c| {
                    c.tweaked(vl.tweak.as_deref(), None, |c| {
                        look.draw(c, (lx, top), (lx, bot), true, true, toward);
                        if let Some(t) = tweak::texts(vl.tweak.as_deref()) {
                            self.draw_vline_texts(c, t, e.scope, (lx, top, bot), vl.spec.right == Some(true));
                        }
                    })
                });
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
