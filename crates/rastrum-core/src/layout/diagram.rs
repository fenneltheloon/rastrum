//! Woodwind fingering diagrams (`#fingering-diagram`): a hand's holes in a
//! row, a line between the hands, and the keys that are pressed by name.
//!
//! Flutes have theirs along the staff and the rest of the woodwinds one hole
//! under the other, directly above or below the note (Gould, *Behind Bars*,
//! p. 258). The left thumb's hole and the thumbs' keys stand on the left, the
//! fingers' keys on the right.

use super::{staff_half_height, Engraver, SystemPlan};
use crate::diagrams::{Diagram, Hand};
use crate::fingering::{Finger, Side};
use crate::glyphs::glyph;
use crate::measure::Text;
use crate::model::{Dir, Event};
use crate::render::{Canvas, Drawn};
use crate::style::Style;
use crate::tweak::Tweak;

/// Room between the diagrams of two notes.
pub(super) const GAP: f64 = 0.6;

/// Lengths at `scale: 1`, in staff spaces.
const HOLE: f64 = 0.95;
const PITCH: f64 = 1.2;
/// From the last hole of the left hand to the first of the right.
const HANDS: f64 = 1.8;
const DIVIDER: f64 = 1.6;
/// From the left thumb's hole to the first of the fingers.
const THUMB: f64 = 1.5;
const STROKE: f64 = 0.13;
const TEXT: f64 = 1.35;
/// Height of capitals, as a share of the text size.
const CAP: f64 = 0.7;
const KEY_GAP: f64 = 0.35;
const WORD_GAP: f64 = 0.45;

const ROLE: &str = "fingering-diagram";

/// The diagrams on a note.
pub(super) fn diagrams(e: &Event) -> impl Iterator<Item = (&Finger, &Diagram)> {
    e.heads.iter().flat_map(|h| &h.fingers).filter_map(|f| Some((f, f.diagram.as_deref()?)))
}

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
    hole: f64,
    /// Middle of each hole.
    holes: Vec<(&'static str, f64, f64)>,
    /// Left end and baseline of each key's name.
    keys: Vec<(String, f64, f64)>,
    divider: [f64; 4],
    stroke: f64,
}

impl DiagramLayout {
    pub fn of(d: &Diagram, scope: u32, st: &Style) -> Self {
        let k = st.fingering_diagram.scale;
        let mut l = DiagramLayout { left: 0.0, right: 0.0, height: 0.0, scope, size: TEXT * k, hole: HOLE * k, holes: vec![], keys: vec![], divider: [0.0; 4], stroke: STROKE * k };
        if d.horizontal {
            l.along(d, k);
        } else {
            l.down(d, k);
        }
        l
    }

    fn width(&self, t: &str) -> f64 {
        Text::plain(ROLE, self.scope, t, self.size).width()
    }

    /// One hole under the other.
    fn down(&mut self, d: &Diagram, k: f64) {
        let half = HOLE * k / 2.0;
        (self.left, self.right) = (DIVIDER * k / 2.0, DIVIDER * k / 2.0);
        let mut y = half;
        for (n, hand) in [&d.left, &d.right].into_iter().enumerate() {
            let first = y;
            for h in &hand.holes {
                self.holes.push((h.glyph(), 0.0, y));
                y += PITCH * k;
            }
            let last = y - PITCH * k;
            let mut thumb = half + KEY_GAP * k;
            if let Some(h) = d.thumb.filter(|_| n == 0) {
                self.holes.push((h.glyph(), -THUMB * k, first));
                self.left = self.left.max(THUMB * k + half);
                thumb += THUMB * k;
            }
            let rows = hand.holes.len();
            // The thumb's keys from the top hole down; the fingers' end at
            // the hole of the finger nearest them, the lowest.
            for (names, left) in [(&hand.thumb_keys, true), (&hand.keys, false)] {
                let mut edge = if left { thumb } else { half + KEY_GAP * k };
                for column in names.chunks(rows) {
                    let w = column.iter().map(|t| self.width(t)).fold(0.0, f64::max);
                    let top = if left { first } else { last - (column.len() - 1) as f64 * PITCH * k };
                    for (i, t) in column.iter().enumerate() {
                        let x = if left { -edge - self.width(t) } else { edge };
                        self.keys.push((t.clone(), x, top + i as f64 * PITCH * k + self.size * CAP / 2.0));
                    }
                    let reach = if left { &mut self.left } else { &mut self.right };
                    *reach = reach.max(edge + w);
                    edge += w + WORD_GAP * k;
                }
            }
            if n == 0 {
                let mid = last + HANDS * k / 2.0;
                self.divider = [-DIVIDER * k / 2.0, mid, DIVIDER * k / 2.0, mid];
                y = last + HANDS * k;
            }
            self.height = last + half;
        }
    }

    /// Along the staff: each hand's thumb, holes and keys.
    fn along(&mut self, d: &Diagram, k: f64) {
        let half = HOLE * k / 2.0;
        let middle = DIVIDER * k / 2.0;
        self.height = DIVIDER * k;
        let base = middle + self.size * CAP / 2.0;
        let mut x = 0.0;
        for (n, hand) in [&d.left, &d.right].into_iter().enumerate() {
            let Hand { holes, keys, thumb_keys } = hand;
            for t in thumb_keys {
                self.keys.push((t.clone(), x, base));
                x += self.width(t) + KEY_GAP * k;
            }
            if let Some(h) = d.thumb.filter(|_| n == 0) {
                self.holes.push((h.glyph(), x + half, middle));
                x += THUMB * k;
            }
            for h in holes {
                self.holes.push((h.glyph(), x + half, middle));
                x += PITCH * k;
            }
            x -= (PITCH - HOLE) * k;
            for t in keys {
                x += KEY_GAP * k;
                self.keys.push((t.clone(), x, base));
                x += self.width(t);
            }
            if n == 0 {
                let side = (HANDS - HOLE) * k / 2.0;
                self.divider = [x + side, 0.0, x + side, self.height];
                x += 2.0 * side;
            }
        }
        // Centred on the note.
        let mid = x / 2.0;
        (self.left, self.right) = (mid, mid);
        self.holes.iter_mut().for_each(|h| h.1 -= mid);
        self.keys.iter_mut().for_each(|t| t.1 -= mid);
        self.divider[0] -= mid;
        self.divider[2] -= mid;
    }

    /// Draw it centred on `x`, its top at `y`.
    pub fn draw(&self, c: &mut Canvas, x: f64, y: f64) {
        for (name, hx, hy) in &self.holes {
            let g = glyph(name);
            let sc = self.hole / g.width();
            let (mx, my) = ((g.bbox[0] + g.bbox[2]) / 2.0, (g.bbox[1] + g.bbox[3]) / 2.0);
            c.glyph_scaled(name, x + hx - mx * sc, y + hy + my * sc, sc, sc);
        }
        let [x1, y1, x2, y2] = self.divider;
        c.line(x + x1, y + y1, x + x2, y + y2, self.stroke);
        for (t, tx, ty) in &self.keys {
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
