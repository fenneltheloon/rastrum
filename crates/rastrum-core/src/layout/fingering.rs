//! Fingerings, string numbers and their kin on noteheads.
//!
//! Above and below, a fingering sits close to the note: beyond the notehead
//! (or the stem end, on the stem side) and any staccato or tenuto, inside
//! slurs, and below fermatas and ornaments. A chord's fingerings stack, the
//! highest note's at the top. Fingerings to the left of the note (the fretted
//! convention) stand in a column left of the accidentals and widen the note's
//! space like an accidental.

use super::{markup_style, Engraver, Shape, SystemPlan};
use crate::fingering::{Finger, Part, Side};
use crate::glyphs::glyph;
use crate::model::{Dir, Event};
use crate::render::{markup_plain, text_width, Canvas, Drawn};
use crate::tweak;

/// One piece of a fingering row: text or a glyph, and its width.
enum Piece {
    Text(String),
    Glyph(&'static str, f64),
    /// Text over a line.
    Ruled(String),
    /// Text in a ring.
    Ringed(String),
}

/// Room between a shift line and the fingerings beside it, and half the
/// height it rises or falls by.
const SHIFT_GAP: f64 = 0.2;
const SHIFT_LEAN: f64 = 0.35;
/// The longest line from one fingering to the next with `shift: auto`.
const SHIFT_NEAR: f64 = 4.5;

/// Room between a fingering and an accidental that it stands over.
const ACC_GAP: f64 = 0.1;

/// Room between a finger and the line under it (the counter-bass row).
const RULE_GAP: f64 = 0.22;

/// The size of a finger beside a fret number, as a share of the usual one, and
/// its distance from the number.
const TAB_SCALE: f64 = 0.7;
const TAB_GAP: f64 = 0.12;

/// Cap height of fingering digits, as a share of the text size.
const CAP: f64 = 0.72;

/// It stands beside the fret number on a tab staff.
fn beside(f: &Finger) -> bool {
    matches!(f.side, Side::Left | Side::Right) && f.diagram.is_none()
}

impl Engraver<'_> {
    /// Text size of a fingering.
    fn finger_size(&self, f: &Finger) -> f64 {
        let base = self.st.fingering.size * tweak::size(&f.tweak);
        match &f.markup {
            Some(m) => self.markup_size(m, base),
            None => base,
        }
    }

    /// Scale of a fingering glyph (thumb position, toe, heel): as tall as a digit.
    fn finger_glyph_scale(name: &str, size: f64) -> f64 {
        let g = glyph(name);
        let h = (g.bbox[3] - g.bbox[1]).max(0.1);
        (size * CAP * 1.15 / h).min(1.4)
    }

    /// The rows of a fingering: one row, or one per valve for stacked valves.
    fn finger_rows(&self, f: &Finger, size: f64) -> Vec<Vec<Piece>> {
        let (open, close) = if self.st.fingering.editorial == "brackets" { ("[", "]") } else { ("(", ")") };
        let wrap = |t: String| if f.editorial { format!("{open}{t}{close}") } else { t };
        if let Some(m) = &f.markup {
            let t = if m.markup { markup_plain(&m.text) } else { m.text.clone() };
            return vec![vec![Piece::Text(wrap(t))]];
        }
        if f.stacked {
            let digits: String = f.parts.iter().map(|p| if let Part::Text(t) = p { t.clone() } else { String::new() }).collect();
            return digits.chars().filter(|c| c.is_ascii_digit()).map(|c| vec![Piece::Text(c.to_string())]).collect();
        }
        // A hole and its breath are one sign, so parentheses go round all of it.
        let whole = f.tight && f.editorial;
        let dash = self.st.fingering.substitution == "dash";
        let mut row = vec![];
        let all_text = f.parts.iter().all(|p| matches!(p, Part::Text(_)));
        if dash && all_text && f.parts.len() > 1 {
            let t = f.parts.iter().map(|p| if let Part::Text(t) = p { t.clone() } else { String::new() }).collect::<Vec<_>>().join("–");
            return vec![vec![Piece::Text(wrap(t))]];
        }
        if whole {
            row.push(Piece::Text(open.into()));
        }
        for (i, p) in f.parts.iter().enumerate() {
            match p {
                Part::Text(t) if whole => row.push(Piece::Text(t.clone())),
                Part::Ruled(t) => row.push(Piece::Ruled(t.clone())),
                Part::Ringed(t) => row.push(Piece::Ringed(t.clone())),
                Part::Text(t) => {
                    let mut t = t.clone();
                    if f.editorial && i == 0 {
                        t = format!("{open}{t}");
                    }
                    if f.editorial && i + 1 == f.parts.len() {
                        t.push_str(close);
                    }
                    row.push(Piece::Text(t));
                }
                Part::Glyph(g) => {
                    let sc = Self::finger_glyph_scale(g, size);
                    row.push(Piece::Glyph(g, sc));
                }
            }
        }
        if whole {
            row.push(Piece::Text(close.into()));
        }
        vec![row]
    }

    fn piece_width(p: &Piece, size: f64) -> f64 {
        match p {
            Piece::Text(t) | Piece::Ruled(t) => text_width(t, size, false),
            Piece::Ringed(t) => (text_width(t, size, false) + 0.3).max(size * 1.24) + 0.1,
            Piece::Glyph(g, sc) => glyph(g).width() * sc,
        }
    }

    /// Gap between the pieces of a substitution, or of one sign.
    fn sub_gap(f: &Finger, size: f64) -> f64 {
        if f.tight { 0.08 * size } else { 0.45 * size }
    }

    fn row_width(f: &Finger, row: &[Piece], size: f64) -> f64 {
        let w: f64 = row.iter().map(|p| Self::piece_width(p, size)).sum();
        w + Self::sub_gap(f, size) * row.len().saturating_sub(1) as f64
    }

    /// Height of one row (a circled number is taller).
    fn row_height(f: &Finger, size: f64) -> f64 {
        if Self::ringed(f) {
            size * 1.24 + 0.1
        } else {
            size * CAP + Self::foot(f)
        }
    }

    /// It has a number in a ring, which reaches round the text.
    fn ringed(f: &Finger) -> bool {
        f.circled || f.parts.iter().any(|p| matches!(p, Part::Ringed(_)))
    }

    /// How far it reaches below its baseline: the line under a finger.
    fn foot(f: &Finger) -> f64 {
        if f.parts.iter().any(|p| matches!(p, Part::Ruled(_))) { RULE_GAP + 0.05 } else { 0.0 }
    }

    /// Width and height of a fingering.
    pub(super) fn finger_extent(&self, f: &Finger) -> (f64, f64) {
        let size = self.finger_size(f);
        let rows = self.finger_rows(f, size);
        let w = rows.iter().map(|r| Self::row_width(f, r, size)).fold(0.0, f64::max);
        let n = rows.len() as f64;
        let h = Self::row_height(f, size) * n + 0.15 * size * (n - 1.0).max(0.0);
        let w = if f.circled { w.max(size * 1.24) } else { w };
        (w, h)
    }

    /// Width of the column of fingerings left of a note (0 if none).
    pub(super) fn finger_left_width(&self, e: &Event) -> f64 {
        e.heads
            .iter()
            .flat_map(|h| h.fingers.iter().filter(|f| f.side == Side::Left && f.diagram.is_none()))
            .map(|f| self.finger_extent(f).0 + if f.shift.is_some() { self.st.fingering.shift_length + SHIFT_GAP } else { 0.0 })
            .fold(0.0, f64::max)
    }

    /// Width of the column of fingerings right of a note (0 if none).
    pub(super) fn finger_right_width(&self, e: &Event) -> f64 {
        e.heads
            .iter()
            .flat_map(|h| h.fingers.iter().filter(|f| f.side == Side::Right && f.diagram.is_none()))
            .map(|f| self.finger_extent(f).0)
            .fold(0.0, f64::max)
    }

    /// How far the lines before the fingerings over and under a note reach to
    /// the left of its middle (0 if none).
    pub(super) fn shift_room(&self, e: &Event) -> f64 {
        let fingers = e.heads.iter().flat_map(|h| &h.fingers).filter(|f| f.shift.is_some() && !matches!(f.side, Side::Left));
        fingers.map(|f| self.finger_extent(f).0 / 2.0 + SHIFT_GAP + self.st.fingering.shift_length).fold(0.0, f64::max)
    }

    /// Draw the lines of a staff's shifts and guide fingers: from the
    /// fingering before, where that is near, and otherwise a short one that
    /// leans the way the pitch goes.
    pub(super) fn draw_shifts(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize) {
        let st = &self.st.fingering;
        let at = self.finger_at.borrow();
        for (vi, v) in self.s.staves[si].voices.iter().enumerate() {
            let shown = |ei: usize| (m_first..=m_last).contains(&v.events[ei].measure);
            for (ei, e) in v.events.iter().enumerate().filter(|(ei, _)| shown(*ei)) {
                for (hi, h) in e.heads.iter().enumerate() {
                    for (fi, f) in h.fingers.iter().enumerate() {
                        let (Some(shift), Some(&[x, _, y])) = (f.shift, at.get(&((si, vi, ei), hi, fi))) else { continue };
                        let end = x - SHIFT_GAP;
                        let rise = f64::from(shift.rise);
                        let before = shift.from.filter(|_| st.shift != "short" && ei > 0 && shown(ei - 1)).and_then(|(hj, fj)| {
                            let &[_, right, y0] = at.get(&((si, vi, ei - 1), hj, fj))?;
                            let old = v.events[ei - 1].heads.get(hj)?.fingers.get(fj)?;
                            // A fingering left of its note: from the other
                            // side of the note.
                            let x0 = if old.side == Side::Left {
                                let sh = &self.shapes[si][vi][ei - 1];
                                let head = sh.head_dx.iter().fold(0.0, |a: f64, b| a.max(*b)) + sh.head_w;
                                let dots = if v.events[ei - 1].dots > 0 { sh.dot_x + 0.5 * v.events[ei - 1].dots as f64 } else { 0.0 };
                                self.ex(plan, si, vi, ei - 1) + head.max(dots)
                            } else {
                                right
                            };
                            let (x0, room) = (x0 + SHIFT_GAP, end - x0 - SHIFT_GAP);
                            let near = st.shift == "line" || room <= SHIFT_NEAR;
                            // Level fingerings make it lean; one that would
                            // go against the pitch says the wrong thing.
                            let up = y0 - y;
                            let lean = if up.abs() < 2.0 * SHIFT_LEAN { SHIFT_LEAN * rise } else { 0.0 };
                            (room >= 0.5 && near && (lean != 0.0 || up * rise >= 0.0)).then(|| if lean == 0.0 { ((x0, y0), (end, y)) } else { ((x0, y + lean), (end, y - lean)) })
                        });
                        let (a, b) = before.unwrap_or(((end - st.shift_length, y + SHIFT_LEAN * rise), (end, y - SHIFT_LEAN * rise)));
                        c.linked((si, vi, ei), Drawn::Event, |c| c.line(a.0, a.1, b.0, b.1, st.shift_thickness));
                    }
                }
            }
        }
    }

    /// Room for the fingers beside an event's fret numbers (0 if none),
    /// outside the enclosure of a long note.
    pub(super) fn tab_finger_width(&self, e: &Event) -> f64 {
        let w = e.heads.iter().flat_map(|h| &h.fingers).filter(|f| beside(f)).map(|f| self.finger_extent(f).0).fold(0.0, f64::max);
        if w > 0.0 { w * TAB_SCALE + TAB_GAP + self.tab_enclosure_room(e) } else { 0.0 }
    }

    /// Draw the fingers of a note on a tab staff without notation: those
    /// beside the fret numbers, whose left edge is `left`, in the space above
    /// their string, where they do not read as part of the number; the others
    /// beyond everything drawn there. `lower` is a voice under another.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_tab_fingers(&self, c: &mut Canvas, si: usize, e: &Event, cx: f64, left: f64, half: f64, lower: bool) {
        for h in &e.heads {
            let mut x = left - TAB_GAP;
            for f in h.fingers.iter().filter(|f| beside(f)) {
                let size = self.finger_size(f) * TAB_SCALE;
                let y = self.tab_y(si, h) - 0.2 - Self::foot(f);
                if let Some(row) = self.finger_rows(f, size).first() {
                    let w = Self::row_width(f, row, size);
                    c.tweaked(tweak::rest(&f.tweak).as_ref(), Some((x, y)), |c| self.draw_finger_row(c, f, row, x - w / 2.0, y, size, true));
                    x -= w + TAB_GAP;
                }
            }
        }
        let side_of = |f: &Finger| if lower && f.role == "pluck" && !f.forced { Side::Below } else { f.side };
        let (gap, stack_gap) = (self.st.fingering.gap, self.st.fingering.stack_gap);
        for up in [true, false] {
            let side = if up { Side::Above } else { Side::Below };
            let mut fingers: Vec<&Finger> = e.heads.iter().flat_map(|h| &h.fingers).filter(|f| f.diagram.is_none() && side_of(f) == side).collect();
            // The highest note's on top, and the left hand nearest the staff.
            if !up {
                fingers.reverse();
            }
            fingers.sort_by_key(|f| f.role == "pluck");
            let reach = fingers.iter().map(|f| self.finger_extent(f).0 / 2.0).fold(0.0, f64::max);
            let mut edge = if up { c.top_over(cx - reach, cx + reach).min(-half) - gap } else { c.bottom_over(cx - reach, cx + reach).max(half) + gap };
            for f in fingers {
                edge = self.draw_finger_at(c, f, cx, edge, up) + if up { -stack_gap } else { stack_gap };
            }
        }
    }

    /// Draw one row of a fingering, centred on `cx`, its baseline at `y`.
    #[allow(clippy::too_many_arguments)]
    fn draw_finger_row(&self, c: &mut Canvas, f: &Finger, row: &[Piece], cx: f64, y: f64, size: f64, arc_above: bool) {
        let role = f.role;
        if let Some(m) = &f.markup {
            let style = markup_style(m);
            c.markup_in(f.scope, cx, y, &m.text, m.markup, size, "middle", style, role, &m.args);
            return;
        }
        if f.circled {
            if let Some(Piece::Text(t)) = row.first() {
                c.enclosed_text(f.scope, cx, y, t.clone(), size, "middle", "normal", role, "circle", 0.1, 0.1);
            }
            return;
        }
        let w = Self::row_width(f, row, size);
        let mut x = cx - w / 2.0;
        let mut centres = vec![];
        for p in row {
            let pw = Self::piece_width(p, size);
            match p {
                Piece::Text(t) => c.text_in(f.scope, x + pw / 2.0, y, t.clone(), size, "middle", "normal", role),
                Piece::Ruled(t) => {
                    c.text_in(f.scope, x + pw / 2.0, y, t.clone(), size, "middle", "normal", role);
                    c.line(x, y + RULE_GAP, x + pw, y + RULE_GAP, 0.1);
                }
                Piece::Ringed(t) => c.enclosed_text(f.scope, x + pw / 2.0, y, t.clone(), size, "middle", "normal", role, "circle", 0.1, 0.1),
                Piece::Glyph(g, sc) => {
                    let gd = glyph(g);
                    // Bottom of the glyph on the baseline.
                    let gy = y + gd.bbox[1] * sc;
                    c.glyph_scaled(g, x - gd.bbox[0] * sc, gy, *sc, *sc);
                }
            }
            centres.push(x + pw / 2.0);
            x += pw + Self::sub_gap(f, size);
        }
        // A substitution's fingers joined by a small arc.
        if row.len() > 1 && !f.tight && f.markup.is_none() {
            let (x1, x2) = (centres[0], centres[centres.len() - 1]);
            let (yy, h) = if arc_above { (y - size * CAP - 0.15, -0.45) } else { (y + 0.2, 0.45) };
            c.curve(x1, yy, x2, yy, h, 0.09, 0.03);
        }
    }

    /// Draw a fingering with its near edge at `edge`, going up (`up`) or
    /// down; returns its far edge.
    fn draw_finger_at(&self, c: &mut Canvas, f: &Finger, cx: f64, edge: f64, up: bool) -> f64 {
        let size = self.finger_size(f);
        let rows = self.finger_rows(f, size);
        let rh = Self::row_height(f, size);
        let step = rh + 0.15 * size;
        let mut near = edge;
        let mark = c.mark();
        // Stacked valves: the first valve nearest the note going down, the
        // last nearest the note going up; rows are listed from the top.
        let order: Vec<&Vec<Piece>> = if up { rows.iter().rev().collect() } else { rows.iter().collect() };
        for row in order {
            let baseline = if Self::ringed(f) {
                // The circle's centre is `cy` above the baseline, `ry` its radius.
                let (cy, ry) = (size * 0.33, size * 0.62);
                if up { near - ry - 0.05 + cy } else { near + ry + 0.05 + cy }
            } else if up {
                near - 0.02 - Self::foot(f)
            } else {
                near + rh - Self::foot(f)
            };
            self.draw_finger_row(c, f, row, cx, baseline, size, up);
            near += if up { -step } else { step };
        }
        c.adjust(&mark, tweak::rest(&f.tweak).as_ref(), Some((cx, edge)));
        near - if up { -0.15 * size } else { 0.15 * size }
    }

    /// Draw the fingerings of a note. `above` and `below` are where the
    /// marks may start on each side (beyond the notehead, stem and close
    /// articulations); returns the outer edges reached above and below.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_fingers(&self, c: &mut Canvas, x: f64, w: f64, e: &Event, sh: &Shape, multi: bool, above: f64, below: f64) -> (f64, f64) {
        let gap = self.st.fingering.gap;
        let stack_gap = self.st.fingering.stack_gap;
        let (mut top, mut bottom) = (above - gap + stack_gap, below + gap - stack_gap);
        let (top0, bottom0) = (top, bottom);
        let cx = x + w / 2.0;
        // In a staff of several voices, unforced marks go to the stem side.
        let side_of = |f: &Finger| -> Side {
            match f.side {
                Side::Above | Side::Below if multi && !f.forced => {
                    if sh.stem == Some(Dir::Down) {
                        Side::Below
                    } else {
                        Side::Above
                    }
                }
                s => s,
            }
        };
        // A wide one (`x2`, `4 3`) that would run into an accidental starts
        // beyond it: the reach of the accidentals under it, above and below.
        let asc = self.st.notes.accidental_scale * Self::k(e);
        let clear = |f: &Finger| {
            let left = cx - self.finger_extent(f).0 / 2.0;
            let accs = e.heads.iter().zip(&sh.acc_dx).filter_map(|(h, dx)| Some((h, x + (*dx)?, glyph(super::acc_glyph(h.accidental?)))));
            accs.filter(|(_, ax, g)| ax + g.width() * asc > left - 0.25).fold((f64::INFINITY, f64::NEG_INFINITY), |(t, b), (h, _, g)| {
                let y = super::ypos(h.pos);
                (t.min(y - g.bbox[3] * asc - ACC_GAP), b.max(y - g.bbox[1] * asc + ACC_GAP))
            })
        };
        // Above: from the lowest note up, so the highest note's are on top.
        let note = |hi: usize, fi: usize, f: &Finger, x: f64, y: f64| {
            let w = self.finger_extent(f).0;
            self.finger_at.borrow_mut().insert((self.cur.get(), hi, fi), [x - w / 2.0, x + w / 2.0, y]);
        };
        for (hi, h) in e.heads.iter().enumerate() {
            for (fi, f) in h.fingers.iter().enumerate().filter(|(_, f)| f.diagram.is_none() && side_of(f) == Side::Above) {
                let edge = (top - stack_gap).min(clear(f).0);
                top = self.draw_finger_at(c, f, cx, edge, true);
                note(hi, fi, f, cx, (edge + top) / 2.0);
            }
        }
        for (hi, h) in e.heads.iter().enumerate().rev() {
            for (fi, f) in h.fingers.iter().enumerate().filter(|(_, f)| f.diagram.is_none() && side_of(f) == Side::Below) {
                let edge = (bottom + stack_gap).max(clear(f).1);
                bottom = self.draw_finger_at(c, f, cx, edge, false);
                note(hi, fi, f, cx, (edge + bottom) / 2.0);
            }
        }
        // Beside the note: centred on each notehead, nudged apart in chords.
        for (side, x_edge) in [(Side::Left, x + sh.finger_left), (Side::Right, x + sh.finger_right)] {
            let mut last: Option<f64> = None;
            for (i, h) in e.heads.iter().enumerate() {
                for (fi, f) in h.fingers.iter().enumerate().filter(|(_, f)| f.side == side && f.diagram.is_none()) {
                    let size = self.finger_size(f);
                    let (fw, fh) = self.finger_extent(f);
                    let mut base = super::ypos(h.pos) + fh / 2.0;
                    if let Some(l) = last {
                        base = base.min(l - fh - 0.2);
                    }
                    last = Some(base);
                    let fx = if side == Side::Left { x_edge - fw / 2.0 } else { x_edge + fw / 2.0 };
                    note(i, fi, f, fx, base - fh / 2.0);
                    let rows = self.finger_rows(f, size);
                    if let Some(row) = rows.first() {
                        let bl = if Self::ringed(f) { base - fh / 2.0 + size * 0.33 } else { base - Self::foot(f) };
                        c.tweaked(tweak::rest(&f.tweak).as_ref(), None, |c| self.draw_finger_row(c, f, row, fx, bl, size, true));
                    }
                }
            }
        }
        (if top < top0 { top } else { f64::INFINITY }, if bottom > bottom0 { bottom } else { f64::NEG_INFINITY })
    }
}
