//! Woodwind fingering diagrams (`#fingering-diagram`): the holes and keys of
//! the instrument in their places, filled where they are pressed.
//!
//! Flutes have theirs along the staff and the rest of the woodwinds one hole
//! under the other, directly above or below the note (Gould, *Behind Bars*,
//! p. 258). A vertical diagram is the horizontal one turned a quarter to the
//! right, so what lies above the holes of the one is on the right in the other.

use super::{staff_half_height, Engraver, SystemPlan};
use crate::diagrams::{Diagram, Hole, Item, Shape};
use crate::fingering::{Finger, Side};
use crate::measure::Text;
use crate::model::{Dir, Event};
use crate::render::{Canvas, Drawn};
use crate::style::Style;
use crate::tweak::Tweak;

/// Room between the diagrams of two notes.
pub(super) const GAP: f64 = 0.6;

/// A staff space at `scale: 1` in the units of [`Shape`], where a hole is 10
/// wide.
const UNIT: f64 = 0.095;
/// From the middle of a hole to that of the next.
const PITCH: f64 = 12.0;
const RADIUS: f64 = 5.0;
/// How far the thumb's hole is below the others.
const THUMB: f64 = 7.0;
/// Room on each side of a group of keys, and of the line between the hands.
const PAD: f64 = 1.2;
const DIVIDER_PAD: f64 = 2.2;
/// Half the length of that line.
const DIVIDER: f64 = 8.0;
const STROKE: f64 = 1.1;
/// The size of a name in staff spaces, and the height of its capitals as a
/// share of that.
const TEXT: f64 = 1.35;
const CAP: f64 = 0.7;

const ROLE: &str = "fingering-diagram";

/// The diagrams on a note.
pub(super) fn diagrams(e: &Event) -> impl Iterator<Item = (&Finger, &Diagram)> {
    e.heads.iter().flat_map(|h| &h.fingers).filter_map(|f| Some((f, f.diagram.as_deref()?)))
}

type Pt = (f64, f64);

/// Where everything in a diagram goes, from the point it is centred on the
/// note by: the column of holes, or the middle of a horizontal diagram. Its
/// top is at 0.
pub(super) struct DiagramLayout {
    /// How far it reaches left and right of that point.
    pub left: f64,
    pub right: f64,
    pub height: f64,
    scope: u32,
    size: f64,
    stroke: f64,
    /// Filled outlines.
    fills: Vec<Vec<Pt>>,
    /// Circles: middle, radius of the middle of the line, and its width.
    circles: Vec<(Pt, f64, f64)>,
    /// Left end and baseline of each name.
    names: Vec<(String, Pt)>,
    divider: [Pt; 2],
}

/// Points along a shape's outline.
fn outline(s: Shape) -> Vec<Pt> {
    match s {
        Shape::Lines(p) => p.to_vec(),
        Shape::Curve(p) => {
            // A Catmull-Rom spline through them.
            const STEPS: usize = 4;
            let n = p.len();
            let mut out = Vec::with_capacity(n * STEPS);
            for i in 0..n {
                let [a, b, c, d] = [p[(i + n - 1) % n], p[i], p[(i + 1) % n], p[(i + 2) % n]];
                for s in 0..STEPS {
                    let t = s as f64 / STEPS as f64;
                    let at = |a: f64, b: f64, c: f64, d: f64| b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
                    out.push((at(a.0, b.0, c.0, d.0), at(a.1, b.1, c.1, d.1)));
                }
            }
            out
        }
        Shape::Oval(x, y, rx, ry) => arc((x, y), rx, ry, 0.0, 1.0),
        Shape::Name => vec![],
    }
}

/// Points of an ellipse, from one share of a turn to another, clockwise from
/// the right.
fn arc((x, y): Pt, rx: f64, ry: f64, from: f64, to: f64) -> Vec<Pt> {
    let n = ((to - from) * 24.0).ceil().max(6.0) as usize;
    let whole = to - from >= 1.0;
    (0..if whole { n } else { n + 1 })
        .map(|i| {
            let a = (from + (to - from) * i as f64 / n as f64) * std::f64::consts::TAU;
            (x + rx * a.cos(), y + ry * a.sin())
        })
        .collect()
}

/// The line round an outline, inside it, as one polygon: the outline and back
/// along a smaller one.
fn ring(p: &[Pt], w: f64) -> Vec<Pt> {
    let n = p.len();
    let area: f64 = (0..n).map(|i| p[i].0 * p[(i + 1) % n].1 - p[(i + 1) % n].0 * p[i].1).sum();
    let inner = |i: usize| {
        let (a, b) = (p[(i + n - 1) % n], p[(i + 1) % n]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let k = w * area.signum() / dx.hypot(dy).max(1e-9);
        (p[i].0 - dy * k, p[i].1 + dx * k)
    };
    (0..=n).map(|i| p[i % n]).chain((0..=n).rev().map(|i| inner(i % n))).collect()
}

impl DiagramLayout {
    pub fn of(d: &Diagram, scope: u32, st: &Style) -> Self {
        let k = st.fingering_diagram.scale;
        let u = UNIT * k;
        let size = TEXT * k;
        let mut l = DiagramLayout { left: 0.0, right: 0.0, height: 0.0, scope, size, stroke: STROKE * u, fills: vec![], circles: vec![], names: vec![], divider: [(0.0, 0.0); 2] };
        // As a horizontal diagram first, in units, the holes along y = 0.
        let mut x = 0.0;
        // Room for a name beside a vertical one: right of all that the hand
        // has there.
        let mut hand_top: f64 = -RADIUS;
        let mut names: Vec<(String, f64, f64)> = vec![];
        for item in &d.items {
            match item {
                Item::Hole(h) => {
                    let plate = l.hole((x + PITCH / 2.0, 0.0), RADIUS, *h);
                    x += PITCH + plate;
                }
                Item::Thumb(h) => {
                    let n = l.fills.len();
                    l.hole((x + PITCH / 2.0, THUMB), RADIUS, *h);
                    // A half hole is covered from the thumb's side.
                    l.fills[n..].iter_mut().flatten().for_each(|p| p.1 = 2.0 * THUMB - p.1);
                    x += PITCH;
                }
                Item::Pair(h) => {
                    // `1/` is the lower of the two.
                    let (upper, lower) = match h {
                        Hole::Part(_) => (Hole::Open, Hole::Closed),
                        h => (*h, *h),
                    };
                    l.hole((x + 8.0, -4.2), 3.4, upper);
                    l.hole((x + 4.0, 4.2), 3.4, lower);
                    x += PITCH;
                }
                Item::Keys(keys, beside) => {
                    let outlines: Vec<Vec<Pt>> = keys.iter().map(|k| outline(k.shape)).collect();
                    let xs = || outlines.iter().flatten().map(|p| p.0);
                    let (from, to) = (xs().fold(f64::MAX, f64::min), xs().fold(f64::MIN, f64::max));
                    let dx = if *beside { x + (PITCH - to - from) / 2.0 } else { x + PAD - from };
                    for (key, o) in keys.iter().zip(outlines) {
                        let o: Vec<Pt> = o.into_iter().map(|p| (p.0 + dx, p.1)).collect();
                        hand_top = o.iter().map(|p| p.1).fold(hand_top, f64::min);
                        l.fills.push(if key.down { o } else { ring(&o, STROKE) });
                    }
                    if !beside {
                        x += to - from + 2.0 * PAD;
                    }
                }
                Item::Name(t) => {
                    let w = Text::plain(ROLE, scope, t, size).width() / u;
                    let cap = size * CAP / u;
                    if d.horizontal {
                        x += PAD;
                        names.push((t.clone(), x, cap / 2.0));
                        x += w + PAD;
                    } else {
                        // Beside the last hole, further out for each one.
                        hand_top -= 2.0 * PAD;
                        names.push((t.clone(), -hand_top, x - PITCH / 2.0 + cap / 2.0));
                        hand_top -= w;
                    }
                }
                Item::Hands => {
                    x += DIVIDER_PAD;
                    l.divider = [(x, -DIVIDER), (x, DIVIDER)];
                    x += DIVIDER_PAD;
                    hand_top = -RADIUS;
                }
            }
        }
        // Turned if it is vertical, then moved and scaled to staff spaces.
        let turn = |p: Pt| if d.horizontal { p } else { (-p.1, p.0) };
        l.fills.iter_mut().flatten().for_each(|p| *p = turn(*p));
        l.circles.iter_mut().for_each(|c| c.0 = turn(c.0));
        l.divider = l.divider.map(turn);
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut grow = |p: Pt, r: f64| b = [b[0].min(p.0 - r), b[1].min(p.1 - r), b[2].max(p.0 + r), b[3].max(p.1 + r)];
        l.fills.iter().flatten().for_each(|p| grow(*p, 0.0));
        l.circles.iter().for_each(|c| grow(c.0, c.1 + c.2 / 2.0));
        l.divider.iter().for_each(|p| grow(*p, 0.0));
        for (t, x, y) in &names {
            grow((*x, *y), 0.0);
            grow((x + Text::plain(ROLE, scope, t, size).width() / u, y - size * CAP / u), 0.0);
        }
        let mid = if d.horizontal { (b[0] + b[2]) / 2.0 } else { 0.0 };
        let place = |p: Pt| ((p.0 - mid) * u, (p.1 - b[1]) * u);
        l.fills.iter_mut().flatten().for_each(|p| *p = place(*p));
        l.circles.iter_mut().for_each(|c| *c = (place(c.0), c.1 * u, c.2 * u));
        l.divider = l.divider.map(place);
        l.names = names.into_iter().map(|(t, x, y)| (t, place((x, y)))).collect();
        (l.left, l.right, l.height) = ((mid - b[0]) * u, (b[2] - mid) * u, (b[3] - b[1]) * u);
        l
    }

    /// A hole, and how much longer it makes the instrument.
    fn hole(&mut self, at: Pt, r: f64, h: Hole) -> f64 {
        let line = (at, r - STROKE / 2.0, STROKE);
        match h {
            Hole::Open => self.circles.push(line),
            Hole::Closed => self.circles.push((at, r / 2.0, r)),
            Hole::Ring => self.circles.push((at, r * 0.75, r * 0.5)),
            Hole::Part(quarters) => {
                self.circles.push(line);
                // From the side away from the thumb.
                let half = match quarters {
                    1 => 0.185,
                    2 => 0.25,
                    _ => 0.315,
                };
                self.fills.push(arc(at, r, r, 0.75 - half, 0.75 + half));
            }
            Hole::Plate => {
                self.circles.push(line);
                let mut p = arc((at.0 + 1.0, at.1), r + 2.2, r - 0.6, -0.17, 0.17);
                p.extend(arc(at, r + 0.9, r + 0.9, -0.13, 0.13).into_iter().rev());
                self.fills.push(p);
                return 3.0;
            }
        }
        0.0
    }

    /// Draw it centred on `x`, its top at `y`.
    pub fn draw(&self, c: &mut Canvas, x: f64, y: f64) {
        for p in &self.fills {
            c.poly(p.iter().map(|p| (x + p.0, y + p.1)).collect());
        }
        for ((cx, cy), r, w) in &self.circles {
            c.stroke_ellipse(x + cx, y + cy, *r, *r, *w);
        }
        let [a, b] = self.divider;
        c.line(x + a.0, y + a.1, x + b.0, y + b.1, self.stroke);
        for (t, (tx, ty)) in &self.names {
            c.text_in(self.scope, x + tx, y + ty, t.clone(), self.size, "start", "normal", ROLE);
        }
    }
}

impl Engraver<'_> {
    /// Whether a diagram goes below the staff: where it is written to go, and
    /// otherwise below for the lower of several voices.
    pub(super) fn diagram_below(&self, si: usize, vi: usize, ei: usize, f: &Finger) -> bool {
        if self.shapes[si][vi][ei].shared && !f.forced {
            self.stem_dir_for(si, &self.s.staves[si].voices[vi].events[ei], vi, true) == Dir::Down
        } else {
            f.side == Side::Below
        }
    }

    /// Draw a staff's fingering diagrams, those of a system in one line
    /// above it and one below, clear of the notes.
    pub(super) fn draw_diagrams(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize) {
        let st = &self.s.staves[si];
        let half = staff_half_height(st);
        let gap = self.st.fingering_diagram.gap;
        for below in [false, true] {
            let mut found = vec![];
            for (vi, v) in st.voices.iter().enumerate() {
                for (ei, e) in v.events.iter().enumerate().filter(|(_, e)| (m_first..=m_last).contains(&e.measure)) {
                    let mid = self.ex(plan, si, vi, ei) + self.shapes[si][vi][ei].head_w / 2.0;
                    // Several on one note go outwards.
                    let mut out = 0.0;
                    for (f, d) in diagrams(e).filter(|(f, _)| self.diagram_below(si, vi, ei, f) == below) {
                        let l = DiagramLayout::of(d, f.scope, self.st);
                        let h = l.height;
                        found.push(((si, vi, ei), f, l, mid, out));
                        out += h + GAP;
                    }
                }
            }
            // The edge of the music under all of them.
            let edges = found.iter().map(|(_, _, l, x, _)| if below { c.bottom_over(x - l.left, x + l.right) } else { -c.top_over(x - l.left, x + l.right) });
            let edge = edges.fold(half, f64::max) + gap;
            for (at, f, l, x, out) in &found {
                let near = edge + out;
                let (y, anchor) = if below { (near, near) } else { (-near - l.height, -near) };
                let own: Option<&Tweak> = f.tweak.as_deref();
                c.linked(*at, Drawn::Event, |c| c.tweaked(own, Some((*x, anchor)), |c| l.draw(c, *x, y)));
            }
        }
    }
}
