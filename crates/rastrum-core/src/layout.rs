//! The engraver: horizontal spacing, line breaking, justification, vertical
//! stacking and drawing of all notation elements.
//!
//! Coordinates are in staff spaces. While drawing a staff, y = 0 is the staff's
//! middle line and y grows downwards; a staff position `pos` (half-spaces above
//! the middle line) is at y = -pos / 2.

use crate::ast::{Articulation, BarType};
use crate::glyphs::{defaults, glyph, EngravingDefaults};
use crate::instruments::{Family, Notehead, StaffGrouping};
use crate::model::{Dir, EvKind, Event, Mark, Score, Staff, TimeSymbol};
use crate::pitch::{Frac, Key, FLAT_ORDER, SHARP_ORDER};
use crate::render::{text_width, Canvas, Output, SystemOut};
use crate::Options;

const NAME_SIZE: f64 = 2.0;
const LYRIC_SIZE: f64 = 2.0;
const CHORD_SIZE: f64 = 2.3;
const EXPR_SIZE: f64 = 1.9;
const TEMPO_SIZE: f64 = 2.2;
const BAR_NUM_SIZE: f64 = 1.4;
const GRACE_SCALE: f64 = 0.62;

fn ypos(pos: i32) -> f64 {
    -(pos as f64) / 2.0
}

fn head_glyph(log: u8, head: Notehead) -> &'static str {
    match head {
        Notehead::X => match log {
            0 | 1 => "noteheadXWhole",
            2 => "noteheadXHalf",
            _ => "noteheadXBlack",
        },
        Notehead::CircleX => "noteheadCircleX",
        Notehead::Triangle => match log {
            0 | 1 => "noteheadTriangleUpWhole",
            2 => "noteheadTriangleUpHalf",
            _ => "noteheadTriangleUpBlack",
        },
        Notehead::Diamond => match log {
            0 | 1 => "noteheadDiamondWhole",
            2 => "noteheadDiamondHalf",
            _ => "noteheadDiamondBlack",
        },
        Notehead::Slash => match log {
            0 | 1 => "noteheadSlashWhiteWhole",
            2 => "noteheadSlashWhiteHalf",
            _ => "noteheadSlashVerticalEnds",
        },
        Notehead::Normal => match log {
            0 => "noteheadDoubleWhole",
            1 => "noteheadWhole",
            2 => "noteheadHalf",
            _ => "noteheadBlack",
        },
    }
}

fn rest_glyph(log: u8) -> &'static str {
    match log {
        0 => "restDoubleWhole",
        1 => "restWhole",
        2 => "restHalf",
        3 => "restQuarter",
        4 => "rest8th",
        5 => "rest16th",
        6 => "rest32nd",
        7 => "rest64th",
        _ => "rest128th",
    }
}

fn flag_glyph(log: u8, up: bool) -> Option<&'static str> {
    Some(match (log, up) {
        (4, true) => "flag8thUp",
        (4, false) => "flag8thDown",
        (5, true) => "flag16thUp",
        (5, false) => "flag16thDown",
        (6, true) => "flag32ndUp",
        (6, false) => "flag32ndDown",
        (7, true) => "flag64thUp",
        (7, false) => "flag64thDown",
        (l, true) if l >= 8 => "flag128thUp",
        (l, false) if l >= 8 => "flag128thDown",
        _ => return None,
    })
}

fn acc_glyph(alter: i8) -> &'static str {
    match alter {
        -2 => "accidentalDoubleFlat",
        -1 => "accidentalFlat",
        1 => "accidentalSharp",
        2 => "accidentalDoubleSharp",
        _ => "accidentalNatural",
    }
}

fn art_glyph(a: Articulation, above: bool) -> Option<&'static str> {
    use Articulation::*;
    Some(match (a, above) {
        (Staccato, true) => "articStaccatoAbove",
        (Staccato, false) => "articStaccatoBelow",
        (Tenuto, true) => "articTenutoAbove",
        (Tenuto, false) => "articTenutoBelow",
        (Accent, true) => "articAccentAbove",
        (Accent, false) => "articAccentBelow",
        (Marcato, true) => "articMarcatoAbove",
        (Marcato, false) => "articMarcatoBelow",
        (Staccatissimo, true) => "articStaccatissimoAbove",
        (Staccatissimo, false) => "articStaccatissimoBelow",
        (Fermata, true) => "fermataAbove",
        (Fermata, false) => "fermataBelow",
        (Trill, _) => "ornamentTrill",
        (Turn, _) => "ornamentTurn",
        (Mordent, _) => "ornamentMordent",
        (Prall, _) => "ornamentShortTrill",
        (UpBow, _) => "stringsUpBow",
        (DownBow, _) => "stringsDownBow",
        (Harmonic, _) => "stringsHarmonic",
        (Open, _) => "brassMuteOpen",
        (Stopped, _) => "brassMuteClosed",
        (Snap, _) => "pluckedSnapPizzicatoAbove",
        (Breath, _) | (Caesura, _) => return None,
    })
}

/// Articulations that sit next to the notehead (vs. above the staff).
fn art_is_close(a: Articulation) -> bool {
    matches!(a, Articulation::Staccato | Articulation::Tenuto | Articulation::Staccatissimo | Articulation::Accent)
}

/// Ideal horizontal space after a note of duration `d` (whole notes).
fn ideal_space(d: Frac, factor: f64) -> f64 {
    let d = d.f64().max(1.0 / 128.0);
    4.0 * 1.38f64.powf((4.0 * d).log2()) * factor
}

#[derive(Clone, Debug, Default)]
struct Shape {
    stem: Option<Dir>,
    head_dx: Vec<f64>,
    acc_dx: Vec<Option<f64>>,
    left: f64,
    right: f64,
    dot_x: f64,
    rest_pos: i32,
    beam: Option<usize>,
    head_w: f64,
}

#[derive(Clone, Debug)]
struct BeamGroup {
    events: Vec<usize>,
    dir: Dir,
}

/// A horizontal unit: a single measure, or several condensed into a multi-measure rest.
#[derive(Clone, Debug)]
struct Unit {
    first: usize,
    last: usize,
    multirest: Option<u32>,
    /// Column times and x offsets (relative to the unit's content start).
    cols: Vec<(Frac, f64)>,
    /// Width of the measure content (natural).
    width: f64,
    /// Extra width at the start for key/time changes.
    change_width: f64,
}

struct Engraver<'a> {
    s: &'a Score,
    o: &'a Options,
    ed: &'static EngravingDefaults,
    shapes: Vec<Vec<Vec<Shape>>>,
    beams: Vec<Vec<Vec<BeamGroup>>>,
    units: Vec<Unit>,
    unit_of_measure: Vec<usize>,
}

pub fn engrave(score: &Score, opts: &Options) -> Output {
    let mut e = Engraver { s: score, o: opts, ed: defaults(), shapes: vec![], beams: vec![], units: vec![], unit_of_measure: vec![] };
    e.compute_shapes();
    e.compute_units();
    let systems = e.break_systems();
    let mut out = Output {
        width: opts.width,
        systems: vec![],
        header: score.header.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect(),
        parts: score.parts.iter().map(|p| p.name.clone()).collect(),
        diagnostics: vec![],
    };
    let n = systems.len();
    for (i, sys) in systems.iter().enumerate() {
        out.systems.push(e.draw_system(sys, i, i + 1 == n));
    }
    out
}

/// A planned system: a range of units and the stretch factor.
#[derive(Clone, Debug)]
struct SystemPlan {
    units: std::ops::Range<usize>,
    prefix: f64,
    indent: f64,
    scale: f64,
    unit_x: Vec<f64>,
}

impl<'a> Engraver<'a> {
    // ── shapes: stems, chord seconds, accidentals, dots ─────────────────
    fn compute_shapes(&mut self) {
        let s = self.s;
        self.shapes = s.staves.iter().map(|st| st.voices.iter().map(|v| vec![Shape::default(); v.events.len()]).collect()).collect();
        self.beams = s.staves.iter().map(|st| st.voices.iter().map(|_| vec![]).collect()).collect();
        for (si, st) in s.staves.iter().enumerate() {
            let nvoices = st.voices.len();
            for (vi, v) in st.voices.iter().enumerate() {
                // Beam groups first: they decide stem directions.
                let groups = self.beam_groups(st, vi);
                for (gi, g) in groups.iter().enumerate() {
                    for &ei in &g.events {
                        self.shapes[si][vi][ei].beam = Some(gi);
                        self.shapes[si][vi][ei].stem = Some(g.dir);
                    }
                }
                self.beams[si][vi] = groups;
                for (ei, e) in v.events.iter().enumerate() {
                    let mut sh = std::mem::take(&mut self.shapes[si][vi][ei]);
                    self.shape_event(st, e, &mut sh, vi, nvoices);
                    self.shapes[si][vi][ei] = sh;
                }
            }
        }
    }

    fn stem_dir_for(&self, st: &Staff, e: &Event, nvoices: usize, vi: usize) -> Dir {
        if let Some(d) = e.stem {
            return d;
        }
        if nvoices > 1 {
            return if vi % 2 == 0 { Dir::Up } else { Dir::Down };
        }
        if st.percussion && st.lines == 5 {
            return Dir::Up;
        }
        let hi = e.heads.iter().map(|h| h.pos).max().unwrap_or(0);
        let lo = e.heads.iter().map(|h| h.pos).min().unwrap_or(0);
        if hi + lo > 0 || (hi + lo == 0) { Dir::Down } else { Dir::Up }
    }

    fn beam_groups(&self, st: &Staff, vi: usize) -> Vec<BeamGroup> {
        let v = &st.voices[vi];
        let nvoices = st.voices.len();
        let mut groups: Vec<Vec<usize>> = vec![];
        let mut cur: Vec<usize> = vec![];
        let mut manual = false;
        let mut cur_beat: i64 = -1;
        let mut cur_measure = usize::MAX;
        let beamable = |e: &Event| e.kind == EvKind::Note && e.log >= 4;
        for (ei, e) in v.events.iter().enumerate() {
            if e.measure != cur_measure && !manual {
                if cur.len() > 1 {
                    groups.push(std::mem::take(&mut cur));
                }
                cur.clear();
                cur_measure = e.measure;
            }
            if manual {
                cur.push(ei);
                if e.beam_end {
                    manual = false;
                    groups.push(std::mem::take(&mut cur));
                }
                continue;
            }
            if e.beam_start {
                if cur.len() > 1 {
                    groups.push(std::mem::take(&mut cur));
                }
                cur = vec![ei];
                manual = !e.beam_end;
                continue;
            }
            if !beamable(e) {
                if cur.len() > 1 {
                    groups.push(std::mem::take(&mut cur));
                }
                cur.clear();
                continue;
            }
            let m = &self.s.measures[e.measure];
            // Tuplet members are grouped by the tuplet's start time.
            let t = match e.tuplet {
                Some(ti) => v.events[v.tuplets[ti].first].time,
                None => e.time,
            };
            let off = t - m.start;
            let mut bounds = m.time.beam_groups();
            if m.pickup {
                // Align pickup beats to the end of the measure.
                let shift = m.time.len() - m.len;
                bounds = bounds.into_iter().map(|b| b - shift).collect();
            }
            let beat = bounds.iter().filter(|b| **b <= off).count() as i64;
            if !cur.is_empty() && beat != cur_beat {
                let same_tuplet = e.tuplet.is_some() && e.tuplet == v.events[*cur.last().unwrap()].tuplet;
                if !same_tuplet {
                    if cur.len() > 1 {
                        groups.push(std::mem::take(&mut cur));
                    }
                    cur.clear();
                }
            }
            cur_beat = beat;
            cur.push(ei);
        }
        if cur.len() > 1 {
            groups.push(cur);
        }
        // In 4/4 & 2/2, sixteenths beam by quarter-beat: split half-bar groups.
        let mut out = vec![];
        for g in groups {
            let m = &self.s.measures[v.events[g[0]].measure];
            let has16 = g.iter().any(|&i| v.events[i].log >= 5);
            let is_manual = v.events[g[0]].beam_start;
            if has16 && !is_manual && m.time.groups.is_empty() && m.time.den <= 4 && v.events[g[0]].tuplet.is_none() {
                let q = Frac::new(1, 4);
                let mut sub: Vec<usize> = vec![];
                let mut last_beat = -1;
                for &i in &g {
                    let beat = (v.events[i].time - m.start).floor_div(q);
                    if !sub.is_empty() && beat != last_beat {
                        if sub.len() > 1 {
                            out.push(std::mem::take(&mut sub));
                        }
                        sub.clear();
                    }
                    last_beat = beat;
                    sub.push(i);
                }
                if sub.len() > 1 {
                    out.push(sub);
                }
            } else {
                out.push(g);
            }
        }
        out.into_iter()
            .filter(|g| g.iter().filter(|&&i| v.events[i].kind == EvKind::Note).count() > 1)
            .map(|g| {
                let forced = g.iter().find_map(|&i| v.events[i].stem);
                let dir = if let Some(d) = forced {
                    d
                } else if nvoices > 1 {
                    if vi % 2 == 0 { Dir::Up } else { Dir::Down }
                } else if st.percussion && st.lines == 5 {
                    Dir::Up
                } else {
                    let hi = g.iter().flat_map(|&i| v.events[i].heads.iter().map(|h| h.pos)).max().unwrap_or(0);
                    let lo = g.iter().flat_map(|&i| v.events[i].heads.iter().map(|h| h.pos)).min().unwrap_or(0);
                    if hi + lo >= 0 { Dir::Down } else { Dir::Up }
                };
                BeamGroup { events: g, dir }
            })
            .collect()
    }

    fn shape_event(&self, st: &Staff, e: &Event, sh: &mut Shape, vi: usize, nvoices: usize) {
        let w = glyph(head_glyph(e.log, Notehead::Normal)).width();
        sh.head_w = w;
        match e.kind {
            EvKind::Note => {}
            EvKind::Rest => {
                let g = glyph(rest_glyph(e.log));
                sh.left = 0.0;
                sh.right = g.width() + if e.dots > 0 { 0.5 + 0.5 * e.dots as f64 } else { 0.0 };
                sh.rest_pos = if nvoices > 1 { if vi % 2 == 0 { 4 } else { -4 } } else { 0 };
                if e.log <= 1 {
                    sh.rest_pos += 2;
                }
                if st.lines == 1 {
                    sh.rest_pos = if e.log <= 1 { 2 } else { 0 };
                }
                return;
            }
            EvKind::MeasureRest => {
                sh.right = 1.0;
                sh.rest_pos = 2 + if nvoices > 1 { if vi % 2 == 0 { 4 } else { -4 } } else { 0 };
                return;
            }
            EvKind::Skip => return,
        }
        if sh.stem.is_none() && e.log >= 2 {
            sh.stem = Some(self.stem_dir_for(st, e, nvoices, vi));
        }
        let dir = sh.stem.unwrap_or_else(|| self.stem_dir_for(st, e, nvoices, vi));
        let n = e.heads.len();
        sh.head_dx = vec![0.0; n];
        // Seconds in chords: alternate heads to the other side of the stem.
        if n > 1 {
            let shift = w - self.ed.stem_thickness;
            if dir == Dir::Up {
                let mut prev_moved = false;
                for i in 1..n {
                    if e.heads[i].pos - e.heads[i - 1].pos == 1 && !prev_moved {
                        sh.head_dx[i] = shift;
                        prev_moved = true;
                    } else {
                        prev_moved = false;
                    }
                }
            } else {
                let mut prev_moved = false;
                for i in (0..n - 1).rev() {
                    if e.heads[i + 1].pos - e.heads[i].pos == 1 && !prev_moved {
                        sh.head_dx[i] = -shift;
                        prev_moved = true;
                    } else {
                        prev_moved = false;
                    }
                }
            }
        }
        let min_dx = sh.head_dx.iter().cloned().fold(0.0, f64::min);
        let max_dx = sh.head_dx.iter().cloned().fold(0.0, f64::max);
        // Accidentals: stack in columns from the top down.
        sh.acc_dx = vec![None; n];
        let mut columns: Vec<(f64, Vec<i32>)> = vec![]; // (right edge offset, positions)
        let mut left = -min_dx;
        for i in (0..n).rev() {
            let h = &e.heads[i];
            let Some(alter) = h.accidental else { continue };
            let g = glyph(acc_glyph(alter));
            let mut aw = g.width();
            if h.cautionary {
                aw += glyph("accidentalParensLeft").width() + glyph("accidentalParensRight").width();
            }
            let mut placed = None;
            for (ci, (_, poss)) in columns.iter().enumerate() {
                if poss.iter().all(|p| (p - h.pos).abs() >= 6) {
                    placed = Some(ci);
                    break;
                }
            }
            let ci = match placed {
                Some(ci) => ci,
                None => {
                    columns.push((0.0, vec![]));
                    columns.len() - 1
                }
            };
            columns[ci].1.push(h.pos);
            columns[ci].0 = f64::max(columns[ci].0, aw);
            sh.acc_dx[i] = Some(ci as f64); // provisional: column index
        }
        // Convert column indices into x offsets.
        let mut col_x = vec![];
        let mut x = min_dx - 0.22;
        for (w, _) in &columns {
            x -= w;
            col_x.push(x);
            x -= 0.12;
        }
        for i in 0..n {
            if let Some(ci) = sh.acc_dx[i] {
                let h = &e.heads[i];
                let g = glyph(acc_glyph(h.accidental.unwrap()));
                let colw = columns[ci as usize].0;
                // right-align within the column
                let mut ax = col_x[ci as usize] + colw - g.width();
                if h.cautionary {
                    ax -= glyph("accidentalParensRight").width();
                }
                sh.acc_dx[i] = Some(ax);
            }
        }
        if !columns.is_empty() {
            left = left.max(-x - 0.12);
        }
        // Grace notes sit to the left.
        if !e.graces.is_empty() {
            left += e.graces.len() as f64 * 1.35 * (1.0 + GRACE_SCALE) / 1.6 + 0.4;
        }
        sh.left = left;
        let head_right = max_dx + w;
        sh.dot_x = head_right + 0.35;
        sh.right = head_right + if e.dots > 0 { 0.35 + 0.5 * e.dots as f64 } else { 0.0 };
        if dir == Dir::Up && e.log >= 4 && sh.beam.is_none() {
            sh.right = sh.right.max(w + 1.0); // flag
            if e.dots > 0 {
                sh.dot_x = sh.dot_x.max(w + 0.9);
                sh.right = sh.dot_x + 0.5 * e.dots as f64;
            }
        }
    }

    // ── horizontal spacing per unit ─────────────────────────────────────
    fn compute_units(&mut self) {
        let s = self.s;
        let condense = self.o.condense_rests.unwrap_or(s.parts.len() == 1);
        let nm = s.measures.len();
        // Which measures are entirely rests in every staff?
        let mut all_rest = vec![true; nm];
        let mut has_any = vec![false; nm];
        for st in &s.staves {
            for v in &st.voices {
                for e in &v.events {
                    has_any[e.measure] = true;
                    if e.kind != EvKind::MeasureRest {
                        all_rest[e.measure] = false;
                    }
                }
            }
        }
        let mut mark_measures = vec![false; nm];
        for (t, _) in &s.marks {
            mark_measures[s.measure_at(*t)] = true;
        }
        let mut i = 0;
        self.unit_of_measure = vec![0; nm];
        while i < nm {
            let mut j = i;
            if condense && all_rest[i] && has_any[i] {
                while j + 1 < nm
                    && all_rest[j + 1]
                    && has_any[j + 1]
                    && !mark_measures[j + 1]
                    && !s.measures[j + 1].key_change
                    && !s.measures[j + 1].show_time
                    && !s.measures[j + 1].repeat_start
                    && s.measures[j + 1].volta.is_none()
                    && matches!(s.measures[j].bar_end, BarType::Single)
                    && !s.measures[j].break_after
                {
                    j += 1;
                }
            }
            let multirest = if j > i { Some((j - i + 1) as u32) } else { None };
            let ui = self.units.len();
            for m in i..=j {
                self.unit_of_measure[m] = ui;
            }
            let mut unit = Unit { first: i, last: j, multirest, cols: vec![], width: 0.0, change_width: 0.0 };
            self.space_unit(&mut unit);
            self.units.push(unit);
            i = j + 1;
        }
    }

    fn space_unit(&self, u: &mut Unit) {
        let s = self.s;
        let m = &s.measures[u.first];
        if u.multirest.is_some() {
            u.cols = vec![(m.start, 1.0)];
            u.width = 14.0;
            return;
        }
        // Collect column times and extents.
        let mut cols: Vec<(Frac, f64, f64, f64)> = vec![]; // time, left, right, lyric half-width
        let mut add = |t: Frac, l: f64, r: f64, ly: f64| match cols.binary_search_by(|c| c.0.cmp(&t)) {
            Ok(i) => {
                cols[i].1 = cols[i].1.max(l);
                cols[i].2 = cols[i].2.max(r);
                cols[i].3 = cols[i].3.max(ly);
            }
            Err(i) => cols.insert(i, (t, l, r, ly)),
        };
        let mut only_measure_rests = true;
        for (si, st) in s.staves.iter().enumerate() {
            for (vi, v) in st.voices.iter().enumerate() {
                for (ei, e) in v.events.iter().enumerate() {
                    if e.measure != u.first {
                        continue;
                    }
                    if e.kind != EvKind::MeasureRest {
                        only_measure_rests = false;
                    }
                    let sh = &self.shapes[si][vi][ei];
                    let mut ly: f64 = 0.0;
                    for l in e.lyrics.iter().flatten() {
                        ly = ly.max(text_width(&l.text, LYRIC_SIZE, false) / 2.0 + if l.hyphen { 0.6 } else { 0.2 });
                    }
                    if let Some(cs) = &e.chord_symbol {
                        ly = ly.max(text_width(&chord_text(cs), CHORD_SIZE, false) / 2.0 + 0.4);
                    }
                    let mut left = sh.left;
                    if st.clefs.iter().any(|(t, _)| *t == e.time && !t.is_zero() && *t != m.start) {
                        left += 3.0;
                    }
                    add(e.time, left, sh.right, ly);
                }
            }
        }
        // Marks (tempo etc.) at times without events still need a column.
        if cols.is_empty() {
            cols.push((m.start, 0.0, 0.0, 0.0));
        }
        let factor = self.o.spacing;
        let end = m.start + m.len;
        let mut x = 1.1 + cols[0].1;
        if cols[0].3 > 0.0 {
            x = x.max(cols[0].3 - 0.6);
        }
        let mut out = vec![];
        for i in 0..cols.len() {
            out.push((cols[i].0, x));
            let next_t = if i + 1 < cols.len() { cols[i + 1].0 } else { end };
            let mut gap = ideal_space(next_t - cols[i].0, factor);
            if only_measure_rests {
                gap = ideal_space(m.len, factor).max(8.0);
            }
            if i + 1 < cols.len() {
                gap = gap.max(cols[i].2 + cols[i + 1].1 + 0.45);
                let lyr = cols[i].3 + cols[i + 1].3;
                if lyr > 0.0 && cols[i].3 > 0.0 && cols[i + 1].3 > 0.0 {
                    gap = gap.max(lyr + 0.3);
                }
            } else {
                gap = gap.max(cols[i].2 + 1.0).max(cols[i].3 + 0.3);
            }
            x += gap;
        }
        u.cols = out;
        u.width = x;
        // Key / time changes at the start of the measure (drawn when not at a system start).
        let mut cw = 0.0;
        if m.key_change {
            let maxk = s.staves.iter().map(|st| st.keys[u.first].fifths().abs().max(st.keys[u.first.saturating_sub(1)].fifths().abs())).max().unwrap_or(0);
            cw += maxk as f64 * 1.1 + 1.0;
        }
        if m.show_time && u.first > 0 {
            cw += self.time_sig_width(&m.time) + 1.0;
        }
        u.change_width = cw;
    }

    fn time_sig_width(&self, t: &crate::model::TimeSig) -> f64 {
        if t.symbol.is_some() {
            return glyph("timeSigCommon").width();
        }
        let num = if t.groups.is_empty() { t.num.to_string() } else { t.groups.iter().map(|g| g.to_string()).collect::<Vec<_>>().join("+") };
        let den = t.den.to_string();
        digits_width(&num).max(digits_width(&den))
    }

    // ── line breaking ───────────────────────────────────────────────────
    fn names_width(&self, first: bool) -> f64 {
        if !self.o.instrument_names {
            return 0.0;
        }
        let mut w: f64 = 0.0;
        for p in &self.s.parts {
            let name = if first { &p.name } else { &p.short };
            if self.s.parts.len() == 1 && !first {
                continue;
            }
            for line in name.split('\n') {
                w = w.max(text_width(line, NAME_SIZE, false));
            }
        }
        if w > 0.0 { w + 1.2 } else { 0.0 }
    }

    fn bracket_space(&self) -> f64 {
        let mut sp: f64 = 0.0;
        if self.s.staves.len() > 1 {
            sp = 0.5;
        }
        if self.s.parts.iter().any(|p| p.staves.len() > 1) {
            sp = sp.max(1.6);
        }
        if !self.bracket_groups().is_empty() {
            sp = sp.max(1.8);
        }
        sp
    }

    fn prefix_width(&self, unit: usize, first_system: bool) -> f64 {
        let m = &self.s.measures[self.units[unit].first];
        let mut w = 0.8 + 2.9; // padding + clef
        let maxk = self.s.staves.iter().map(|st| st.keys[self.units[unit].first].fifths().abs()).max().unwrap_or(0);
        if maxk > 0 {
            w += maxk as f64 * 1.0 + 0.4;
        }
        if first_system || m.show_time {
            w += self.time_sig_width(&m.time) + 1.0;
        }
        if m.repeat_start {
            w += 1.8;
        }
        w
    }

    fn break_systems(&self) -> Vec<SystemPlan> {
        let total = self.o.width;
        let mut plans = vec![];
        let mut i = 0;
        let n = self.units.len();
        while i < n {
            let first = plans.is_empty();
            let indent = self.names_width(first) + self.bracket_space();
            let prefix = self.prefix_width(i, first);
            let avail = total - indent - prefix;
            let mut used = 0.0;
            let mut j = i;
            while j < n {
                let u = &self.units[j];
                let w = u.width + if j > i { u.change_width } else { 0.0 };
                if j > i && used + w > avail {
                    break;
                }
                used += w;
                j += 1;
                if self.s.measures[u.last].break_after {
                    break;
                }
            }
            let last_system = j >= n;
            let natural = used;
            let only_system = last_system && plans.is_empty();
            let auto_ragged = if only_system { natural < avail * 0.35 } else { natural < avail * 0.65 };
            let ragged = self.o.ragged || (last_system && self.o.ragged_last.unwrap_or(auto_ragged));
            let scale = if ragged && natural <= avail { 1.0 } else { avail / natural };
            let mut unit_x = vec![];
            let mut x = indent + prefix;
            for k in i..j {
                let u = &self.units[k];
                let cw = if k > i { u.change_width } else { 0.0 };
                x += cw;
                unit_x.push(x);
                x += u.width * scale;
            }
            plans.push(SystemPlan { units: i..j, prefix, indent, scale, unit_x });
            i = j;
        }
        plans
    }

    fn bracket_groups(&self) -> Vec<(usize, usize)> {
        // Consecutive parts of the same bracketable family.
        let parts = &self.s.parts;
        let mut groups = vec![];
        let mut i = 0;
        while i < parts.len() {
            let fam = parts[i].family;
            let bracketable = !matches!(fam, Family::Keyboard | Family::PluckedStrings) || parts[i].staves.len() == 1 && fam == Family::PluckedStrings;
            let mut j = i;
            while j + 1 < parts.len() && parts[j + 1].family == fam && bracketable {
                j += 1;
            }
            if j > i {
                groups.push((i, j));
            }
            i = j + 1;
        }
        groups
    }

    // ── drawing ─────────────────────────────────────────────────────────
    fn x_of(&self, plan: &SystemPlan, t: Frac, measure: usize) -> f64 {
        let ui = self.unit_of_measure[measure];
        let k = ui - plan.units.start;
        let u = &self.units[ui];
        let base = plan.unit_x[k];
        match u.cols.binary_search_by(|c| c.0.cmp(&t)) {
            Ok(i) => base + u.cols[i].1 * plan.scale,
            Err(i) => {
                // Interpolate between columns (for marks between notes).
                if i == 0 {
                    base + u.cols[0].1 * plan.scale
                } else if i >= u.cols.len() {
                    base + u.cols.last().unwrap().1 * plan.scale
                } else {
                    let (t0, x0) = u.cols[i - 1];
                    let (t1, x1) = u.cols[i];
                    let r = ((t - t0) / (t1 - t0)).f64();
                    base + (x0 + (x1 - x0) * r) * plan.scale
                }
            }
        }
    }

    fn unit_end_x(&self, plan: &SystemPlan, ui: usize) -> f64 {
        let k = ui - plan.units.start;
        plan.unit_x[k] + self.units[ui].width * plan.scale
    }

    fn draw_system(&self, plan: &SystemPlan, sys_index: usize, last: bool) -> SystemOut {
        let s = self.s;
        let first_unit = &self.units[plan.units.start];
        let last_unit = &self.units[plan.units.end - 1];
        let m_first = first_unit.first;
        let m_last = last_unit.last;
        let x0 = plan.indent;
        let x_end = self.unit_end_x(plan, plan.units.end - 1);
        let staff_count = s.staves.len();

        // Draw each staff into its own canvas (y relative to its middle line).
        let mut canvases: Vec<Canvas> = vec![];
        for si in 0..staff_count {
            let mut c = Canvas::new();
            self.draw_staff(&mut c, plan, si, sys_index, m_first, m_last, x0, x_end);
            canvases.push(c);
        }

        // Vertical stacking.
        let mut mids = vec![0.0; staff_count];
        let mut y;
        for si in 0..staff_count {
            let st = &s.staves[si];
            let half = staff_half_height(st);
            let c = &canvases[si];
            let top_ext = c.min_y.min(-half).min(-2.0);
            if si == 0 {
                y = -top_ext;
            } else {
                let prev = &s.staves[si - 1];
                let pc = &canvases[si - 1];
                let prev_bot = pc.max_y.max(staff_half_height(prev)).max(2.0);
                let same_part = prev.part == st.part;
                let min_gap = if same_part { (self.o.staff_gap - 0.5).max(4.0) } else { self.o.staff_gap };
                let need = prev_bot + 1.0 - top_ext;
                let dist = need.max(min_gap + staff_half_height(prev) + half);
                y = mids[si - 1] + dist;
            }
            mids[si] = y;
        }
        let mut sys = Canvas::new();
        for (si, c) in canvases.into_iter().enumerate() {
            sys.append(c, 0.0, mids[si]);
        }

        // Barlines and connections.
        self.draw_barlines(&mut sys, plan, &mids, x0);
        self.draw_brackets(&mut sys, &mids, x0);
        if self.o.instrument_names {
            for p in &s.parts {
                let name = if sys_index == 0 { &p.name } else { &p.short };
                if name.is_empty() || (s.parts.len() == 1 && sys_index > 0) {
                    continue;
                }
                let top = mids[p.staves.start];
                let bot = mids[p.staves.end - 1];
                let lines: Vec<&str> = name.split('\n').collect();
                let cy = (top + bot) / 2.0 + 0.7 - (lines.len() as f64 - 1.0) * NAME_SIZE * 0.6;
                for (li, line) in lines.iter().enumerate() {
                    sys.text(x0 - self.bracket_space() - 1.0, cy + li as f64 * NAME_SIZE * 1.2, *line, NAME_SIZE, "end", "normal", "name");
                }
            }
        }

        let top = sys.min_y.min(0.0) - 0.5;
        let bottom = sys.max_y + 0.5;
        let height = bottom - top;
        let width = self.o.width.max(sys.max_x + 0.2);
        // Normalize so that the system's top is y = 0.
        let mut norm = Canvas::new();
        norm.append(sys, 0.0, -top);
        let svg = norm.to_svg(width, 0.0, height, self.o.embed_text);
        let _ = last;
        SystemOut {
            width,
            height,
            svg,
            texts: norm.texts,
            staves: mids.iter().map(|m| m - top).collect(),
            measures: (s.measures[m_first].number, s.measures[m_last].number),
        }
    }

    fn draw_barlines(&self, c: &mut Canvas, plan: &SystemPlan, mids: &[f64], x0: f64) {
        let s = self.s;
        let ed = self.ed;
        // Spans: ranges of staves connected by barlines.
        let mut spans: Vec<(usize, usize)> = vec![];
        let groups = self.bracket_groups();
        let mut si = 0;
        while si < s.staves.len() {
            let part = &s.parts[s.staves[si].part];
            let mut end = part.staves.end - 1;
            if let Some(g) = groups.iter().find(|g| g.0 == s.staves[si].part) {
                if part.family != Family::Voice {
                    end = s.parts[g.1].staves.end - 1;
                }
            }
            spans.push((si, end));
            si = end + 1;
        }
        let top_of = |i: usize| mids[i] - staff_half_height(&s.staves[i]).max(if s.staves[i].lines == 1 { 1.0 } else { 0.0 });
        let bot_of = |i: usize| mids[i] + staff_half_height(&s.staves[i]).max(if s.staves[i].lines == 1 { 1.0 } else { 0.0 });
        // System start line.
        if s.staves.len() > 1 {
            c.line(x0, top_of(0), x0, bot_of(s.staves.len() - 1), ed.thin_barline_thickness);
        }
        for ui in plan.units.clone() {
            let u = &self.units[ui];
            let m = &s.measures[u.last];
            let x = self.unit_end_x(plan, ui);
            let mut kind = m.bar_end;
            // Double bar before a key change.
            if kind == BarType::Single && u.last + 1 < s.measures.len() && s.measures[u.last + 1].key_change {
                kind = BarType::Double;
            }
            let next_repeat = u.last + 1 < s.measures.len() && s.measures[u.last + 1].repeat_start && ui + 1 < plan.units.end;
            if next_repeat {
                kind = if kind == BarType::RepeatEnd { BarType::RepeatBoth } else { BarType::RepeatStart };
            }
            for &(a, b) in &spans {
                self.barline(c, x, top_of(a), bot_of(b), kind, &mids[a..=b], &s.staves[a..=b]);
            }
        }
        // Start-repeat at the beginning of the system.
        let first = &s.measures[self.units[plan.units.start].first];
        if first.repeat_start {
            let x = plan.unit_x[0] - 1.9;
            for &(a, b) in &spans {
                self.barline(c, x, top_of(a), bot_of(b), BarType::RepeatStart, &mids[a..=b], &s.staves[a..=b]);
            }
        }
    }

    fn barline(&self, c: &mut Canvas, x: f64, y0: f64, y1: f64, kind: BarType, mids: &[f64], staves: &[Staff]) {
        let ed = self.ed;
        let thin = ed.thin_barline_thickness;
        let thick = ed.thick_barline_thickness;
        let sep = ed.barline_separation;
        let dots = |c: &mut Canvas, x: f64| {
            for (i, st) in staves.iter().enumerate() {
                if st.lines >= 5 {
                    c.glyph("repeatDot", x, mids[i] - 0.5);
                    c.glyph("repeatDot", x, mids[i] + 0.5);
                }
            }
        };
        let dw = glyph("repeatDot").width();
        match kind {
            BarType::Single => c.line(x - thin / 2.0, y0, x - thin / 2.0, y1, thin),
            BarType::Dashed => c.dashed(x, y0, x, y1, thin, 0.5, 0.25),
            BarType::Invisible => {}
            BarType::Double => {
                c.line(x - thin / 2.0, y0, x - thin / 2.0, y1, thin);
                c.line(x - thin * 1.5 - sep, y0, x - thin * 1.5 - sep, y1, thin);
            }
            BarType::Final => {
                c.rect(x - thick, y0, thick, y1 - y0);
                let tx = x - thick - ed.thin_thick_barline_separation - thin / 2.0;
                c.line(tx, y0, tx, y1, thin);
            }
            BarType::RepeatEnd => {
                c.rect(x - thick, y0, thick, y1 - y0);
                let tx = x - thick - ed.thin_thick_barline_separation - thin / 2.0;
                c.line(tx, y0, tx, y1, thin);
                dots(c, tx - thin / 2.0 - ed.repeat_barline_dot_separation - dw);
            }
            BarType::RepeatStart => {
                let x = x + 0.2;
                c.rect(x, y0, thick, y1 - y0);
                let tx = x + thick + ed.thin_thick_barline_separation + thin / 2.0;
                c.line(tx, y0, tx, y1, thin);
                dots(c, tx + thin / 2.0 + ed.repeat_barline_dot_separation);
            }
            BarType::RepeatBoth => {
                let tx1 = x - thick / 2.0 - ed.thin_thick_barline_separation - thin / 2.0;
                c.line(tx1, y0, tx1, y1, thin);
                c.rect(x - thick / 2.0, y0, thick, y1 - y0);
                let tx2 = x + thick / 2.0 + ed.thin_thick_barline_separation + thin / 2.0;
                c.line(tx2, y0, tx2, y1, thin);
                dots(c, tx1 - thin / 2.0 - ed.repeat_barline_dot_separation - dw);
                dots(c, tx2 + thin / 2.0 + ed.repeat_barline_dot_separation);
            }
        }
    }

    fn draw_brackets(&self, c: &mut Canvas, mids: &[f64], x0: f64) {
        let s = self.s;
        let ed = self.ed;
        // Braces for multi-staff instruments.
        for p in &s.parts {
            if p.staves.len() > 1 && p.grouping == StaffGrouping::Brace {
                let top = mids[p.staves.start] - 2.0;
                let bot = mids[p.staves.end - 1] + 2.0;
                let h = bot - top;
                let g = glyph("brace");
                let scale = h / 4.0;
                let bx = x0 - 0.35 - g.width() * scale.sqrt().min(1.6);
                c.glyph_scaled("brace", bx, bot, scale.sqrt().min(1.6), scale);
            }
        }
        // Brackets for instrument families.
        for (a, b) in self.bracket_groups() {
            let top = mids[s.parts[a].staves.start] - staff_half_height(&s.staves[s.parts[a].staves.start]).max(1.0);
            let bot = mids[s.parts[b].staves.end - 1] + staff_half_height(&s.staves[s.parts[b].staves.end - 1]).max(1.0);
            let has_brace = s.parts[a..=b].iter().any(|p| p.staves.len() > 1);
            let bx = x0 - if has_brace { 2.3 } else { 1.0 };
            c.rect(bx, top - 0.25, ed.bracket_thickness, bot - top + 0.5);
            c.glyph("bracketTop", bx, top - 0.25);
            c.glyph("bracketBottom", bx, bot + 0.25);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_staff(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, sys_index: usize, m_first: usize, m_last: usize, x0: f64, x_end: f64) {
        let s = self.s;
        let st = &s.staves[si];
        let ed = self.ed;
        // Staff lines.
        for p in staff_line_positions(st.lines) {
            c.line(x0, ypos(p), x_end, ypos(p), ed.staff_line_thickness);
        }
        // Prefix: clef, key, time.
        let m0 = &s.measures[m_first];
        let mut x = x0 + 0.8;
        let clef = st.clef_at(m0.start);
        let ci = clef.info();
        c.glyph(ci.glyph, x, ypos(ci.glyph_pos));
        x += glyph(ci.glyph).width() + 1.0;
        let key = st.keys[m_first];
        if key.fifths() != 0 {
            x = self.draw_key(c, x, key, None, clef);
            x += 0.6;
        }
        if sys_index == 0 || m0.show_time {
            self.draw_time(c, x + 0.2, &m0.time, st);
        }
        let _ = x;

        // Measure number at system start.
        if si == 0 && sys_index > 0 && self.o.measure_numbers {
            c.text(x0, -staff_half_height(st) - 1.6, s.measures[m_first].number.to_string(), BAR_NUM_SIZE, "start", "italic", "measure-number");
        }

        // Mid-system key/time changes and clef changes.
        for ui in plan.units.clone().skip(1) {
            let u = &self.units[ui];
            let m = &s.measures[u.first];
            let mut cx = plan.unit_x[ui - plan.units.start] - u.change_width + 0.5;
            if m.key_change {
                let prev = st.keys[u.first - 1];
                let k = st.keys[u.first];
                cx = self.draw_key(c, cx, k, Some(prev), st.clef_at(m.start));
                cx += 0.6;
            }
            if m.show_time {
                self.draw_time(c, cx, &m.time, st);
            }
        }
        for (t, clef) in &st.clefs {
            if t.is_zero() {
                continue;
            }
            let mi = s.measure_at(*t);
            if mi < m_first || mi > m_last {
                continue;
            }
            if *t == s.measures[m_first].start {
                continue; // shown in the prefix
            }
            let info = clef.info();
            let ex = self.x_of(plan, *t, mi);
            let g = clef.change_glyph();
            let gx = if s.measures[mi].start == *t {
                // At a barline: draw just before it.
                ex - glyph(g).width() - 1.2
            } else {
                ex - glyph(g).width() - 0.8 - self.max_left_at(si, *t)
            };
            c.glyph(g, gx, ypos(info.glyph_pos));
        }

        // Events.
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if e.measure < m_first || e.measure > m_last {
                    continue;
                }
                self.draw_event(c, plan, si, vi, ei, e);
            }
            self.draw_beams(c, plan, si, vi, m_first, m_last);
            self.draw_ties(c, plan, si, vi, m_first, m_last, x0, x_end);
            self.draw_slurs(c, plan, si, vi, m_first, m_last, x_end);
            self.draw_tuplets(c, plan, si, vi, m_first, m_last);
        }
        // Expression layer: dynamics, hairpins, lyrics, chords, texts.
        self.draw_annotations(c, plan, si, m_first, m_last, x0, x_end, sys_index);
    }

    fn max_left_at(&self, si: usize, t: Frac) -> f64 {
        let st = &self.s.staves[si];
        let mut l: f64 = 0.0;
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if e.time == t {
                    l = l.max(self.shapes[si][vi][ei].left);
                }
            }
        }
        l
    }

    fn draw_key(&self, c: &mut Canvas, mut x: f64, key: Key, prev: Option<Key>, clef: crate::instruments::ClefKind) -> f64 {
        let info = clef.info();
        let place = |step: u8, sharp: bool| -> i32 {
            let lo = if sharp { info.sharp_lo } else { info.flat_lo };
            // Position of `step` within [lo, lo + 6]
            let mut pos = step as i32 + 28 - info.middle; // relative to middle, some octave
            while pos < lo {
                pos += 7;
            }
            while pos > lo + 6 {
                pos -= 7;
            }
            pos
        };
        let f = key.fifths();
        // Cancel with naturals when moving to C / open key.
        if let Some(p) = prev {
            let pf = p.fifths();
            if f == 0 && pf != 0 {
                for i in 0..pf.unsigned_abs().min(7) as usize {
                    let (step, sharp) = if pf > 0 { (SHARP_ORDER[i], true) } else { (FLAT_ORDER[i], false) };
                    c.glyph("accidentalNatural", x, ypos(place(step, sharp)));
                    x += glyph("accidentalNatural").width() + 0.1;
                }
                return x;
            }
        }
        for i in 0..f.unsigned_abs().min(7) as usize {
            let (step, sharp) = if f > 0 { (SHARP_ORDER[i], true) } else { (FLAT_ORDER[i], false) };
            let g = if sharp { "accidentalSharp" } else { "accidentalFlat" };
            c.glyph(g, x, ypos(place(step, sharp)));
            x += glyph(g).width() + 0.1;
        }
        x
    }

    fn draw_time(&self, c: &mut Canvas, x: f64, t: &crate::model::TimeSig, st: &Staff) {
        let w = self.time_sig_width(t);
        if let Some(sym) = t.symbol {
            let g = if sym == TimeSymbol::Common { "timeSigCommon" } else { "timeSigCutCommon" };
            c.glyph(g, x, 0.0);
            return;
        }
        let num = if t.groups.is_empty() { t.num.to_string() } else { t.groups.iter().map(|g| g.to_string()).collect::<Vec<_>>().join("+") };
        let den = t.den.to_string();
        let (yn, yd) = if st.lines == 1 { (-1.0, 1.0) } else { (-1.0, 1.0) };
        draw_digits(c, &num, x + (w - digits_width(&num)) / 2.0, yn, "timeSig");
        draw_digits(c, &den, x + (w - digits_width(&den)) / 2.0, yd, "timeSig");
    }

    fn draw_event(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, ei: usize, e: &Event) {
        let st = &self.s.staves[si];
        let sh = &self.shapes[si][vi][ei];
        let ed = self.ed;
        let x = self.x_of(plan, e.time, e.measure);
        match e.kind {
            EvKind::Skip => {}
            EvKind::Rest => {
                let g = rest_glyph(e.log);
                let mut pos = sh.rest_pos;
                if e.log >= 2 && e.log <= 3 && st.lines >= 5 {
                    pos = pos.max(-4).min(4);
                }
                c.glyph(g, x, ypos(pos));
                for d in 0..e.dots {
                    c.glyph("augmentationDot", x + glyph(g).width() + 0.35 + d as f64 * 0.5, ypos(pos | 1));
                }
                // Ledger line for whole/half rests outside the staff.
                if e.log <= 2 && (pos > 4 || pos < -4) && st.lines >= 5 {
                    let gw = glyph(g).width();
                    let ly = if e.log == 1 { ypos(pos) } else { ypos(pos) };
                    c.line(x - 0.4, ly, x + gw + 0.4, ly, ed.leger_line_thickness);
                }
                self.draw_articulations(c, x, sh.head_w.max(glyph(g).width()), e, sh, st, true);
            }
            EvKind::MeasureRest => {
                let ui = self.unit_of_measure[e.measure];
                let u = &self.units[ui];
                let start = plan.unit_x[ui - plan.units.start];
                let end = self.unit_end_x(plan, ui);
                if u.first != e.measure {
                    return; // drawn once for the whole multi-rest
                }
                if let Some(n) = u.multirest {
                    let y = 0.0;
                    let (l, r) = (start + 1.5, end - 1.5);
                    c.rect(l, y - 0.5, r - l, 1.0);
                    c.line(l, y - 1.0, l, y + 1.0, ed.thin_barline_thickness * 1.5);
                    c.line(r, y - 1.0, r, y + 1.0, ed.thin_barline_thickness * 1.5);
                    let num = n.to_string();
                    draw_digits(c, &num, (l + r) / 2.0 - digits_width(&num) / 2.0, -3.0, "timeSig");
                    return;
                }
                let m = &self.s.measures[e.measure];
                let g = if m.len >= Frac::int(2) { "restDoubleWhole" } else { "restWhole" };
                let gw = glyph(g).width();
                let cx = (start + end) / 2.0 - gw / 2.0;
                c.glyph(g, cx, ypos(sh.rest_pos));
                self.draw_articulations(c, cx, gw, e, sh, st, true);
            }
            EvKind::Note => self.draw_note(c, x, e, sh, st),
        }
    }

    fn draw_note(&self, c: &mut Canvas, x: f64, e: &Event, sh: &Shape, st: &Staff) {
        let ed = self.ed;
        let w = sh.head_w;
        let top_line = staff_half_height(st) as i32 * 2;
        // Ledger lines.
        if st.lines >= 5 {
            let hi = e.heads.iter().map(|h| h.pos).max().unwrap_or(0);
            let lo = e.heads.iter().map(|h| h.pos).min().unwrap_or(0);
            let min_dx = sh.head_dx.iter().cloned().fold(0.0, f64::min);
            let max_dx = sh.head_dx.iter().cloned().fold(0.0, f64::max);
            let ext = ed.leger_line_extension;
            let mut p = top_line + 2;
            while p <= hi {
                c.line(x + min_dx - ext, ypos(p), x + max_dx + w + ext, ypos(p), ed.leger_line_thickness);
                p += 2;
            }
            let mut p = -top_line - 2;
            while p >= lo {
                c.line(x + min_dx - ext, ypos(p), x + max_dx + w + ext, ypos(p), ed.leger_line_thickness);
                p -= 2;
            }
        }
        // Heads, accidentals, dots.
        let mut dot_positions: Vec<i32> = vec![];
        for (i, h) in e.heads.iter().enumerate() {
            let g = head_glyph(e.log, h.head);
            let hx = x + sh.head_dx[i];
            c.glyph(g, hx, ypos(h.pos));
            if let Some(Some(ax)) = sh.acc_dx.get(i) {
                let ag = acc_glyph(h.accidental.unwrap_or(0));
                let ax = x + ax;
                if h.cautionary {
                    let pl = glyph("accidentalParensLeft");
                    c.glyph("accidentalParensLeft", ax - pl.width(), ypos(h.pos));
                    c.glyph(ag, ax, ypos(h.pos));
                    c.glyph("accidentalParensRight", ax + glyph(ag).width(), ypos(h.pos));
                } else {
                    c.glyph(ag, ax, ypos(h.pos));
                }
            }
            if e.dots > 0 {
                let mut dp = if h.pos % 2 == 0 { h.pos + 1 } else { h.pos };
                if dot_positions.contains(&dp) {
                    dp -= 2;
                }
                if !dot_positions.contains(&dp) {
                    dot_positions.push(dp);
                    for d in 0..e.dots {
                        c.glyph("augmentationDot", x + sh.dot_x + d as f64 * 0.5, ypos(dp));
                    }
                }
            }
        }
        // Stem and flag (beamed stems are drawn with the beam).
        if let Some(dir) = sh.stem {
            if sh.beam.is_none() && e.log >= 2 {
                let (sx, y0, y1) = self.stem_geometry(x, e, sh, dir, None, st);
                c.line(sx, y0, sx, y1, ed.stem_thickness);
                if let Some(fg) = flag_glyph(e.log, dir == Dir::Up) {
                    c.glyph(fg, sx - ed.stem_thickness / 2.0, y1);
                }
            }
        }
        // Grace notes.
        if !e.graces.is_empty() {
            let gs = GRACE_SCALE;
            let n = e.graces.len();
            let acc_left = sh.acc_dx.iter().flatten().cloned().fold(0.0, f64::min);
            let mut gx = x + acc_left - 0.5 - n as f64 * 1.35 * (1.0 + gs) / 1.6;
            for gn in &e.graces {
                let hg = head_glyph(gn.log.min(3).max(3), Notehead::Normal);
                let hw = glyph(hg).width() * gs;
                let hi = gn.heads.iter().map(|h| h.pos).max().unwrap_or(0);
                let lo = gn.heads.iter().map(|h| h.pos).min().unwrap_or(0);
                for h in &gn.heads {
                    c.glyph_scaled(hg, gx, ypos(h.pos), gs, gs);
                    if let Some(a) = h.accidental {
                        let ag = acc_glyph(a);
                        c.glyph_scaled(ag, gx - glyph(ag).width() * gs - 0.15, ypos(h.pos), gs, gs);
                    }
                }
                let mut p = top_line + 2;
                while p <= hi {
                    c.line(gx - 0.2, ypos(p), gx + hw + 0.2, ypos(p), ed.leger_line_thickness);
                    p += 2;
                }
                let mut p = -top_line - 2;
                while p >= lo {
                    c.line(gx - 0.2, ypos(p), gx + hw + 0.2, ypos(p), ed.leger_line_thickness);
                    p -= 2;
                }
                let sx = gx + hw - ed.stem_thickness * gs / 2.0;
                let y0 = ypos(lo);
                let y1 = ypos(hi) - 3.5 * gs - 0.3;
                c.line(sx, y0, sx, y1, ed.stem_thickness * 0.8);
                if let Some(fg) = flag_glyph(gn.log.max(4), true) {
                    c.glyph_scaled(fg, sx - ed.stem_thickness * gs / 2.0, y1, gs, gs);
                }
                if gn.slash {
                    c.line(sx - 0.7, y1 + 1.6, sx + 0.9, y1 + 0.4, ed.stem_thickness);
                }
                gx += 1.35 * (1.0 + gs) / 1.6;
            }
        }
        self.draw_articulations(c, x, w, e, sh, st, false);
    }

    /// Returns (stem x, y at notehead end, y at free end).
    fn stem_geometry(&self, x: f64, e: &Event, _sh: &Shape, dir: Dir, beam_y: Option<f64>, _st: &Staff) -> (f64, f64, f64) {
        let ed = self.ed;
        let hg = glyph(head_glyph(e.log, e.heads.first().map(|h| h.head).unwrap_or_default()));
        let hi = e.heads.iter().map(|h| h.pos).max().unwrap_or(0);
        let lo = e.heads.iter().map(|h| h.pos).min().unwrap_or(0);
        let extra = match e.log {
            6 => 0.5,
            7 => 1.0,
            l if l >= 8 => 1.5,
            _ => 0.0,
        };
        match dir {
            Dir::Up => {
                let (ax, ay) = hg.anchor("stemUpSE").unwrap_or((hg.width(), -0.168));
                let sx = x + ax - ed.stem_thickness / 2.0;
                let y0 = ypos(lo) + ay;
                let mut y1 = ypos(hi) - 3.5 - extra;
                if hi <= -7 {
                    y1 = y1.min(0.0);
                }
                (sx, y0, beam_y.unwrap_or(y1))
            }
            Dir::Down => {
                let (ax, ay) = hg.anchor("stemDownNW").unwrap_or((0.0, 0.168));
                let sx = x + ax + ed.stem_thickness / 2.0;
                let y0 = ypos(hi) + ay;
                let mut y1 = ypos(lo) + 3.5 + extra;
                if lo >= 7 {
                    y1 = y1.max(0.0);
                }
                (sx, y0, beam_y.unwrap_or(y1))
            }
        }
    }

    fn draw_articulations(&self, c: &mut Canvas, x: f64, w: f64, e: &Event, sh: &Shape, st: &Staff, rest: bool) {
        if e.arts.is_empty() {
            return;
        }
        let half = staff_half_height(st);
        let hi = e.heads.iter().map(|h| h.pos).max().unwrap_or(sh.rest_pos);
        let lo = e.heads.iter().map(|h| h.pos).min().unwrap_or(sh.rest_pos);
        let stem_up = sh.stem == Some(Dir::Up);
        let multi_voice = st.voices.len() > 1;
        // Close articulations go on the notehead side; others above the staff.
        let close_above = if multi_voice { stem_up } else { !stem_up || rest };
        let mut y_close = if close_above { ypos(hi) - 1.0 } else { ypos(lo) + 1.0 };
        // If the stem is on that side, clear the stem end.
        if !rest && multi_voice {
            if let Some(dir) = sh.stem {
                let (_, _, y1) = self.stem_geometry(x, e, sh, dir, None, st);
                y_close = if close_above { y_close.min(y1 - 0.7) } else { y_close.max(y1 + 0.7) };
            }
        }
        let above_staff = |y: f64| y.min(-half - 1.2);
        let mut y_far_above = above_staff(ypos(hi) - 1.5);
        if stem_up && !rest {
            let (_, _, y1) = self.stem_geometry(x, e, sh, Dir::Up, None, st);
            y_far_above = y_far_above.min(y1 - 1.0);
        }
        let far_below = multi_voice && !stem_up;
        let mut y_far = if far_below { (ypos(lo) + 1.5).max(half + 1.2) } else { y_far_above };
        let cx = x + w / 2.0;
        for a in &e.arts {
            if matches!(a, Articulation::Breath) {
                c.glyph("breathMarkComma", x + w + 0.8, -half - 0.6);
                continue;
            }
            if matches!(a, Articulation::Caesura) {
                c.glyph("caesura", x + w + 0.8, -half);
                continue;
            }
            let close = art_is_close(*a) && !rest;
            let above = if close { close_above } else { !far_below };
            let Some(gn) = art_glyph(*a, above) else { continue };
            let g = glyph(gn);
            let gx = cx - g.width() / 2.0 - g.bbox[0];
            if close {
                let mut y = y_close;
                // Staccato and tenuto inside the staff avoid lines.
                let inside = y.abs() < half;
                if inside && matches!(a, Articulation::Staccato | Articulation::Tenuto | Articulation::Staccatissimo) {
                    let p = (-y * 2.0).round() as i32;
                    if p % 2 == 0 {
                        y += if close_above { -0.5 } else { 0.5 };
                    }
                }
                if matches!(a, Articulation::Accent) && y.abs() < half + 0.5 {
                    y = if close_above { -half - 0.9 } else { half + 0.9 };
                }
                // Glyph is drawn so that its center sits at y.
                let gy = y + (g.bbox[1] + g.bbox[3]) / 2.0;
                c.glyph(gn, gx, gy);
                let hgt = g.bbox[3] - g.bbox[1];
                y_close += if close_above { -(hgt + 0.4) } else { hgt + 0.4 };
                if close_above {
                    y_far = y_far.min(y_close - 0.2);
                }
            } else {
                // y_far is the baseline: above → glyph bottom sits on it.
                let gy = if above { y_far - (-g.bbox[1]).max(0.0) } else { y_far + g.bbox[3] };
                c.glyph(gn, gx, gy);
                let hgt = g.bbox[3] - g.bbox[1];
                y_far += if above { -(hgt + 0.4) } else { hgt + 0.4 };
            }
        }
    }

    fn draw_beams(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, m_first: usize, m_last: usize) {
        let ed = self.ed;
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        for g in &self.beams[si][vi] {
            let evs: Vec<usize> = g.events.iter().cloned().filter(|&i| v.events[i].kind == EvKind::Note).collect();
            if evs.len() < 2 {
                continue;
            }
            let m = v.events[evs[0]].measure;
            if m < m_first || m > m_last {
                continue;
            }
            let up = g.dir == Dir::Up;
            // Stem x and note-end y for each note.
            let mut pts = vec![];
            for &i in &evs {
                let e = &v.events[i];
                let x = self.x_of(plan, e.time, e.measure);
                let (sx, y0, _) = self.stem_geometry(x, e, &self.shapes[si][vi][i], g.dir, None, st);
                let far = if up { ypos(e.heads.iter().map(|h| h.pos).max().unwrap_or(0)) } else { ypos(e.heads.iter().map(|h| h.pos).min().unwrap_or(0)) };
                pts.push((sx, y0, far, e.log));
            }
            let levels_max = evs.iter().map(|&i| v.events[i].log.saturating_sub(3)).max().unwrap_or(1) as f64;
            let (xa, xb) = (pts[0].0, pts.last().unwrap().0);
            let dy_notes = pts.last().unwrap().2 - pts[0].2;
            let mut slope_total = (dy_notes * 0.5).clamp(-1.0, 1.0);
            // Flat beam if inner notes are more extreme than both ends.
            let inner_extreme = pts[1..pts.len() - 1].iter().any(|p| if up { p.2 < pts[0].2.min(pts.last().unwrap().2) } else { p.2 > pts[0].2.max(pts.last().unwrap().2) });
            if inner_extreme || (pts[0].2 - pts.last().unwrap().2).abs() < 0.01 {
                slope_total = 0.0;
            }
            let slope = if xb > xa { slope_total / (xb - xa) } else { 0.0 };
            let min_len = 3.25 + 0.75 * (levels_max - 1.0);
            // Choose beam intercept so that every stem is at least min_len long.
            let mut b = if up { f64::INFINITY } else { f64::NEG_INFINITY };
            for p in &pts {
                let need = if up { p.2 - min_len } else { p.2 + min_len };
                let yb = need - slope * (p.0 - xa);
                b = if up { b.min(yb) } else { b.max(yb) };
            }
            // Beams far outside the staff reach the middle line.
            if up && b + slope * (xb - xa) / 2.0 > 0.0 && pts.iter().all(|p| p.2 > 3.0) {
                b = b.min(0.0);
            }
            if !up && b + slope * (xb - xa) / 2.0 < 0.0 && pts.iter().all(|p| p.2 < -3.0) {
                b = b.max(0.0);
            }
            let beam_y = |x: f64| b + slope * (x - xa);
            let th = ed.beam_thickness;
            let gap = th + ed.beam_spacing;
            let dir_in = if up { 1.0 } else { -1.0 };
            // Stems.
            for p in &pts {
                c.line(p.0, p.1, p.0, beam_y(p.0), ed.stem_thickness);
            }
            let half_stem = ed.stem_thickness / 2.0;
            // Beam segments per level.
            let max_level = evs.iter().map(|&i| v.events[i].log.saturating_sub(3)).max().unwrap_or(1);
            for level in 1..=max_level {
                let off = (level as f64 - 1.0) * gap * dir_in;
                let mut k = 0;
                while k < evs.len() {
                    if v.events[evs[k]].log.saturating_sub(3) < level {
                        k += 1;
                        continue;
                    }
                    let start = k;
                    while k + 1 < evs.len() && v.events[evs[k + 1]].log.saturating_sub(3) >= level {
                        k += 1;
                    }
                    let end = k;
                    let (x1, x2) = if start == end {
                        // Partial beam (hook).
                        let px = pts[start].0;
                        let hook = 1.1;
                        let left = if start == evs.len() - 1 {
                            true
                        } else if start == 0 {
                            false
                        } else {
                            let prev = &v.events[evs[start - 1]];
                            prev.dots > 0 || prev.log < v.events[evs[start]].log
                        };
                        if left { (px - hook, px + half_stem) } else { (px - half_stem, px + hook) }
                    } else {
                        (pts[start].0 - half_stem, pts[end].0 + half_stem)
                    };
                    let (y1, y2) = (beam_y(x1) + off, beam_y(x2) + off);
                    c.poly(vec![(x1, y1), (x2, y2), (x2, y2 + th * dir_in), (x1, y1 + th * dir_in)]);
                    k += 1;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_ties(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, m_first: usize, m_last: usize, x0: f64, x_end: f64) {
        let ed = self.ed;
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        let multi = st.voices.len() > 1;
        for (ei, e) in v.events.iter().enumerate() {
            if e.kind != EvKind::Note {
                continue;
            }
            let in_sys = e.measure >= m_first && e.measure <= m_last;
            let sh = &self.shapes[si][vi][ei];
            let n = e.heads.len();
            for (hi, h) in e.heads.iter().enumerate() {
                // Direction: away from the stem; chords split.
                let up = if n > 1 {
                    if hi * 2 >= n { true } else { false }
                } else if multi {
                    sh.stem == Some(Dir::Up)
                } else {
                    sh.stem != Some(Dir::Up)
                };
                let sign = if up { -1.0 } else { 1.0 };
                // Incoming tie at the start of the system.
                if e.tie_in && in_sys && e.measure == m_first && e.time == self.s.measures[m_first].start && ei > 0 {
                    let prev = &v.events[ei - 1];
                    if prev.measure < m_first && prev.heads.iter().any(|p| p.written == h.written && p.tie) {
                        let x = self.x_of(plan, e.time, e.measure);
                        let xs = (x - 3.0).max(x0 + plan.prefix - 1.0);
                        let y = ypos(h.pos) + sign * 0.55;
                        c.curve(xs, y, x - 0.15, y, sign * 0.7, ed.tie_midpoint_thickness, ed.tie_endpoint_thickness);
                    }
                }
                if !h.tie || !in_sys {
                    continue;
                }
                let x = self.x_of(plan, e.time, e.measure) + sh.head_dx[hi];
                let next = v.events.get(ei + 1).filter(|n| n.kind == EvKind::Note && n.heads.iter().any(|nh| nh.written.diatonic() == h.written.diatonic()));
                let y = ypos(h.pos) + sign * 0.55;
                let x1 = x + sh.head_w + 0.15;
                let x2 = match next {
                    Some(n) if n.measure <= m_last => self.x_of(plan, n.time, n.measure) - 0.15,
                    Some(_) => x_end - 0.3,
                    None => x1 + 2.0,
                };
                if x2 <= x1 {
                    continue;
                }
                let h_curve = (0.25 * (x2 - x1)).clamp(0.45, 1.2);
                c.curve(x1, y, x2, y, sign * h_curve, ed.tie_midpoint_thickness, ed.tie_endpoint_thickness);
            }
        }
    }

    fn draw_slurs(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, m_first: usize, m_last: usize, x_end: f64) {
        let ed = self.ed;
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        let multi = st.voices.len() > 1;
        for &(a, b) in &v.slurs {
            let ea = &v.events[a];
            let eb = &v.events[b];
            if eb.measure < m_first || ea.measure > m_last {
                continue;
            }
            let sa = &self.shapes[si][vi][a];
            let sb = &self.shapes[si][vi][b];
            let above = if multi {
                sa.stem == Some(Dir::Up)
            } else {
                !(sa.stem == Some(Dir::Up) && sb.stem == Some(Dir::Up))
            };
            let sign = if above { -1.0 } else { 1.0 };
            let end_y = |e: &Event, sh: &Shape, x: f64| -> f64 {
                let p = if above { e.heads.iter().map(|h| h.pos).max() } else { e.heads.iter().map(|h| h.pos).min() }.unwrap_or(0);
                let mut y = ypos(p) + sign * 1.0;
                // If the stem is on the slur side, attach near the stem end.
                if let Some(dir) = sh.stem {
                    if (dir == Dir::Up) == above && e.log >= 2 && !e.heads.is_empty() {
                        let (_, _, y1) = self.stem_geometry(x, e, sh, dir, None, st);
                        y = y1 + sign * 0.5;
                        let _ = y;
                        y = if above { (ypos(p) - 1.0).min(y1 + 1.2) } else { (ypos(p) + 1.0).max(y1 - 1.2) };
                    }
                }
                y
            };
            let starts_here = ea.measure >= m_first;
            let ends_here = eb.measure <= m_last;
            let (x1, y1) = if starts_here {
                let x = self.x_of(plan, ea.time, ea.measure);
                (x + sa.head_w / 2.0 + 0.1, end_y(ea, sa, x))
            } else {
                let x = plan.unit_x[0] - 0.5;
                (x, sign * 3.0)
            };
            let (x2, y2) = if ends_here {
                let x = self.x_of(plan, eb.time, eb.measure);
                (x + sb.head_w / 2.0 - 0.1, end_y(eb, sb, x))
            } else {
                (x_end - 0.5, if starts_here { y1 } else { sign * 3.0 })
            };
            if x2 <= x1 + 0.5 {
                continue;
            }
            // Nested/overlapping slurs: lift this slur above the ones it encloses
            // (or that share an endpoint and are shorter).
            let depth = v
                .slurs
                .iter()
                .filter(|&&(c, d)| (c, d) != (a, b) && c >= a && d <= b && (d - c) < (b - a))
                .count() as f64;
            let (y1, y2) = (y1 + sign * 1.0 * depth, y2 + sign * 1.0 * depth);
            let len = x2 - x1;
            let mut h = (len * 0.12).clamp(0.9, 2.8);
            // Clear intermediate notes.
            for k in (a + 1)..b {
                let e = &v.events[k];
                if e.kind != EvKind::Note || e.measure < m_first || e.measure > m_last {
                    continue;
                }
                let sh = &self.shapes[si][vi][k];
                let x = self.x_of(plan, e.time, e.measure) + sh.head_w / 2.0;
                let t = ((x - x1) / len).clamp(0.05, 0.95);
                let line_y = y1 + (y2 - y1) * t;
                let p = if above { e.heads.iter().map(|h| h.pos).max() } else { e.heads.iter().map(|h| h.pos).min() }.unwrap_or(0);
                let mut obstacle = ypos(p) + sign * 0.9;
                if let Some(dir) = sh.stem {
                    if (dir == Dir::Up) == above {
                        let (_, _, ys) = self.stem_geometry(x, e, sh, dir, None, st);
                        obstacle = if above { obstacle.min(ys - 0.3) } else { obstacle.max(ys + 0.3) };
                    }
                }
                let need = (obstacle - line_y) * sign; // >0 means obstacle protrudes beyond the line
                if need > 0.0 {
                    let curve_disp = 3.0 * t * (1.0 - t);
                    h = h.max((need + 0.3) / curve_disp);
                }
            }
            h = (h + depth * 0.5).min(6.0);
            c.curve(x1, y1, x2, y2, sign * h, ed.slur_midpoint_thickness, ed.slur_endpoint_thickness);
        }
    }

    fn draw_tuplets(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, m_first: usize, m_last: usize) {
        let ed = self.ed;
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        for t in &v.tuplets {
            let ea = &v.events[t.first];
            let eb = &v.events[t.last];
            if ea.measure < m_first || eb.measure > m_last {
                continue;
            }
            // Stem direction of the majority decides the side.
            let ups = (t.first..=t.last).filter(|&i| self.shapes[si][vi][i].stem == Some(Dir::Up)).count();
            let notes = (t.first..=t.last).filter(|&i| v.events[i].kind == EvKind::Note).count();
            let above = ups * 2 >= notes;
            let sign = if above { -1.0 } else { 1.0 };
            // Fully beamed tuplets get just a number.
            let beam = self.shapes[si][vi][t.first].beam;
            let beamed = beam.is_some() && (t.first..=t.last).all(|i| self.shapes[si][vi][i].beam == beam || v.events[i].kind != EvKind::Note) && {
                let g = &self.beams[si][vi][beam.unwrap()];
                g.events.first() == Some(&t.first) && g.events.last() == Some(&t.last)
            };
            let xa = self.x_of(plan, ea.time, ea.measure) - 0.2;
            let xb = self.x_of(plan, eb.time, eb.measure) + self.shapes[si][vi][t.last].head_w + 0.2;
            // Extreme y over the tuplet's notes and stems.
            let mut ext: f64 = if above { -2.5 } else { 2.5 };
            for i in t.first..=t.last {
                let e = &v.events[i];
                let sh = &self.shapes[si][vi][i];
                let x = self.x_of(plan, e.time, e.measure);
                for h in &e.heads {
                    let y = ypos(h.pos);
                    ext = if above { ext.min(y - 1.0) } else { ext.max(y + 1.0) };
                }
                if let Some(dir) = sh.stem {
                    if (dir == Dir::Up) == above {
                        let (_, _, y1) = self.stem_geometry(x, e, sh, dir, None, st);
                        let extra = if beamed { 1.0 } else { 0.6 };
                        ext = if above { ext.min(y1 - extra) } else { ext.max(y1 + extra) };
                    }
                }
            }
            if beamed {
                // Beams can sit beyond the nominal stem end; add room.
                ext += sign * 0.8;
            }
            let label = t.num.to_string();
            let lw = digits_width_tuplet(&label);
            let mid = (xa + xb) / 2.0;
            let yb = ext;
            if !beamed {
                let th = ed.tuplet_bracket_thickness;
                let gap = lw / 2.0 + 0.4;
                c.line(xa, yb, mid - gap, yb, th);
                c.line(mid + gap, yb, xb, yb, th);
                c.line(xa, yb, xa, yb - sign * 0.7, th);
                c.line(xb, yb, xb, yb - sign * 0.7, th);
            }
            let ny = if beamed { if above { yb } else { yb + 1.4 } } else { yb + 0.7 };
            draw_digits(c, &label, mid - lw / 2.0, ny, "tuplet");
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_annotations(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize, x0: f64, x_end: f64, _sys_index: usize) {
        let s = self.s;
        let st = &s.staves[si];
        let part = &s.parts[st.part];
        let half = staff_half_height(st).max(1.0);
        let vocal = part.family == Family::Voice || st.verses > 0;
        let in_sys = |m: usize| m >= m_first && m <= m_last;

        // Current extents of notation (before annotations).
        let note_top = c.min_y.min(-half);
        let note_bot = c.max_y.max(half);

        // Dynamics line: below the staff (above for vocal staves).
        let dyn_below = !vocal;
        let dyn_y = if dyn_below { (half + 2.9).max(note_bot + 1.9) } else { (-half - 2.0).min(note_top - 1.2) };
        let mut has_dyn_below = false;
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if !in_sys(e.measure) || e.dynamics.is_empty() {
                    continue;
                }
                let x = self.x_of(plan, e.time, e.measure);
                let w = self.shapes[si][vi][ei].head_w;
                let mut dx = x + w / 2.0;
                let total: f64 = e.dynamics.iter().map(|d| dynamic_width(d) + 0.4).sum::<f64>() - 0.4;
                dx -= total / 2.0;
                for d in &e.dynamics {
                    dx = draw_dynamic(c, d, dx, dyn_y) + 0.4;
                }
                has_dyn_below |= dyn_below;
            }
            // Hairpins. Overlapping ones are stacked in lanes away from the staff.
            let mut lanes: Vec<(usize, usize, usize)> = vec![(0, 0, 0); v.hairpins.len()]; // (start, end, lane)
            let mut order: Vec<usize> = (0..v.hairpins.len()).collect();
            order.sort_by_key(|&i| (v.hairpins[i].start, std::cmp::Reverse(v.hairpins[i].end)));
            let mut placed: Vec<(usize, usize, usize)> = vec![];
            for &i in &order {
                let h = &v.hairpins[i];
                let lane = (0..)
                    .find(|l| !placed.iter().any(|&(s, e, ll)| ll == *l && s < h.end && h.start < e))
                    .unwrap();
                placed.push((h.start, h.end, lane));
                lanes[i] = (h.start, h.end, lane);
            }
            for (hi, h) in v.hairpins.iter().enumerate() {
                let lane = lanes[hi].2 as f64;
                let ea = &v.events[h.start];
                let eb = &v.events[h.end];
                if eb.measure < m_first || ea.measure > m_last {
                    continue;
                }
                let starts = in_sys(ea.measure);
                let ends = in_sys(eb.measure);
                let xa = if starts {
                    let x = self.x_of(plan, ea.time, ea.measure);
                    let w = self.shapes[si][vi][h.start].head_w;
                    if ea.dynamics.is_empty() { x } else { x + w / 2.0 + ea.dynamics.iter().map(|d| dynamic_width(d)).sum::<f64>() / 2.0 + 0.6 }
                } else {
                    x0 + plan.prefix
                };
                let xb = if ends {
                    let x = self.x_of(plan, eb.time, eb.measure);
                    let w = self.shapes[si][vi][h.end].head_w;
                    if eb.dynamics.is_empty() {
                        x + w + 0.3
                    } else {
                        x + w / 2.0 - eb.dynamics.iter().map(|d| dynamic_width(d)).sum::<f64>() / 2.0 - 0.6
                    }
                } else {
                    x_end - 0.5
                };
                if xb <= xa + 0.5 {
                    continue;
                }
                let yc = dyn_y - 0.55 + lane * if dyn_below { 1.6 } else { -1.6 };
                let open = 0.55;
                let t = self.ed.hairpin_thickness;
                let (open_l, open_r) = if h.cresc {
                    (if starts { 0.0 } else { open * 0.5 }, if ends { open } else { open * 0.8 })
                } else {
                    (if starts { open } else { open * 0.8 }, if ends { 0.0 } else { open * 0.5 })
                };
                c.line(xa, yc - open_l, xb, yc - open_r, t);
                c.line(xa, yc + open_l, xb, yc + open_r, t);
                has_dyn_below |= dyn_below;
            }
        }

        // Pedal marks below dynamics.
        let ped_y = if has_dyn_below { dyn_y + 2.6 } else { (half + 3.0).max(note_bot + 2.0) };
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if !in_sys(e.measure) {
                    continue;
                }
                if let Some(down) = e.pedal {
                    let x = self.x_of(plan, e.time, e.measure);
                    let _ = (vi, ei);
                    if down {
                        c.glyph("keyboardPedalPed", x - 0.3, ped_y);
                    } else {
                        c.glyph("keyboardPedalUp", x, ped_y);
                    }
                }
            }
        }

        // Lyrics.
        let lyric_base = if vocal {
            let b = c.max_y.max(half);
            (half + 3.6).max(b + 2.4)
        } else {
            c.max_y + 2.4
        };
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if !in_sys(e.measure) {
                    continue;
                }
                for (verse, l) in e.lyrics.iter().enumerate() {
                    let Some(l) = l else { continue };
                    let y = lyric_base + verse as f64 * LYRIC_SIZE * 1.25;
                    let x = self.x_of(plan, e.time, e.measure);
                    let w = self.shapes[si][vi][ei].head_w;
                    let cx = x + w / 2.0;
                    c.text(cx, y, l.text.clone(), LYRIC_SIZE, "middle", "normal", "lyric");
                    let tw = text_width(&l.text, LYRIC_SIZE, false);
                    let right = cx + tw / 2.0;
                    if l.hyphen {
                        // Find the next syllable in this verse.
                        let next = v.events[ei + 1..].iter().enumerate().find(|(_, n)| n.lyrics.get(verse).map_or(false, |x| x.is_some()));
                        let nx = match next {
                            Some((k, n)) if in_sys(n.measure) => {
                                let nt = &n.lyrics[verse].as_ref().unwrap().text;
                                self.x_of(plan, n.time, n.measure) + self.shapes[si][vi][ei + 1 + k].head_w / 2.0 - text_width(nt, LYRIC_SIZE, false) / 2.0
                            }
                            _ => x_end,
                        };
                        let gap = nx - right;
                        if gap > 0.5 {
                            let hw = 0.6f64.min(gap * 0.5);
                            let hx = right + gap / 2.0 - hw / 2.0;
                            c.line(hx, y - LYRIC_SIZE * 0.25, hx + hw, y - LYRIC_SIZE * 0.25, self.ed.lyric_line_thickness * 1.2);
                        }
                    }
                    if let Some(until) = l.extend_until {
                        let eu = &v.events[until];
                        let ex = if in_sys(eu.measure) {
                            self.x_of(plan, eu.time, eu.measure) + self.shapes[si][vi][until].head_w
                        } else {
                            x_end
                        };
                        if ex > right + 0.6 {
                            c.line(right + 0.25, y + 0.15, ex, y + 0.15, self.ed.lyric_line_thickness);
                        }
                    }
                }
            }
        }

        // Expression texts and chord symbols above / below.
        let mut above_y = c.min_y.min(-half) - 0.8;
        let mut has_chords = false;
        for v in &st.voices {
            for e in &v.events {
                if in_sys(e.measure) && e.chord_symbol.is_some() {
                    has_chords = true;
                }
            }
        }
        if has_chords {
            let chord_y = (above_y - 0.4).min(-half - 2.2);
            for v in &st.voices {
                for e in &v.events {
                    if !in_sys(e.measure) {
                        continue;
                    }
                    if let Some(cs) = &e.chord_symbol {
                        let x = self.x_of(plan, e.time, e.measure);
                        c.text(x, chord_y, chord_text(cs), CHORD_SIZE, "start", "normal", "chord");
                    }
                }
            }
            above_y = chord_y - CHORD_SIZE;
        }
        let below_base = c.max_y.max(half) + 2.2;
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if !in_sys(e.measure) {
                    continue;
                }
                let x = self.x_of(plan, e.time, e.measure);
                let _ = (vi, ei);
                let mut ya = above_y;
                let mut yb = below_base;
                for (t, above) in &e.texts {
                    if *above {
                        c.text(x, ya, t.clone(), EXPR_SIZE, "start", "italic", "expression");
                        ya -= EXPR_SIZE * 1.1;
                    } else {
                        c.text(x, yb, t.clone(), EXPR_SIZE, "start", "italic", "expression");
                        yb += EXPR_SIZE * 1.1;
                    }
                }
            }
        }

        // Ottava brackets.
        for (vi, v) in st.voices.iter().enumerate() {
            let mut k = 0;
            while k < v.events.len() {
                let o = v.events[k].ottava;
                if o == 0 || !in_sys(v.events[k].measure) {
                    k += 1;
                    continue;
                }
                let start = k;
                while k + 1 < v.events.len() && v.events[k + 1].ottava == o && in_sys(v.events[k + 1].measure) {
                    k += 1;
                }
                let ea = &v.events[start];
                let eb = &v.events[k];
                let xa = self.x_of(plan, ea.time, ea.measure);
                let xb = self.x_of(plan, eb.time, eb.measure) + self.shapes[si][vi][k].head_w;
                let label = match o {
                    1 => "8va",
                    -1 => "8vb",
                    2 => "15ma",
                    -2 => "15mb",
                    _ => "8va",
                };
                let y = if o > 0 { c.min_y.min(-half) - 0.6 } else { c.max_y.max(half) + 1.8 };
                c.text(xa, y, label, EXPR_SIZE, "start", "italic", "ottava");
                let lx = xa + text_width(label, EXPR_SIZE, false) + 0.3;
                let ly = y - EXPR_SIZE * 0.35;
                if xb > lx {
                    c.dashed(lx, ly, xb, ly, OCTAVE_LINE, 0.6, 0.4);
                    let hook = if o > 0 { 0.8 } else { -0.8 };
                    c.line(xb, ly, xb, ly + hook, OCTAVE_LINE);
                }
                k += 1;
            }
        }

        // System-level marks on the top staff only.
        if si == 0 {
            let mut top = c.min_y.min(-half) - 1.0;
            // Volta brackets.
            let mut mi = m_first;
            while mi <= m_last {
                let m = &s.measures[mi];
                if let Some(label) = &m.volta {
                    let mut end = mi;
                    while end < m_last && !matches!(s.measures[end].bar_end, BarType::RepeatEnd | BarType::Final | BarType::Double) && s.measures[end + 1].volta.is_none() {
                        end += 1;
                    }
                    let xa = plan.unit_x[self.unit_of_measure[mi] - plan.units.start] - 0.2;
                    let xb = self.unit_end_x(plan, self.unit_of_measure[end]) - 0.4;
                    let y = top - 1.0;
                    let t = self.ed.repeat_ending_line_thickness;
                    c.line(xa, y, xb, y, t);
                    c.line(xa, y, xa, y + 2.0, t);
                    if matches!(s.measures[end].bar_end, BarType::RepeatEnd) {
                        c.line(xb, y, xb, y + 2.0, t);
                    }
                    c.text(xa + 0.5, y + 1.6, label.clone(), EXPR_SIZE * 0.9, "start", "bold", "volta");
                    mi = end + 1;
                    continue;
                }
                mi += 1;
            }
            top = c.min_y.min(-half) - 1.0;
            let mut marks: Vec<&(Frac, Mark)> = s.marks.iter().collect();
            // Rehearsal marks first so tempo text follows them.
            marks.sort_by_key(|(t, m)| (*t, !matches!(m, Mark::Rehearsal(_))));
            let mut cursor: Option<(Frac, f64)> = None;
            for (t, mark) in marks {
                let mi = s.measure_at(*t);
                if !in_sys(mi) {
                    continue;
                }
                let at_start = *t == s.measures[mi].start;
                let mut x = if at_start && mi == m_first { x0 } else { self.x_of(plan, *t, mi) };
                if let Some((ct, cx)) = cursor {
                    if ct == *t {
                        x = x.max(cx);
                    }
                }
                match mark {
                    Mark::Tempo(tp) => {
                        let y = top - 0.6;
                        let mut tx = x;
                        if let Some(text) = &tp.text {
                            c.text(tx, y, text.clone(), TEMPO_SIZE, "start", "bold", "tempo");
                            tx += text_width(text, TEMPO_SIZE, true) + 0.8;
                        }
                        if let (Some(beat), Some(bpm)) = (&tp.beat, &tp.bpm) {
                            let paren = tp.text.is_some();
                            if paren {
                                c.text(tx, y, "(", TEMPO_SIZE * 0.9, "start", "normal", "tempo");
                                tx += 0.7;
                            }
                            let g = match beat.log {
                                0 => "metNoteDoubleWhole",
                                1 => "metNoteWhole",
                                2 => "metNoteHalfUp",
                                3 => "metNoteQuarterUp",
                                4 => "metNote8thUp",
                                _ => "metNote16thUp",
                            };
                            let sc = 0.8;
                            c.glyph_scaled(g, tx, y - 0.1, sc, sc);
                            tx += glyph(g).width() * sc + 0.2;
                            for _ in 0..beat.dots {
                                c.glyph_scaled("metAugmentationDot", tx, y - 0.1, sc, sc);
                                tx += 0.6;
                            }
                            let s = format!(" = {bpm}{}", if paren { ")" } else { "" });
                            c.text(tx, y, s, TEMPO_SIZE * 0.9, "start", "normal", "tempo");
                        }
                    }
                    Mark::Rehearsal(label) => {
                        let y = top - 0.8;
                        let w = text_width(label, TEMPO_SIZE, true);
                        c.stroke_rect(x - 0.4, y - TEMPO_SIZE * 0.85, w + 0.8, TEMPO_SIZE * 1.1, 0.16);
                        c.text(x, y, label.clone(), TEMPO_SIZE, "start", "bold", "rehearsal");
                        cursor = Some((*t, x + w + 1.4));
                    }
                    Mark::Segno => {
                        c.glyph("segno", x, top - 0.6);
                        cursor = Some((*t, x + glyph("segno").width() + 0.8));
                    }
                    Mark::Coda => {
                        c.glyph("coda", x, top - 0.6);
                        cursor = Some((*t, x + glyph("coda").width() + 0.8));
                    }
                }
            }
        }
    }
}

const OCTAVE_LINE: f64 = 0.16;

fn staff_line_positions(lines: u8) -> Vec<i32> {
    match lines {
        0 => vec![],
        1 => vec![0],
        2 => vec![-2, 2],
        3 => vec![-2, 0, 2],
        4 => vec![-3, -1, 1, 3],
        n => {
            let n = n as i32;
            (0..n).map(|i| (i - (n - 1) / 2) * 2).collect()
        }
    }
}

fn staff_half_height(st: &Staff) -> f64 {
    let ps = staff_line_positions(st.lines);
    ps.iter().map(|p| p.abs()).max().unwrap_or(0) as f64 / 2.0
}

fn digits_width(s: &str) -> f64 {
    s.chars()
        .map(|c| match c {
            '+' => glyph("timeSigPlus").width(),
            d => glyph(&format!("timeSig{d}")).width(),
        })
        .sum()
}

fn digits_width_tuplet(s: &str) -> f64 {
    s.chars().map(|d| glyph(&format!("tuplet{d}")).width()).sum()
}

fn draw_digits(c: &mut Canvas, s: &str, mut x: f64, y: f64, family: &str) {
    for ch in s.chars() {
        let name = match ch {
            '+' => "timeSigPlus".to_string(),
            d => format!("{family}{d}"),
        };
        let g = glyph(&name);
        c.glyph(g.name, x, y);
        x += g.width();
    }
}

fn dynamic_glyphs(d: &str) -> Vec<&'static str> {
    d.chars()
        .filter_map(|ch| {
            Some(match ch {
                'p' => "dynamicPiano",
                'm' => "dynamicMezzo",
                'f' => "dynamicForte",
                'r' => "dynamicRinforzando",
                's' => "dynamicSforzando",
                'z' => "dynamicZ",
                'n' => "dynamicNiente",
                _ => return None,
            })
        })
        .collect()
}

fn dynamic_width(d: &str) -> f64 {
    dynamic_glyphs(d).iter().map(|g| glyph(g).advance.max(glyph(g).width()) * 0.95).sum()
}

fn draw_dynamic(c: &mut Canvas, d: &str, mut x: f64, y: f64) -> f64 {
    for g in dynamic_glyphs(d) {
        c.glyph(g, x, y);
        x += glyph(g).advance.max(glyph(g).width()) * 0.95;
    }
    x
}

/// Prettify chord symbol text: accidentals after roots become ♭ / ♯.
pub fn chord_text(s: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        let after_root = i > 0 && matches!(chars[i - 1], 'A'..='G');
        match ch {
            'b' if after_root => out.push('♭'),
            '#' => out.push('♯'),
            _ => out.push(ch),
        }
    }
    out
}
