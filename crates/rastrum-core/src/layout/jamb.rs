//! Stop-jamb diagrams (`#stop-jamb`): an organ's drawknobs, as the player
//! sees them on the two sides of the manuals. Each division is a column of
//! knobs with their names; a stop that is drawn has a filled knob. The
//! couplers stand between the jambs, where a console has them above the
//! manuals.

use crate::ast::{StopJambSpec, StopKnob};
use crate::measure::Text;
use crate::parser::ORGAN_DIVISIONS;
use crate::render::Canvas;
use crate::style::Style;

/// Lengths in em of the names' size.
const RADIUS: f64 = 0.36;
const LABEL_GAP: f64 = 0.3;
const ROW: f64 = 1.25;
const COLUMN_GAP: f64 = 1.0;
const JAMB_GAP: f64 = 1.5;
const PAD: f64 = 0.6;
/// Thickness of knobs and frames, in staff spaces.
const STROKE: f64 = 0.12;

/// Knobs one under the other, under the division's name in its first column.
struct Column<'j> {
    x: f64,
    title: &'static str,
    knobs: &'j [StopKnob],
}

pub(super) struct JambLayout<'j> {
    pub width: f64,
    pub height: f64,
    size: f64,
    columns: Vec<Column<'j>>,
    /// The left and right edge of each jamb.
    frames: Vec<(f64, f64)>,
}

impl<'j> JambLayout<'j> {
    pub fn of(j: &'j StopJambSpec, st: &Style) -> Self {
        let js = &st.stop_jamb;
        let size = st.text.expression_size * js.scale;
        let rows = js.rows.max(1) as usize;
        let named = |list: &str| -> Vec<&'j (&'static str, Vec<StopKnob>)> {
            list.split(|c: char| c.is_whitespace() || c == ',').filter_map(|k| j.divisions.iter().find(|d| d.0 == k)).collect()
        };
        let left = named(&js.left);
        let mut right = named(&js.right);
        right.retain(|d| !left.iter().any(|l| l.0 == d.0));
        for d in &j.divisions {
            if !left.iter().chain(&right).any(|x| x.0 == d.0) {
                right.push(d);
            }
        }
        let title = |key: &str| ORGAN_DIVISIONS.iter().find(|d| d.0 == key).map_or("", |d| d.1);
        let groups = |ds: Vec<&'j (&'static str, Vec<StopKnob>)>| ds.into_iter().map(|d| (title(d.0), d.1.as_slice())).collect::<Vec<_>>();
        let couplers = if j.couplers.is_empty() { vec![] } else { vec![("", j.couplers.as_slice())] };
        let mut out = JambLayout { width: 0.0, height: 0.0, size, columns: vec![], frames: vec![] };
        let mut x = 0.0;
        let mut tallest = 0;
        for (jamb, list) in [(true, groups(left)), (false, couplers), (true, groups(right))] {
            if list.is_empty() {
                continue;
            }
            if x > 0.0 {
                x += JAMB_GAP * size;
            }
            let start = x;
            let pad = if jamb && js.frame { PAD * size } else { 0.0 };
            x += pad;
            for (i, (title, knobs)) in list.into_iter().enumerate() {
                for (k, knobs) in knobs.chunks(rows).enumerate() {
                    if i + k > 0 {
                        x += COLUMN_GAP * size;
                    }
                    let title = if k == 0 { title } else { "" };
                    let names = knobs.iter().map(|n| (2.0 * RADIUS + LABEL_GAP) * size + Text::plain("stop-jamb", j.scope, &n.label, size).width());
                    let w = names.fold(Text::plain("stop-jamb", j.scope, title, size).styled("bold").width(), f64::max);
                    out.columns.push(Column { x, title, knobs });
                    tallest = tallest.max(knobs.len());
                    x += w;
                }
            }
            x += pad;
            if pad > 0.0 {
                out.frames.push((start, x));
            }
        }
        out.width = x;
        // The names of the divisions, then the rows.
        out.height = (tallest as f64 + 1.0) * ROW * size + 2.0 * if js.frame { PAD * 0.6 * size } else { 0.0 };
        out
    }

    /// Draw it with its top left corner at (`x`, `y`).
    pub fn draw(&self, c: &mut Canvas, j: &StopJambSpec, x: f64, y: f64) {
        let size = self.size;
        let mark = c.mark();
        for (a, b) in &self.frames {
            c.stroke_rect(x + a, y, b - a, self.height, STROKE);
        }
        let pad = if self.frames.is_empty() { 0.0 } else { PAD * 0.6 * size };
        // The middle of row `i`, the names of the divisions being row 0, and
        // the baseline of a text centred there by its capitals.
        let row = |i: usize| y + pad + (i as f64 + 0.5) * ROW * size;
        let baseline = |i: usize| row(i) + 0.357 * size;
        for col in &self.columns {
            let cx = x + col.x;
            if !col.title.is_empty() {
                c.text_in(j.scope, cx, baseline(0), col.title, size, "start", "bold", "stop-jamb");
            }
            for (i, k) in col.knobs.iter().enumerate() {
                let r = RADIUS * size;
                // A stroke as thick as the radius fills the knob.
                let (r1, t) = if k.drawn { (r / 2.0, r) } else { (r - STROKE / 2.0, STROKE) };
                c.stroke_ellipse(cx + r, row(i + 1), r1, r1, t);
                c.text_in(j.scope, cx + 2.0 * r + LABEL_GAP * size, baseline(i + 1), k.label.clone(), size, "start", "normal", "stop-jamb");
            }
        }
        c.adjust(&mark, j.tweak.as_deref(), None);
    }
}
