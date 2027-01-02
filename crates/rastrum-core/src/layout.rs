//! The engraver: horizontal spacing, line breaking, justification, vertical
//! stacking and drawing of all notation elements.
//!
//! Coordinates are in staff spaces. While drawing a staff, y = 0 is the staff's
//! middle line and y grows downwards; a staff position `pos` (half-spaces above
//! the middle line) is at y = -pos / 2.
//!
//! Every tunable distance comes from [`Style`]; see the style reference.

use std::collections::{BTreeMap, HashMap};

use crate::ast::{Articulation, BarType, DynPlace, Markup, Placement, SymbolKind, TextSize};
use crate::glyphs::{defaults, glyph, EngravingDefaults};
use crate::instruments::{Family, Notehead, StaffGrouping};
use crate::model::{Bar, Dir, EvKind, Event, Mark, Score, Staff, TimeSig, TimeSymbol, Voice};
use crate::pitch::{Frac, Key, FLAT_ORDER, SHARP_ORDER};
use crate::measure::{Extent, Text};
use crate::render::{markup_dynamics, text_width, Canvas, Drawn, Enclosure, InlineGlyphs, Output, PageOut, Spread, SystemOut, TextItem};
use crate::rules::FieldValue;
use crate::salzedo::SignPlace;
use crate::style::Style;
use crate::tweak::{self, Obj, Tweak};
use crate::Options;
use places::StaffSet;

mod places;
mod diagram;
mod fingering;
mod jamb;
mod lines;
mod object_texts;
pub(crate) use lines::spread_words;
pub(crate) use object_texts::pedal_end;
mod slice;
mod tab;
mod texts;
pub(crate) use tab::fret_labels;
mod techniques;
mod turns;

/// Space between a clef change drawn before a barline and the barline.
const CLEF_CHANGE_GAP: f64 = 0.6;
/// Space between a key signature in the middle of a bar and what follows it.
const MID_KEY_GAP: f64 = 0.8;
/// Space between the double barline before a key change inside a bar and the signature.
const MID_KEY_BAR_GAP: f64 = 0.5;

/// Width of a key signature as [`Layout::draw_key`] draws it: naturals that
/// cancel the old key when the new one has none, else the new key's sharps
/// or flats.
fn key_width(key: Key, prev: Option<Key>) -> f64 {
    if let Some(p) = prev {
        if p.shows_cancellation(key) {
            return p.fifths().unsigned_abs().min(7) as f64 * (glyph("accidentalNatural").width() + 0.1);
        }
    }
    let g = if key.fifths() > 0 { "accidentalSharp" } else { "accidentalFlat" };
    key.fifths().unsigned_abs().min(7) as f64 * (glyph(g).width() + 0.1)
}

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
        Notehead::DiamondOpen => match log {
            0 | 1 => "noteheadDiamondWhole",
            _ => "noteheadDiamondHalf",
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

/// Gap between the symbols of an old-style multi-bar rest, as in *Behind Bars*, p. 564.
const OLD_STYLE_GAP: f64 = 0.7;

/// The symbols of an old-style rest of `bars` bars, longest first, each with
/// the height it is drawn at. They fill the two middle spaces of the staff
/// from the top: a longa rest (four bars) both of them, a breve rest (two
/// bars) the upper one, and a whole rest hangs from the line above it.
fn old_style_symbols(bars: u32) -> Vec<(&'static str, f64)> {
    let mut out = vec![("restLonga", 0.0); (bars / 4) as usize];
    if bars % 4 >= 2 {
        out.push(("restDoubleWhole", 0.0));
    }
    if bars % 2 == 1 {
        out.push(("restWhole", -1.0));
    }
    out
}

/// Width of the symbols of an old-style rest, with the gaps between them.
fn old_style_width(symbols: &[(&'static str, f64)]) -> f64 {
    symbols.iter().map(|(g, _)| glyph(g).width() + OLD_STYLE_GAP).sum::<f64>() - OLD_STYLE_GAP
}

/// Whether a rest of `bars` bars on this staff is drawn with the traditional
/// symbols. They need the staff's middle line and its neighbours to hang from.
pub(crate) fn old_style_rest(rests: &crate::style::RestStyle, bars: u32, st: &Staff) -> bool {
    let lines = staff_line_positions(st.lines);
    rests.multi_rest_style == "old-style" && bars <= rests.old_style_limit && st.tab.is_none() && [-2, 0, 2].iter().all(|p| lines.contains(p))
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
        ..=-3 => "accidentalTripleFlat",
        -2 => "accidentalDoubleFlat",
        -1 => "accidentalFlat",
        1 => "accidentalSharp",
        2 => "accidentalDoubleSharp",
        3.. => "accidentalTripleSharp",
        _ => "accidentalNatural",
    }
}

/// Gap between the natural and the accidental of an archaic cancellation.
const NATURAL_GAP: f64 = 0.08;

/// What goes round a head's accidental: parentheses, or the brackets of an
/// editor's accidental, `#accidental(brackets: true)`, and how far they stand
/// off it: brackets touch it otherwise.
fn acc_enclosure(h: &crate::model::Head) -> Option<(&'static str, &'static str, f64)> {
    if h.acc.as_ref().is_some_and(|t| t.flag("brackets") == Some(true)) {
        Some(("accidentalBracketLeft", "accidentalBracketRight", 0.1))
    } else {
        h.cautionary.then_some(("accidentalParensLeft", "accidentalParensRight", 0.0))
    }
}

/// Width of a head's printed accidental: the glyph, an archaic natural in
/// front of it and parentheses around it.
fn acc_width(h: &crate::model::Head, asc: f64) -> f64 {
    let Some(alter) = h.accidental else { return 0.0 };
    let size = asc * tweak::size(&h.acc);
    acc_lead(h, asc) + glyph(acc_glyph(alter)).width() * size + acc_enclosure(h).map_or(0.0, |(_, r, gap)| (glyph(r).width() + gap) * size)
}

/// Distance from the left edge of a head's accidental to the accidental glyph.
fn acc_lead(h: &crate::model::Head, asc: f64) -> f64 {
    let size = asc * tweak::size(&h.acc);
    let mut l = 0.0;
    if h.natural_prefix {
        l += glyph("accidentalNatural").width() * size + NATURAL_GAP;
    }
    if let Some((left, _, gap)) = acc_enclosure(h) {
        l += (glyph(left).width() + gap) * size;
    }
    l
}

/// Gap between two columns of accidentals.
const ACC_COLUMN_GAP: f64 = 0.12;

/// Stack the accidentals of the heads that `take` picks in columns from the
/// top down, right-aligned, with the first column ending at `right`. Returns
/// the x of each accidental glyph, and the left edge of all of them.
fn stack_accidentals(heads: &[crate::model::Head], take: impl Fn(usize) -> bool, right: f64, asc: f64) -> (Vec<Option<f64>>, Option<f64>) {
    let mut columns: Vec<(f64, Vec<i32>)> = vec![]; // (width, positions)
    let mut col_of = vec![None; heads.len()];
    for (i, h) in heads.iter().enumerate().rev() {
        if h.accidental.is_none() || !take(i) {
            continue;
        }
        let ci = match columns.iter().position(|(_, poss)| poss.iter().all(|p| (p - h.pos).abs() >= 6)) {
            Some(ci) => ci,
            None => {
                columns.push((0.0, vec![]));
                columns.len() - 1
            }
        };
        columns[ci].1.push(h.pos);
        columns[ci].0 = f64::max(columns[ci].0, acc_width(h, asc));
        col_of[i] = Some(ci);
    }
    // The right edge of each column.
    let mut col_right = vec![];
    let mut x = right;
    for (cw, _) in &columns {
        col_right.push(x);
        x -= cw + ACC_COLUMN_GAP;
    }
    let dx = heads.iter().zip(&col_of).map(|(h, ci)| ci.map(|ci: usize| col_right[ci] - acc_width(h, asc) + acc_lead(h, asc))).collect();
    (dx, (!columns.is_empty()).then_some(x + ACC_COLUMN_GAP))
}

/// Draw a head's accidental with its glyph at `ax`: an archaic natural goes in
/// front, and parentheses go around both.
fn draw_accidental(c: &mut Canvas, h: &crate::model::Head, ax: f64, asc: f64) {
    let Some(alter) = h.accidental else { return };
    let ag = acc_glyph(alter);
    let y = ypos(h.pos);
    let anchor = (ax - acc_lead(h, asc) + acc_width(h, asc), y);
    let asc = asc * tweak::size(&h.acc);
    c.tweaked(tweak::rest(&h.acc).as_ref(), Some(anchor), |c| {
        let mut lx = ax;
        if h.natural_prefix {
            lx -= glyph("accidentalNatural").width() * asc + NATURAL_GAP;
            c.glyph_scaled("accidentalNatural", lx, y, asc, asc);
        }
        c.glyph_scaled(ag, ax, y, asc, asc);
        if let Some((left, right, gap)) = acc_enclosure(h) {
            c.glyph_scaled(left, lx - (glyph(left).width() + gap) * asc, y, asc, asc);
            c.glyph_scaled(right, ax + (glyph(ag).width() + gap) * asc, y, asc, asc);
        }
    });
}

/// The sign of an articulation or ornament; `t` may choose one of its shapes.
fn art_glyph(a: Articulation, above: bool, t: Option<&Tweak>) -> Option<&'static str> {
    use Articulation::*;
    let shape = t.and_then(|t| t.opt(if a == Turn { "style" } else { "shape" }));
    Some(match (a, above) {
        (Fermata, _) if fermata_shape(shape, above).is_some() => fermata_shape(shape, above)?,
        (Turn, _) if shape == Some("inverted") => "ornamentTurnInverted",
        (Turn, _) if shape == Some("slashed") => "ornamentTurnSlash",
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
        (BellowsOpen, _) => "accdnPull",
        (BellowsClose, _) => "accdnPush",
        (Harmonic, _) => "stringsHarmonic",
        (Open, _) => "brassMuteOpen",
        (Stopped, _) => "brassMuteClosed",
        (Snap, _) => "pluckedSnapPizzicatoAbove",
        (Harp(sign, _), _) => sign.glyph,
        (Breath, _) | (Caesura, _) | (Retake, _) => return None,
    })
}

fn fermata_shape(shape: Option<&str>, above: bool) -> Option<&'static str> {
    Some(match (shape?, above) {
        ("short", true) => "fermataShortAbove",
        ("short", false) => "fermataShortBelow",
        ("long", true) => "fermataLongAbove",
        ("long", false) => "fermataLongBelow",
        ("very-short", true) => "fermataVeryShortAbove",
        ("very-short", false) => "fermataVeryShortBelow",
        ("very-long", true) => "fermataVeryLongAbove",
        ("very-long", false) => "fermataVeryLongBelow",
        ("short-henze", true) => "fermataShortHenzeAbove",
        ("short-henze", false) => "fermataShortHenzeBelow",
        ("long-henze", true) => "fermataLongHenzeAbove",
        ("long-henze", false) => "fermataLongHenzeBelow",
        _ => return None,
    })
}

/// The breath marks and caesuras, which go after the note: the sign, and how
/// far above the staff's top line its origin is.
fn break_glyph(a: Articulation, t: Option<&Tweak>) -> Option<(&'static str, f64)> {
    let shape = t.and_then(|t| t.opt("shape"));
    Some(match a {
        Articulation::Breath | Articulation::Retake => (
            match shape {
                Some("tick") => "breathMarkTick",
                Some("upbow") => "breathMarkUpbow",
                Some("salzedo") => "breathMarkSalzedo",
                _ => "breathMarkComma",
            },
            0.6,
        ),
        Articulation::Caesura => (
            match shape {
                Some("short") => "caesuraShort",
                Some("thick") => "caesuraThick",
                Some("curved") => "caesuraCurved",
                Some("single") => "caesuraSingleStroke",
                _ => "caesura",
            },
            0.0,
        ),
        _ => return None,
    })
}

/// The accidentals an ornament shows: of its lower and of its upper note.
pub(crate) fn ornament_accidentals(a: Articulation, e: &Event, t: Option<&Tweak>) -> (Option<i8>, Option<i8>) {
    let read = |name: &str| match t.and_then(|t| t.opt(name))? {
        "double-flat" => Some(-2),
        "flat" => Some(-1),
        "natural" => Some(0),
        "sharp" => Some(1),
        "double-sharp" => Some(2),
        _ => None,
    };
    (read("lower"), if a == Articulation::Trill { e.trill_acc } else { read("upper") })
}

/// Stacking order of the marks beyond the staff, from the note outwards:
/// bowings and other string and brass signs, then ornaments, then fermatas.
fn art_far_rank(a: Articulation) -> u8 {
    use Articulation::*;
    match a {
        UpBow | DownBow | BellowsOpen | BellowsClose | Harmonic | Open | Stopped | Snap | Harp(..) => 0,
        Fermata => 2,
        _ => 1,
    }
}

/// The adjustment of an event's stem but for its size, which its length and
/// thickness take up.
fn stem_rest(e: &Event) -> Option<Tweak> {
    e.tweak(Obj::Stem).map(Tweak::unscaled)
}

/// Articulations that sit next to the notehead (vs. above the staff).
fn art_is_close(a: Articulation) -> bool {
    matches!(a, Articulation::Staccato | Articulation::Tenuto | Articulation::Staccatissimo | Articulation::Accent)
}

#[derive(Clone, Debug, Default)]
struct Shape {
    stem: Option<Dir>,
    /// It is drawn as one of several voices (stem to its voice's side), and
    /// not as the staff's only one (see [`Engraver::mark_shared`]).
    shared: bool,
    /// A rest that is not drawn: another voice's music fills its bar, or
    /// another voice's rest stands for both.
    hidden: bool,
    head_dx: Vec<f64>,
    /// Accidental x offsets relative to the (shifted) note origin.
    acc_dx: Vec<Option<f64>>,
    left: f64,
    right: f64,
    dot_x: f64,
    rest_pos: i32,
    beam: Option<usize>,
    head_w: f64,
    /// Horizontal offset to avoid another voice's notes.
    x_off: f64,
    /// Altered unisons on a split stem: the head sits on a branch to the
    /// right (1) or left (-1) of the stem.
    split: Vec<i8>,
    /// The accidental sits right in front of its own head, between the two
    /// notes of an altered unison, instead of in the accidental columns.
    gap_acc: Vec<bool>,
    /// Right edge of the column of fingerings left of the note, and left
    /// edge of the column right of it (relative to the note origin).
    finger_left: f64,
    finger_right: f64,
    /// How far what a vertical line goes left of reaches, left of the origin.
    vline_left: f64,
    /// Left edge of the brackets of `rh` and `lh`, where there are any.
    hands: Option<f64>,
    /// Left edge of the brackets round the sounding pitches of harmonics.
    sounding: f64,
    /// Left edge of the diamonds of a lever harp's changes, which go before
    /// everything else at the event (relative to its origin).
    levers: f64,
}

/// The diamonds of a lever change, from their left edge: the string's staff
/// position, its accidental, and the x of the accidental and of the diamond.
struct LeverLayout {
    marks: Vec<(i32, i8, f64, f64)>,
    /// Room for all of them, with the gap before the note.
    width: f64,
}

const LEVER_DIAMOND: &str = "noteheadDiamondHalf";

/// Gap between two grace notes without accidentals.
const GRACE_GAP: f64 = 0.45;

/// How far ledger lines reach beyond a grace note's head.
const GRACE_LEDGER: f64 = 0.2;

/// Room between the bracket of a hand and the notes, accidentals and
/// fingerings it stands before.
const HAND_GAP: f64 = 0.2;
/// How far its hook is from the middle of the note it starts at.
const HAND_PAD: f64 = 0.75;

/// Gap before the sounding pitch of a harmonic.
const SOUNDING_GAP: f64 = 0.5;

/// The grace notes before a note, from their left edge.
struct GraceLayout {
    /// x of each grace note's head.
    head_x: Vec<f64>,
    /// x of the accidentals of each grace note, relative to its head.
    acc_dx: Vec<Vec<Option<f64>>>,
    /// Room for all of them, with the gap before the main note.
    width: f64,
}

/// How far the marks of a note go on one side of it.
struct Side {
    /// Where the next mark next to the notehead goes.
    close: f64,
    /// Where the next mark beyond the staff goes.
    far: f64,
    /// Where fingerings may start.
    edge: f64,
}

/// How the beam over `events` is adjusted: `#beam(…)` at any of them.
fn beam_tweak<'v>(v: &'v crate::model::Voice, events: &[usize]) -> Option<&'v Tweak> {
    events.iter().find_map(|&i| v.events[i].tweak(Obj::Beam))
}

/// The adjustment of an object that what stands beside it follows: where it is,
/// its colour and whether it is seen, not its shape.
fn texts_follow(t: Option<&Tweak>) -> Option<Tweak> {
    t.map(|t| Tweak { dx: t.dx, dy: t.dy, color: t.color.clone(), opacity: t.opacity, hide: t.hide, ..Tweak::default() })
}

/// Draw a tie or slur from (`x1`, `y1`) to (`x2`, `y2`), arched by `h`, as `t`
/// adjusts it. `mid` and `end` are its thickness in the middle and at its ends.
#[allow(clippy::too_many_arguments)]
fn draw_curve(c: &mut Canvas, t: Option<&Tweak>, x1: f64, y1: f64, x2: f64, y2: f64, h: f64, mid: f64, end: f64) {
    let own = |name: &str| t.and_then(|t| t.number(name));
    let h = own("height").map_or(h, |v| v.abs().copysign(h));
    let mid = own("thickness").unwrap_or(mid);
    c.tweaked(t, None, |c| match t.and_then(|t| t.opt("style")) {
        Some("dashed") => c.curve_dashed(x1, y1, x2, y2, h, mid * 0.7, 0.8, 0.5),
        Some("dotted") => c.curve_dashed(x1, y1, x2, y2, h, mid * 0.8, mid * 0.8, mid * 2.0),
        _ => c.curve(x1, y1, x2, y2, h, mid, end),
    });
}

#[derive(Clone, Debug)]
struct BeamGroup {
    events: Vec<usize>,
    dir: Dir,
}

/// A drawn beam: its line and the stems it carries.
#[derive(Clone, Debug)]
struct BeamLine {
    xa: f64,
    b: f64,
    slope: f64,
    up: bool,
    levels: u8,
}

impl BeamLine {
    fn y(&self, x: f64) -> f64 {
        self.b + self.slope * (x - self.xa)
    }
}

/// Gap between the noteheads of crossing voices placed side by side.
/// How far the up-stem note of two voices crossed by a third or more moves
/// right, in its neighbour's notehead widths: the heads overlap a little.
const CROSSED_VOICE_SHIFT: f64 = 0.6;

/// Can two notes of these durations (`log`: 0 breve, 1 whole, 2 half,
/// 3 quarter…) share a notehead at a unison? Black noteheads can, whatever
/// their flags; white ones only when they are the same note (two halves,
/// two wholes).
fn same_head(a: u8, b: u8) -> bool {
    (a >= 3 && b >= 3) || a == b
}

/// A horizontal unit: a single measure, or several condensed into a multi-measure rest.
#[derive(Clone, Debug)]
struct Unit {
    first: usize,
    last: usize,
    multirest: Option<u32>,
    /// Column times, x offsets (relative to the unit's content start) and the
    /// left extent of the notes in each column.
    cols: Vec<(Frac, f64, f64)>,
    /// Width of the measure content (natural).
    width: f64,
    /// Extra width at the start for key/time changes.
    change_width: f64,
    /// How the columns are placed at a given stretch (none for multi-bar rests).
    springs: Option<Springs>,
    /// The stretch of the duration-based spacing this unit needs so that its
    /// text and notes fit without local adjustments (at most `spacing.max-stretch`).
    stretch: f64,
}

impl Unit {
    /// The unit's width with its ideal spacing stretched by `s`.
    fn width_at(&self, s: f64) -> f64 {
        self.springs.as_ref().map_or(self.width, |sp| sp.place(s).1)
    }
}

/// Duration-based spacing of one unit, plus the room its contents need.
#[derive(Clone, Debug)]
struct Springs {
    /// Column times and the left extent of the notes in each.
    times: Vec<(Frac, f64)>,
    /// Offset of the first column from the unit's start (not stretched).
    lead: f64,
    /// Further room after the barline that stretches with the notes.
    lead_gap: f64,
    /// Ideal space after each column (the last one: to the barline).
    gaps: Vec<f64>,
    /// Minimum distances: (from column, to column or `gaps.len()` for the barline, distance).
    mins: Vec<(usize, usize, f64)>,
    /// Fixed room after the content (clef changes, repeat signs).
    tail: f64,
}

impl Springs {
    /// The stretch at which every minimum distance is met by stretching the
    /// ideal spacing evenly.
    fn needed_stretch(&self) -> f64 {
        let mut s: f64 = 1.0;
        for &(i, j, d) in &self.mins {
            let ideal: f64 = self.gaps[i..j].iter().sum();
            if ideal > 1e-9 {
                s = s.max(d / ideal);
            }
        }
        s
    }

    /// Column offsets and unit width with the ideal spacing stretched by `s`.
    /// A minimum distance still not met widens the gaps it spans in
    /// proportion to their ideal size, so equal durations stay equal.
    fn place(&self, s: f64) -> (Vec<(Frac, f64, f64)>, f64) {
        let n = self.gaps.len();
        let mut gaps: Vec<f64> = self.gaps.iter().map(|g| g * s).collect();
        let pos = |gaps: &[f64]| {
            let mut x = vec![self.lead + self.lead_gap * s; n + 1];
            for k in 0..n {
                x[k + 1] = x[k] + gaps[k];
            }
            x
        };
        let mut x = pos(&gaps);
        for j in 1..=n {
            for &(i, jj, d) in &self.mins {
                if jj != j {
                    continue;
                }
                let short = d - (x[j] - x[i]);
                if short > 1e-9 {
                    let ideal: f64 = self.gaps[i..j].iter().sum();
                    for k in i..j {
                        gaps[k] += if ideal > 1e-9 { short * self.gaps[k] / ideal } else { short / (j - i) as f64 };
                    }
                    x = pos(&gaps);
                }
            }
        }
        let cols = self.times.iter().zip(&x).map(|(&(t, nl), &x)| (t, x, nl)).collect();
        (cols, x[n] + self.tail)
    }
}

struct Engraver<'a> {
    s: &'a Score,
    st: &'a Style,
    page: &'a PageOut,
    o: &'a Options,
    ed: &'static EngravingDefaults,
    shapes: Vec<Vec<Vec<Shape>>>,
    beams: Vec<Vec<Vec<BeamGroup>>>,
    units: Vec<Unit>,
    unit_of_measure: Vec<usize>,
    /// [staff][voice][measure]: the voice has visible content there.
    active: Vec<Vec<Vec<bool>>>,
    /// Per staff and measure: the stem direction of a cue there (up = true).
    cue_up: Vec<Vec<Option<bool>>>,
    /// Notehead scale.
    hs: f64,
    /// The event being drawn (staff, voice, event), and the outer edges of
    /// each event's fingerings above and below, for slurs to clear.
    cur: std::cell::Cell<(usize, usize, usize)>,
    finger_edges: std::cell::RefCell<HashMap<(usize, usize, usize), (f64, f64)>>,
    /// Where each fingering is drawn: by event, notehead and its place there,
    /// its left and right edge and the height of its middle.
    finger_at: std::cell::RefCell<HashMap<((usize, usize, usize), usize, usize), [f64; 3]>>,
    /// Each chord symbol of the staves' chords lines, drawn: (staff,
    /// voice, event) → the symbol, and the capo chord above it.
    chords: BTreeMap<(usize, usize, usize), (ChordDrawn, Option<ChordDrawn>)>,
    /// The widths of the system-wide lines' symbols, for spacing: chord
    /// symbols at the widest of the staves that show them. `None`: on no staff.
    system_chord_widths: Vec<Option<f64>>,
    /// Room for the instrument names of later systems and of the first.
    name_widths: [std::cell::OnceCell<f64>; 2],
    /// The rests that pages may end at, once asked for.
    turn_rests: std::cell::OnceCell<turns::Turns>,
    /// Whether each of them shows only its bass (see [`Engraver::repeated_bass`]).
    system_chord_bass: Vec<bool>,
    /// The system-wide numerals and figures as drawn, by their place in
    /// [`Score::chords`].
    system_analysis: Vec<Option<ChordDrawn>>,
    /// [staff][voice]: what drawing a system asks about a whole voice.
    whole: Vec<Vec<WholeVoice>>,
    /// Per staff, the first and last measure with a note under each of its
    /// `octave_lines`.
    octave_reach: Vec<Vec<Option<(usize, usize)>>>,
}

/// What drawing a system asks about the whole of a voice, worked out once
/// before the systems are drawn.
#[derive(Clone, Debug, Default, Hash)]
struct WholeVoice {
    /// The lane of each of its hairpins. Overlapping ones are stacked in
    /// lanes away from the staff; those that only touch share one.
    hairpin_lanes: Vec<usize>,
    /// The lane of each of its lines over the music (0 for lines from note
    /// to note, which have none).
    line_lanes: Vec<usize>,
    /// It has only spacers.
    spacers: bool,
}

use crate::chord_symbols::Drawn as ChordDrawn;
use crate::style::ChordStaves;

/// What a chord symbol in a row links to (see [`Drawn`]), and the rules in
/// music it is under.
type ChordLink = ((usize, usize, usize), Drawn, u32);
/// A chord symbol for a row: where, what, its capo symbol, its size and its link.
type ChordItem = (f64, ChordDrawn, Option<ChordDrawn>, f64, ChordLink);
/// A chord symbol placed in a row: x, anchor, left edge, what, capo, size, link.
type ChordPiece = (f64, &'static str, f64, ChordDrawn, Option<ChordDrawn>, f64, ChordLink);

/// The line width, in staff spaces, that stands for no limit: music on a page
/// as wide as it needs stays on one system.
pub const UNBROKEN: f64 = 1.0e5;

/// The automatic indent of a movement's first system, in staff spaces
/// (Dorico's default).
const FIRST_INDENT: f64 = 6.0;

/// What a system saves that ends where the page can be turned
/// (`layout.page-turns: "rests"`): enough to leave it half empty.
const TURN_BONUS: f64 = 3.0;

/// Width of the mark where a bar divided between systems breaks off.
const SPLIT_MARK_WIDTH: f64 = 1.0;

/// The least gap between two numerals, or two columns of figures.
const ANALYSIS_GAP: f64 = 1.0;

pub fn engrave(score: &Score, style: &Style, page: &PageOut, opts: &Options) -> Output {
    let mut e = Engraver::new(score, style, page, opts);
    e.compute_chords();
    e.compute_activity();
    e.compute_shapes();
    #[cfg(test)]
    spacing_tests::STEMS.with(|x| *x.borrow_mut() = e.shapes.iter().map(|st| st.iter().map(|v| v.iter().map(|sh| sh.stem).collect()).collect()).collect());
    e.compute_units();
    // A score without parts has no staves to draw: no systems.
    let mut systems = if score.staves.is_empty() { vec![] } else { e.break_systems() };
    e.compute_whole();
    e.resolve_systems(&mut systems);
    let long_bars = e.long_bars();
    // Bars too wide for a system are divided first: nothing to draw yet.
    let drawn = long_bars.is_empty() || !opts.split_bars.is_empty();
    let mut out = Output { long_bars, ..Output::of(score, style, page) };
    if drawn {
        out.systems = slice::draw_systems(&e, &systems);
        if e.turns().is_some() {
            for (plan, sys) in systems.iter().zip(&mut out.systems) {
                sys.turn = Some(e.turn_after(plan.units.end - 1));
            }
        }
    }
    out
}

/// The texts of a score whose measured extents its layout uses, worked out
/// from the score before anything is spaced (see `texts`).
pub(crate) fn texts(score: &Score, style: &Style, page: &PageOut, opts: &Options) -> SystemOut {
    let mut e = Engraver::new(score, style, page, opts);
    e.compute_chords();
    e.measured_texts()
}

/// What the engraving decides about notes and staves before anything has a
/// place on the page, for exporting the score (see [`crate::musicxml`]).
pub(crate) struct Notated {
    /// [staff][voice][event]: where its stem points, if it has one.
    pub stems: Vec<Vec<Vec<Option<Dir>>>>,
    /// [staff][voice][event]: a rest that is left out, as another voice's
    /// music or rest stands for it.
    pub hidden: Vec<Vec<Vec<bool>>>,
    /// [staff][voice]: the events under each beam.
    pub beams: Vec<Vec<Vec<Vec<usize>>>>,
    /// [staff][voice][event][head]: the glyph of each notehead.
    pub heads: Vec<Vec<Vec<Vec<&'static str>>>>,
    /// Which staves show the system-wide line of each kind of symbol.
    pub symbol_staves: [Vec<bool>; 3],
    /// The parts each bracket joins, first and last.
    pub brackets: Vec<(usize, usize)>,
    /// The braces of each part with an organ's pedal staff, which stands
    /// outside them: the first and last staff of each, counted from the part's
    /// first. Empty for other parts, whose staves are all joined.
    pub organ_braces: Vec<Vec<(usize, usize)>>,
}

pub(crate) fn notated(score: &Score, style: &Style, page: &PageOut, opts: &Options) -> Notated {
    let mut e = Engraver::new(score, style, page, opts);
    e.compute_activity();
    e.compute_shapes();
    let voices = || score.staves.iter().enumerate().map(|(si, st)| st.voices.iter().enumerate().map(move |(vi, v)| (si, st, vi, v)));
    let stem = |si: usize, st: &Staff, vi: usize, ei: usize| match &st.tab {
        Some(tab) => tab.rhythms.then(|| e.tab_dir(si, vi, ei)),
        None => e.shapes[si][vi][ei].stem,
    };
    Notated {
        stems: voices().map(|vs| vs.map(|(si, st, vi, v)| (0..v.events.len()).map(|ei| stem(si, st, vi, ei)).collect()).collect()).collect(),
        hidden: e.shapes.iter().map(|st| st.iter().map(|v| v.iter().map(|sh| sh.hidden).collect()).collect()).collect(),
        beams: e.beams.iter().map(|st| st.iter().map(|v| v.iter().map(|g| g.events.clone()).collect()).collect()).collect(),
        heads: voices()
            .map(|vs| {
                vs.map(|(si, st, vi, v)| {
                    let glyphs = |(ei, ev): (usize, &Event)| {
                        let up = stem(si, st, vi, ei) != Some(Dir::Down);
                        ev.heads.iter().map(|h| e.head_glyph_of(si, ev, h, up)).collect()
                    };
                    v.events.iter().enumerate().map(glyphs).collect()
                })
                .collect()
            })
            .collect(),
        symbol_staves: SymbolKind::ALL.map(|k| e.system_symbol_staves(k, &score.staves.iter().map(|st| st.ossia.is_none()).collect::<Vec<_>>())),
        brackets: e.bracket_groups(),
        organ_braces: score.parts.iter().map(|p| e.organ_braces(p)).collect(),
    }
}

/// A planned system: a range of units and the stretch factor.
#[derive(Clone, Debug)]
struct SystemPlan {
    units: std::ops::Range<usize>,
    /// Whether this is the first system (full names, time signature).
    first: bool,
    prefix: f64,
    indent: f64,
    scale: f64,
    unit_x: Vec<f64>,
    /// Per unit of the system: column positions and width before justification.
    cols: Vec<Vec<(Frac, f64, f64)>>,
    widths: Vec<f64>,
    /// What the music outside the system decides about it.
    around: Around,
}

/// What a system shows that depends on the systems before it or on the whole
/// score (see [`Engraver::resolve_systems`]).
#[derive(Clone, Debug, Default, Hash)]
struct Around {
    /// Which staves are shown.
    vis: Vec<bool>,
    /// Per staff: a condensing label said again, and the measure it goes in.
    restated: Vec<Option<(usize, String)>>,
    /// Per staff: the label where a section divides onto staves or joins again.
    divisi: Vec<Option<String>>,
    /// A divider goes between it and the system above.
    divider: bool,
}

impl SystemPlan {
    /// The plan in units `k` times as large (for a staff drawn at `1/k`
    /// size and then reduced: an ossia staff).
    fn scaled(&self, k: f64) -> SystemPlan {
        SystemPlan { prefix: self.prefix * k, indent: self.indent * k, scale: self.scale * k, unit_x: self.unit_x.iter().map(|x| x * k).collect(), ..self.clone() }
    }
}

/// Horizontal layout of the clef / key / time prefix at a system start.
struct Prefix {
    clef_x: f64,
    key_x: f64,
    time_x: f64,
    repeat_x: Option<f64>,
    end: f64,
}

impl<'a> Engraver<'a> {
    /// An engraver that has worked nothing out yet.
    fn new(score: &'a Score, style: &'a Style, page: &'a PageOut, opts: &'a Options) -> Engraver<'a> {
        Engraver {
            s: score,
            st: style,
            page,
            o: opts,
            ed: defaults(style),
            shapes: vec![],
            beams: vec![],
            units: vec![],
            unit_of_measure: vec![],
            active: vec![],
            cue_up: vec![],
            hs: style.notes.notehead_scale,
            cur: Default::default(),
            finger_edges: Default::default(),
            finger_at: Default::default(),
            chords: BTreeMap::new(),
            system_chord_widths: vec![],
            name_widths: Default::default(),
            turn_rests: Default::default(),
            system_chord_bass: vec![],
            system_analysis: vec![],
            whole: vec![],
            octave_reach: vec![],
        }
    }

    fn head_w(&self, log: u8) -> f64 {
        glyph(head_glyph(log, Notehead::Normal)).width() * self.hs
    }

    /// The glyph of a notehead: its own `#notehead` shape, a percussion
    /// instrument's head, `noteheads.shape`, the note's name, its shape
    /// note, or the normal head, in that order. `up`: the stem points up.
    fn head_glyph_of(&self, si: usize, e: &Event, h: &crate::model::Head, up: bool) -> &'static str {
        let log = e.log;
        if let Some(g) = h.look.shape.as_deref().and_then(|s| crate::noteheads::shape_glyph(s, log)) {
            return g;
        }
        let st = &self.s.staves[si];
        if h.head != Notehead::Normal || st.percussion {
            return head_glyph(log, h.head);
        }
        let ns = &self.st.noteheads;
        let shape = e.look.shape.as_deref().unwrap_or(&ns.shape);
        if let Some(g) = crate::noteheads::shape_glyph(shape, log).filter(|_| shape != "normal") {
            return g;
        }
        if st.tab.is_none() {
            let fifths = st.key_at(e.time).fifths();
            let names = e.look.names.as_deref().unwrap_or(&ns.names);
            if let Some(g) = crate::noteheads::name_glyph(names, h.written, fifths, log) {
                return g;
            }
            let system = e.look.shape_notes.as_deref().unwrap_or(&ns.shape_notes);
            if let Some(g) = crate::noteheads::shape_note_glyph(system, h.written, fifths, log, up) {
                return g;
            }
        }
        head_glyph(log, Notehead::Normal)
    }

    /// The size a notehead glyph is drawn at: `notes.notehead-scale`, except
    /// slashes, whose ends sit on staff lines and so keep the font's size.
    fn head_scale(&self, g: &str) -> f64 {
        if g.starts_with("noteheadSlash") { 1.0 } else { self.hs }
    }

    /// The colour of an event's notes or rest: set in music, or `notes.color`.
    fn note_color(&self, e: &Event) -> Option<String> {
        let own = e.tweak(Obj::Event).and_then(|t| t.color.clone());
        own.or_else(|| Style::color(e.look.color.as_deref().unwrap_or(&self.st.notes.color)))
    }

    /// A notehead's own colour, if it has one: `#notehead(color: …)`, set in
    /// music, or `noteheads.color`. `None`: the note's colour.
    fn head_color(&self, e: &Event, h: &crate::model::Head) -> Option<String> {
        h.look.color.as_deref().or(e.look.head_color.as_deref()).and_then(Style::color).or_else(|| Style::color(&self.st.noteheads.color))
    }

    /// The colour of staff and ledger lines (`None`: black).
    fn staff_color(&self) -> Option<String> {
        Style::color(&self.st.staves.color)
    }

    fn multi(&self, si: usize, m: usize) -> bool {
        self.active[si].iter().filter(|v| v.get(m).copied().unwrap_or(false)).count() > 1
    }

    /// Does voice `vi` take the upper position (stems up, rests high) where
    /// several voices share the staff? A cue takes the side its stems point
    /// to and pushes the part's own voices to the other; otherwise a voice
    /// in an odd place of its `#voices` block (or, without one, an odd voice
    /// of the staff) is lower.
    fn upper(&self, si: usize, vi: usize, m: usize) -> bool {
        let st = &self.s.staves[si];
        let cue_up = self.cue_up.get(si).and_then(|c| c.get(m)).copied().flatten();
        if st.voices[vi].cue {
            return cue_up.unwrap_or(true);
        }
        if let Some(up) = cue_up {
            return !up;
        }
        st.voices[vi].slot.unwrap_or(vi).is_multiple_of(2)
    }

    /// Size of an event relative to normal notes (cue notes are smaller, and
    /// `#note(scale: …)` changes it).
    fn k(e: &Event) -> f64 {
        let own = if Self::carries(e) { e.tweak(Obj::Event).map_or(1.0, Tweak::size) } else { 1.0 };
        e.cue.unwrap_or(1.0) * own
    }

    /// Whether a note's adjustment moves and sizes what belongs to it, its
    /// stem, beam and marks. A rest is adjusted as it was drawn.
    fn carries(e: &Event) -> bool {
        matches!(e.kind, EvKind::Note | EvKind::Slash)
    }

    /// What is left to do to an event drawn at its size ([`Self::k`]) and
    /// place ([`Self::ex`]).
    fn event_tweak(e: &Event) -> Option<Tweak> {
        e.tweak(Obj::Event).map(|t| if Self::carries(e) { Tweak { dx: 0.0, ..t.rest() } } else { t.clone() })
    }

    /// How far `#note(…)` moves an event's notes.
    fn moved(e: &Event) -> (f64, f64) {
        e.tweak(Obj::Event).filter(|_| Self::carries(e)).map_or((0.0, 0.0), |t| (t.dx, t.dy))
    }

    // ── voice activity ──────────────────────────────────────────────────
    fn compute_activity(&mut self) {
        let nm = self.s.measures.len();
        self.active = self
            .s
            .staves
            .iter()
            .map(|st| {
                st.voices
                    .iter()
                    .map(|v| {
                        let mut a = vec![false; nm];
                        for e in &v.events {
                            if e.kind != EvKind::Skip && e.measure < nm {
                                a[e.measure] = true;
                            }
                        }
                        a
                    })
                    .collect()
            })
            .collect();
        self.cue_up = self
            .s
            .staves
            .iter()
            .map(|st| {
                let mut a = vec![None; nm];
                for v in st.voices.iter().filter(|v| v.cue) {
                    for e in &v.events {
                        if e.kind == EvKind::Note && e.measure < nm && a[e.measure].is_none() {
                            a[e.measure] = Some(e.stem != Some(Dir::Down));
                        }
                    }
                }
                a
            })
            .collect();
    }

    // ── shapes: stems, chord seconds, accidentals, dots ─────────────────
    fn compute_shapes(&mut self) {
        let s = self.s;
        self.shapes = s.staves.iter().map(|st| st.voices.iter().map(|v| vec![Shape::default(); v.events.len()]).collect()).collect();
        self.beams = s.staves.iter().map(|st| st.voices.iter().map(|_| vec![]).collect()).collect();
        for (si, st) in s.staves.iter().enumerate() {
            self.hide_voice_rests(si);
            self.mark_shared(si);
            for (vi, v) in st.voices.iter().enumerate() {
                // Beam groups first: they decide stem directions.
                let groups = self.beam_groups(si, vi);
                for (gi, g) in groups.iter().enumerate() {
                    for &ei in &g.events {
                        self.shapes[si][vi][ei].beam = Some(gi);
                        self.shapes[si][vi][ei].stem = Some(g.dir);
                    }
                }
                self.beams[si][vi] = groups;
                for (ei, e) in v.events.iter().enumerate() {
                    let mut sh = std::mem::take(&mut self.shapes[si][vi][ei]);
                    self.shape_event(si, vi, e, &mut sh);
                    if let Some(l) = self.lever_layout(si, e) {
                        // A full-bar rest is centred, so the diamonds go at the start of its bar.
                        if e.kind != EvKind::MeasureRest {
                            sh.left += l.width;
                            sh.levers = -sh.left;
                        }
                    }
                    self.shapes[si][vi][ei] = sh;
                }
            }
            if st.tab.is_some() {
                self.tab_shapes(si);
            } else if st.voices.len() > 1 {
                if self.st.notes.voice_offset {
                    self.voice_collisions(si);
                }
                if self.st.notes.rest_avoidance {
                    self.rest_avoidance(si);
                }
            }
        }
    }

    /// Leave out the rests that several voices on a staff do not need, as
    /// Gould asks outside strict counterpoint (*Behind Bars*, pp. 37, 312, 528):
    ///
    /// - a voice's bar rest in a bar that the other voices fill
    ///   (`rests.voice-bar-rests` shows it), and in a pickup bar the rests of
    ///   a voice that has nothing else there;
    /// - all but one of the same rest in several voices (`rests.share`).
    ///
    /// A cue neither fills a bar for the part's own voices nor shares their
    /// rests. A rest with articulations (a fermata) of its own stays.
    fn hide_voice_rests(&mut self, si: usize) {
        let st = &self.s.staves[si];
        let own: Vec<usize> = (0..st.voices.len()).filter(|&vi| !st.voices[vi].cue).collect();
        if self.st.rests.pickup == "hidden" {
            for &vi in &own {
                for (ei, e) in st.voices[vi].events.iter().enumerate() {
                    if e.kind == EvKind::MeasureRest && st.bars[e.bar].pickup && e.arts.is_empty() {
                        self.shapes[si][vi][ei].hidden = true;
                    }
                }
            }
        }
        if own.len() < 2 {
            return;
        }
        if !self.st.rests.voice_bar_rests {
            // Pickup bars show how long their rests are: a voice with only
            // rests in one has a bar rest there, in one or more pieces.
            let playing: std::collections::HashSet<(usize, usize)> =
                own.iter().flat_map(|&vi| st.voices[vi].events.iter().filter(|e| !matches!(e.kind, EvKind::Skip | EvKind::Rest | EvKind::MeasureRest) || !e.graces.is_empty()).map(move |e| (vi, e.bar))).collect();
            let bar_rest = |vi: usize, e: &Event| e.kind == EvKind::MeasureRest || e.kind == EvKind::Rest && st.bars[e.bar].pickup && !playing.contains(&(vi, e.bar));
            // What can fill a bar: anything but bar rests, in time order.
            let music: Vec<(usize, Vec<(Frac, Frac)>)> = own
                .iter()
                .map(|&vi| {
                    let sounding = |e: &&Event| e.kind != EvKind::Skip && !bar_rest(vi, e) && e.dur > Frac::ZERO;
                    (vi, st.voices[vi].events.iter().filter(sounding).map(|e| (e.time, e.end())).collect())
                })
                .collect();
            for &vi in &own {
                for (ei, e) in st.voices[vi].events.iter().enumerate() {
                    if !bar_rest(vi, e) || !e.arts.is_empty() {
                        continue;
                    }
                    let mut t = e.time;
                    while t < e.end() {
                        let next = music.iter().filter(|(ovi, _)| *ovi != vi).filter_map(|(_, spans)| {
                            let i = spans.partition_point(|s| s.0 <= t).checked_sub(1)?;
                            Some(spans[i].1).filter(|end| *end > t)
                        });
                        let Some(end) = next.max() else { break };
                        t = end;
                    }
                    self.shapes[si][vi][ei].hidden = t >= e.end();
                }
            }
        }
        if !self.st.rests.share {
            return;
        }
        let mut rests: HashMap<(Frac, Frac), Vec<(usize, usize)>> = HashMap::new();
        for &vi in &own {
            for (ei, e) in st.voices[vi].events.iter().enumerate() {
                if matches!(e.kind, EvKind::Rest | EvKind::MeasureRest) && e.graces.is_empty() && !self.shapes[si][vi][ei].hidden {
                    rests.entry((e.time, e.dur)).or_default().push((vi, ei));
                }
            }
        }
        rests.retain(|_, r| r.len() > 1);
        for ((from, dur), group) in rests {
            // While yet another voice sounds, rests stay on their voices'
            // sides: only voices on the same side share one.
            let end = from + dur;
            let others = st.voices.iter().enumerate().filter(|(vi, _)| !group.iter().any(|g| g.0 == *vi)).any(|(vi, v)| {
                let first = v.events.partition_point(|e| e.end() <= from);
                v.events[first..].iter().enumerate().take_while(|(_, e)| e.time < end).any(|(k, e)| e.kind != EvKind::Skip && !self.shapes[si][vi][first + k].hidden)
            });
            let sides: Vec<Vec<(usize, usize)>> = if others {
                let (up, down) = group.iter().partition(|&&(vi, ei)| self.upper(si, vi, st.voices[vi].events[ei].measure));
                vec![up, down]
            } else {
                vec![group]
            };
            for side in sides {
                let event = |(vi, ei): (usize, usize)| &st.voices[vi].events[ei];
                // The first one stays, or the first with articulations.
                let Some(&kept) = side.iter().find(|&&r| !event(r).arts.is_empty()).or(side.first()) else { continue };
                let k = event(kept);
                for &r in side.iter().filter(|&&r| r != kept) {
                    let e = event(r);
                    let same = (e.kind, e.log, e.dots, e.tuplet.is_some()) == (k.kind, k.log, k.dots, k.tuplet.is_some());
                    if same && (e.arts.is_empty() || e.arts == k.arts) {
                        self.shapes[si][r.0][r.1].hidden = true;
                    }
                }
            }
        }
    }

    /// Mark the events that are drawn as one of several voices: those that
    /// sound together with another voice's note or rest and, inside a
    /// `#voices` block, every note of a bar in which another voice of the
    /// staff has something. Ross (p. 204) and Dorico go back to normal stems
    /// only after the bar with both voices; Gould (Behind Bars, p. 310)
    /// keeps the stems of a contrapuntal phrase. The end of the block ends
    /// its voices, also in the middle of a bar.
    ///
    /// A rest that nothing sounds with stays in the middle of the staff: it
    /// stands for every voice, as a shared rest does.
    fn mark_shared(&mut self, si: usize) {
        let st = &self.s.staves[si];
        if st.voices.len() < 2 {
            return;
        }
        // Each voice's sounding spans, in time order (a voice's events do
        // not overlap).
        let spans: Vec<Vec<(Frac, Frac)>> = st
            .voices
            .iter()
            .enumerate()
            .map(|(vi, v)| {
                let drawn = |(ei, e): &(usize, &Event)| e.kind != EvKind::Skip && e.dur > Frac::ZERO && !self.shapes[si][vi][*ei].hidden;
                v.events.iter().enumerate().filter(drawn).map(|(_, e)| (e.time, e.time + e.dur)).collect()
            })
            .collect();
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if e.kind == EvKind::Skip || self.shapes[si][vi][ei].hidden || !self.multi(si, e.measure) {
                    continue;
                }
                let (a, b) = (e.time, e.time + e.dur.max(Frac::new(1, 1024)));
                self.shapes[si][vi][ei].shared = spans.iter().enumerate().any(|(ovi, sp)| {
                    // The last span starting before this event ends.
                    ovi != vi && sp.partition_point(|s| s.0 < b).checked_sub(1).is_some_and(|i| sp[i].1 > a)
                });
            }
        }
        if st.voice_blocks.is_empty() {
            return;
        }
        // The stretch of music an event belongs to: its bar, which a system
        // break may divide but a repeat or double barline in it ends, and
        // the blocks it is in.
        let mut ended = 0;
        let stretch: Vec<usize> = (self.s.measures.iter().enumerate())
            .map(|(m, x)| {
                ended += usize::from(x.split_start && m > 0 && !self.s.measures[m - 1].split_end);
                ended
            })
            .collect();
        let blocks = |t: Frac| {
            let n = st.voice_blocks.partition_point(|b| b.0 <= t);
            (0..n).filter(move |&b| t < st.voice_blocks[b].1)
        };
        // The first voice with something there, and whether others have too.
        let mut there: HashMap<(usize, usize, usize), (usize, bool)> = HashMap::new();
        for (vi, v) in st.voices.iter().enumerate().filter(|(_, v)| !v.cue) {
            for (ei, e) in v.events.iter().enumerate() {
                if e.kind != EvKind::Skip && e.dur > Frac::ZERO && !self.shapes[si][vi][ei].hidden {
                    for b in blocks(e.time) {
                        let x = there.entry((b, e.bar, stretch[e.measure])).or_insert((vi, false));
                        x.1 |= x.0 != vi;
                    }
                }
            }
        }
        for (vi, v) in st.voices.iter().enumerate().filter(|(_, v)| !v.cue) {
            for (ei, e) in v.events.iter().enumerate() {
                if matches!(e.kind, EvKind::Note | EvKind::Slash) && !self.shapes[si][vi][ei].shared {
                    self.shapes[si][vi][ei].shared = blocks(e.time).any(|b| there.get(&(b, e.bar, stretch[e.measure])).is_some_and(|x| x.1));
                }
            }
        }
    }

    /// The stem direction that a set rule gives a note drawn as the staff's
    /// only voice: one in music, or the whole score's. `None`: the usual one.
    fn set_stem(&self, e: &Event) -> Option<Dir> {
        Dir::named(e.look.stem.as_deref().unwrap_or(&self.st.notes.stem))
    }

    fn stem_dir_for(&self, si: usize, e: &Event, vi: usize, shared: bool) -> Dir {
        let st = &self.s.staves[si];
        if let Some(d) = e.stem {
            return d;
        }
        if shared {
            return if self.upper(si, vi, e.measure) { Dir::Up } else { Dir::Down };
        }
        if let Some(d) = self.set_stem(e) {
            return d;
        }
        if st.percussion && st.lines == 5 {
            return Dir::Up;
        }
        let hi = e.heads.iter().map(|h| h.pos).max().unwrap_or(0);
        let lo = e.heads.iter().map(|h| h.pos).min().unwrap_or(0);
        if hi + lo >= 0 { Dir::Down } else { Dir::Up }
    }

    fn beam_groups(&self, si: usize, vi: usize) -> Vec<BeamGroup> {
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        beam_event_groups(st, vi, &self.st.beams)
            .into_iter()
            .map(|g| {
                let beam = |&i: &usize| match v.events[i].tweak(Obj::Beam)?.opt("direction")? {
                    "up" => Some(Dir::Up),
                    "down" => Some(Dir::Down),
                    _ => None,
                };
                let forced = g.iter().find_map(beam).or_else(|| g.iter().find_map(|&i| v.events[i].stem));
                let m = v.events[g[0]].measure;
                let shared = g.iter().any(|&i| self.shapes[si][vi][i].shared);
                let dir = if let Some(d) = forced {
                    d
                } else if shared {
                    if self.upper(si, vi, m) { Dir::Up } else { Dir::Down }
                } else if let Some(d) = g.iter().find_map(|&i| self.set_stem(&v.events[i])) {
                    d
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

    fn shape_event(&self, si: usize, vi: usize, e: &Event, sh: &mut Shape) {
        let st = &self.s.staves[si];
        let k = Self::k(e);
        sh.head_w = self.head_w(e.log) * k;
        if e.kind == EvKind::Note {
            // Shape notes and named heads are wider than normal ones.
            let up = sh.stem.map_or(true, |d| d == Dir::Up);
            let widest = e.heads.iter().map(|h| { let g = self.head_glyph_of(si, e, h, up); glyph(g).width() * self.head_scale(g) * k }).fold(0.0, f64::max);
            sh.head_w = sh.head_w.max(widest);
        }
        let multi = sh.shared;
        if sh.hidden {
            return;
        }
        match e.kind {
            EvKind::Note => {}
            EvKind::Rest => {
                let g = glyph(rest_glyph(e.log));
                sh.left = 0.0;
                sh.right = g.width() + if e.dots > 0 { 0.5 + 0.5 * e.dots as f64 } else { 0.0 };
                sh.rest_pos = if multi { if self.upper(si, vi, e.measure) { 4 } else { -4 } } else { 0 };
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
                sh.rest_pos = 2 + if multi { if self.upper(si, vi, e.measure) { 4 } else { -4 } } else { 0 };
                return;
            }
            EvKind::BarRepeat { .. } => {
                sh.right = 1.0;
                return;
            }
            EvKind::Slash => {
                let g = glyph(SLASH_GLYPH);
                sh.left = 0.0;
                sh.head_w = g.width() * k;
                sh.right = sh.head_w;
                sh.rest_pos = if multi { if self.upper(si, vi, e.measure) { 4 } else { -4 } } else { 0 };
                return;
            }
            EvKind::Skip => return,
        }
        let w = sh.head_w;
        if sh.stem.is_none() && e.log >= 2 {
            sh.stem = Some(self.stem_dir_for(si, e, vi, sh.shared));
        }
        let dir = sh.stem.unwrap_or_else(|| self.stem_dir_for(si, e, vi, sh.shared));
        let n = e.heads.len();
        sh.head_dx = vec![0.0; n];
        // Seconds in chords: alternate heads to the other side of the stem.
        if n > 1 {
            let shift = w - self.st.notes.stem_thickness;
            let mut prev_moved = false;
            if dir == Dir::Up {
                for i in 1..n {
                    if e.heads[i].pos - e.heads[i - 1].pos == 1 && !prev_moved {
                        sh.head_dx[i] = shift;
                        prev_moved = true;
                    } else {
                        prev_moved = false;
                    }
                }
            } else {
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
        // Altered unisons (A♮ and A♯ in one chord).
        let asc = self.st.notes.accidental_scale * k;
        sh.split = vec![0; n];
        sh.gap_acc = vec![false; n];
        if n > 1 {
            let acs = &self.st.accidentals;
            let single = acs.altered_unisons == "single-stem";
            let alternate = acs.altered_unison_chords == "alternate";
            let shift = w - self.st.notes.stem_thickness;
            let mut unisons: Vec<usize> = (1..n).filter(|&i| e.heads[i - 1].pos == e.heads[i].pos && e.heads[i - 1].written.alter != e.heads[i].written.alter).collect();
            // Alternating sides starts at the unison furthest from the stem's
            // tip, which goes right; the next goes left of the stem, and so on.
            // Each branch then reaches its head without crossing the chord.
            if dir == Dir::Down {
                unisons.reverse();
            }
            for (pairs, &i) in unisons.iter().enumerate() {
                let b = &e.heads[i];
                sh.head_dx[i - 1] = 0.0;
                if single {
                    sh.head_dx[i] = if dir == Dir::Up { shift } else { -shift };
                } else {
                    // The second accidental goes between the two heads.
                    let gap = b.accidental.map_or(0.3, |_| acc_width(b, asc) + 2.0 * self.st.notes.accidental_gap);
                    sh.gap_acc[i] = b.accidental.is_some();
                    if !alternate || pairs % 2 == 0 {
                        sh.head_dx[i] = w + gap;
                        sh.split[i] = 1;
                    } else {
                        // To the left: placed after the accidental columns below.
                        sh.gap_acc[i] = false;
                        sh.head_dx[i] = 0.0;
                        sh.split[i - 1] = -1;
                    }
                }
            }
        }
        let moved_left = |i: usize| sh.split[i] == -1;
        let min_dx = (0..n).filter(|&i| !moved_left(i)).map(|i| sh.head_dx[i]).fold(0.0, f64::min);
        let max_dx = sh.head_dx.iter().cloned().fold(0.0, f64::max);
        // Accidentals: stacked in columns, except next to altered unisons.
        let (acc_dx, acc_left) = stack_accidentals(&e.heads, |i| !moved_left(i) && !sh.gap_acc[i], min_dx - self.st.notes.accidental_gap, asc);
        sh.acc_dx = acc_dx;
        for i in (0..n).filter(|&i| sh.gap_acc[i] && !moved_left(i)) {
            let h = &e.heads[i];
            let ax = sh.head_dx[i] - self.st.notes.accidental_gap - acc_width(h, asc);
            sh.acc_dx[i] = Some(ax + acc_lead(h, asc));
        }
        let mut left = (-min_dx).max(acc_left.map_or(f64::NEG_INFINITY, |l| -l));
        // Altered unisons moved to the left of the stem go beyond the
        // accidentals of the chord, with their own accidentals further left.
        if (0..n).any(moved_left) {
            let edge = acc_left.unwrap_or(min_dx) - self.st.notes.accidental_gap;
            for i in (0..n).filter(|&i| moved_left(i)) {
                let h = &e.heads[i];
                sh.head_dx[i] = edge - w;
                let mut l = sh.head_dx[i];
                if h.accidental.is_some() {
                    let ax = sh.head_dx[i] - self.st.notes.accidental_gap - acc_width(h, asc);
                    sh.acc_dx[i] = Some(ax + acc_lead(h, asc));
                    l = ax;
                }
                left = left.max(-l);
            }
        }
        // Fingerings left of the note (fretted instruments), beyond the accidentals.
        let flw = self.finger_left_width(e);
        if flw > 0.0 {
            sh.finger_left = -left - 0.3;
            left += flw + 0.3;
        }
        if !e.hands.is_empty() {
            let hs = &self.st.hand;
            sh.hands = Some(-left - HAND_GAP - hs.bracket_hook);
            left += HAND_GAP + hs.bracket_hook + hs.bracket_thickness / 2.0;
        }
        // A line before a fingering over or under the note.
        left = left.max(self.shift_room(e) - w / 2.0);
        // Vertical lines beside the chord, with the texts along them.
        sh.vline_left = left;
        left += self.vline_room(&st.voices[vi], e, false);
        // Grace notes sit to the left.
        if !e.graces.is_empty() {
            left += self.grace_layout(e).width;
        }
        sh.left = left;
        let head_right = max_dx + w;
        let dots_w = 0.5 * self.st.notes.dot_scale * k;
        sh.dot_x = head_right + self.st.notes.dot_gap * k;
        sh.right = head_right + if e.dots > 0 { self.st.notes.dot_gap * k + dots_w * e.dots as f64 } else { 0.0 };
        if dir == Dir::Up && e.log >= 4 && sh.beam.is_none() {
            sh.right = sh.right.max(w + 1.0 * k); // flag
            if e.dots > 0 {
                sh.dot_x = sh.dot_x.max(w + 0.9);
                sh.right = sh.dot_x + dots_w * e.dots as f64;
            }
        }
        let frw = self.finger_right_width(e);
        if frw > 0.0 {
            sh.finger_right = sh.right + 0.3;
            sh.right += frw + 0.3;
        }
        if !e.sounding.is_empty() {
            sh.sounding = sh.right + SOUNDING_GAP * k;
            sh.right = sh.sounding + self.sounding_layout(e).1;
        }
        let (tl, tr) = self.technique_room(e);
        sh.left += tl;
        sh.right += tr + self.vline_room(&st.voices[vi], e, true);
    }

    /// The diamonds of the lever change at an event, if it has any: one for
    /// each string, in columns where their accidentals would touch.
    fn lever_layout(&self, si: usize, e: &Event) -> Option<LeverLayout> {
        let st = &self.s.staves[si];
        let levers = e.levers.as_ref()?;
        let strings = levers.diamonds(self.st);
        if strings.is_empty() || st.percussion || st.tab.is_some() {
            return None;
        }
        let k = self.st.levers.scale * Self::k(e) * tweak::size(&levers.tweak);
        let asc = self.st.notes.accidental_scale * k;
        let middle = st.clef_at(e.time).info().middle;
        let mut columns: Vec<Vec<(i32, i8)>> = vec![];
        for p in strings.iter().rev() {
            let pos = p.diatonic() - 7 * e.ottava as i32 - middle;
            // An accidental is about three spaces tall.
            match columns.iter_mut().find(|c| c.iter().all(|m| (m.0 - pos).abs() >= 6)) {
                Some(c) => c.push((pos, p.alter)),
                None => columns.push(vec![(pos, p.alter)]),
            }
        }
        let gap = self.st.notes.accidental_gap * k;
        let head = glyph(LEVER_DIAMOND).width() * k;
        let mut l = LeverLayout { marks: vec![], width: 0.0 };
        for c in columns {
            let acc = |a: i8| glyph(acc_glyph(a)).width() * asc;
            let hx = l.width + c.iter().map(|m| acc(m.1)).fold(0.0, f64::max) + gap;
            l.marks.extend(c.iter().map(|&(pos, a)| (pos, a, hx - gap - acc(a), hx)));
            l.width = hx + head + GRACE_GAP;
        }
        l.width += 0.4;
        Some(l)
    }

    /// Lever changes of a lever harp: a hollow diamond at the string's pitch
    /// with the accidental its lever gives it. Harpists read a diamond as a
    /// lever to move, not a note to play.
    fn draw_levers(&self, c: &mut Canvas, x: f64, e: &Event, at: (usize, usize, usize)) {
        let Some(l) = self.lever_layout(at.0, e) else { return };
        let own = e.levers.as_ref().and_then(|l| l.tweak.as_deref());
        let k = self.st.levers.scale * Self::k(e) * own.map_or(1.0, Tweak::size);
        let asc = self.st.notes.accidental_scale * k;
        let x = x + self.shapes[at.0][at.1][at.2].levers;
        let st = &self.s.staves[at.0];
        let top_line = staff_half_height(st) as i32 * 2;
        let (ext, t) = (self.st.staves.ledger_line_extension * k, self.st.staves.ledger_line_thickness);
        let from = c.boxes.len();
        let mark = c.mark();
        for (pos, alter, ax, hx) in l.marks {
            let (hx, w) = (x + hx, glyph(LEVER_DIAMOND).width() * k);
            for p in (top_line + 2..=pos.max(-pos)).step_by(2) {
                let y = ypos(if pos > 0 { p } else { -p });
                c.in_color(self.staff_color(), |c| c.line(hx - ext, y, hx + w + ext, y, t));
            }
            c.glyph_scaled(acc_glyph(alter), x + ax, ypos(pos), asc, asc);
            c.glyph_scaled(LEVER_DIAMOND, hx, ypos(pos), k, k);
        }
        c.adjust(&mark, own.map(Tweak::rest).as_ref(), None);
        c.link_to(from, at, Drawn::HarpLevers);
    }

    /// The sounding pitches of an event's harmonics: how far their noteheads
    /// are from the left edge, and the room for all of it.
    fn sounding_layout(&self, e: &Event) -> (f64, f64) {
        let ns = &self.st.notes;
        let s = ns.grace_scale * Self::k(e);
        let paren = |g: &str| glyph(g).width() * self.hs * s + 0.1 * s;
        let acc = e.sounding.iter().filter(|h| h.accidental.is_some()).map(|h| acc_width(h, ns.accidental_scale * s) + ns.accidental_gap * s).fold(0.0, f64::max);
        let head = paren("noteheadParenthesisLeft") + acc;
        (head, head + self.head_w(3) * s + paren("noteheadParenthesisRight"))
    }

    /// Draw them: small and stemless, in brackets after the note (Gould,
    /// "Indicating sounding pitches"), with an octave sign rather than many
    /// ledger lines.
    fn draw_sounding(&self, c: &mut Canvas, x: f64, e: &Event, top_line: i32) {
        let ns = &self.st.notes;
        let s = ns.grace_scale * Self::k(e);
        let (hs, w) = (self.hs * s, self.head_w(3) * s);
        let (head, _) = self.sounding_layout(e);
        let hx = x + head;
        let high = e.sounding.iter().map(|h| h.pos).max().unwrap_or(0);
        let octaves = (0..2).find(|o| high - 7 * o <= top_line + 7).unwrap_or(2);
        let acc_color = Style::color(&self.st.accidentals.color);
        for h in &e.sounding {
            let h = &crate::model::Head { pos: h.pos - 7 * octaves, ..h.clone() };
            let y = ypos(h.pos);
            for p in (top_line + 2..=h.pos.abs()).step_by(2) {
                let y = ypos(if h.pos > 0 { p } else { -p });
                c.in_color(self.staff_color(), |c| c.line(hx - GRACE_LEDGER, y, hx + w + GRACE_LEDGER, y, self.st.staves.ledger_line_thickness));
            }
            let mut left = hx;
            if h.accidental.is_some() {
                let asc = ns.accidental_scale * s;
                left -= acc_width(h, asc) + ns.accidental_gap * s;
                c.in_color(acc_color.clone(), |c| draw_accidental(c, h, left + acc_lead(h, asc), asc));
            }
            c.in_color(self.head_color(e, h), |c| {
                c.glyph_scaled(head_glyph(3, Notehead::Normal), hx, y, hs, hs);
                let pl = glyph("noteheadParenthesisLeft");
                c.glyph_scaled(pl.name, left - 0.1 * s - pl.bbox[2] * hs, y, hs, hs);
                let pr = glyph("noteheadParenthesisRight");
                c.glyph_scaled(pr.name, hx + w + 0.1 * s - pr.bbox[0] * hs, y, hs, hs);
            });
        }
        if let Some(sign) = [None, Some("ottavaAlta"), Some("quindicesimaAlta")][octaves as usize] {
            let g = glyph(sign);
            let y = ypos((high - 7 * octaves).max(top_line)) - 1.0;
            c.glyph_scaled(sign, hx + w / 2.0 - g.width() * s / 2.0, y, s, s);
        }
    }

    /// Where the grace notes before a note go.
    fn grace_layout(&self, e: &Event) -> GraceLayout {
        let ns = &self.st.notes;
        let gs = ns.grace_scale * Self::k(e);
        let mut l = GraceLayout { head_x: vec![], acc_dx: vec![], width: 0.0 };
        for (i, g) in e.graces.iter().enumerate() {
            let gs = gs * tweak::size(&g.tweak);
            let hw = self.head_w(3) * gs;
            let (dx, left) = stack_accidentals(&g.heads, |_| true, -ns.accidental_gap * gs, ns.accidental_scale * gs);
            // Accidentals may use the gap after the grace note before them, up
            // to its ledger lines.
            let paren = if g.prebend { 0.45 * gs } else { 0.0 };
            let acc = left.map_or(0.0, |l| -l) + paren;
            l.width += if i == 0 { acc } else { (acc + GRACE_LEDGER).max(GRACE_GAP) };
            l.head_x.push(l.width);
            l.acc_dx.push(dx);
            l.width += hw + paren;
        }
        l.width += GRACE_GAP + 0.5;
        l
    }

    /// Offset noteheads of two voices that would collide at the same time,
    /// following Gould (*Behind Bars*, "Two parts on a stave"):
    ///
    /// - The down-stem note goes on the left and the up-stem note on the
    ///   right, so the stems sit on the outside and the noteheads nest:
    ///   seconds, unisons that cannot share a head, and crossing voices.
    /// - A unison shares its notehead when both heads look the same (both
    ///   black, or both the same white note) and carry the same dots.
    /// - A dotted note at a unison or a second goes on the right, so its dot
    ///   is not caught between the noteheads. When both notes are dotted, the
    ///   left note's dots move out to the right note's dot column.
    fn voice_collisions(&mut self, si: usize) {
        let st = &self.s.staves[si];
        let mut at: HashMap<Frac, Vec<(usize, usize)>> = HashMap::new();
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if e.kind == EvKind::Note && !e.heads.is_empty() {
                    at.entry(e.time).or_default().push((vi, ei));
                }
            }
        }
        for evs in at.values() {
            let upper = |vi: usize, ei: usize| self.upper(si, vi, st.voices[vi].events[ei].measure);
            let up = evs.iter().find(|&&(vi, ei)| self.shapes[si][vi][ei].stem == Some(Dir::Up) || (self.shapes[si][vi][ei].stem.is_none() && upper(vi, ei)));
            let down = evs.iter().find(|&&(vi, ei)| self.shapes[si][vi][ei].stem == Some(Dir::Down) || (self.shapes[si][vi][ei].stem.is_none() && !upper(vi, ei)));
            let (Some(&(uv, ue)), Some(&(lv, le))) = (up, down) else { continue };
            if uv == lv {
                continue;
            }
            let (eu, el) = (&st.voices[uv].events[ue], &st.voices[lv].events[le]);
            let u_lo = eu.heads.iter().map(|h| h.pos).min().unwrap();
            let l_hi = el.heads.iter().map(|h| h.pos).max().unwrap();
            // Steps from the down-stem voice's top note up to the up-stem
            // voice's bottom note: 1 is a second, 0 a unison, below 0 the
            // voices cross.
            let d = u_lo - l_hi;
            if d >= 2 {
                continue;
            }
            if d == 0 && eu.heads.len() == 1 && el.heads.len() == 1 && same_head(eu.log, el.log) && eu.dots == el.dots {
                // Unison of the same notehead: shared.
                continue;
            }
            // Down-stem voice on the left, up-stem voice on the right, unless
            // only the down-stem note is dotted at a unison or a second:
            // then it goes right, so its dot is clear of the other note.
            // (Crossed voices keep their order: swapped, their stems would
            // run into each other.)
            let swap = d >= 0 && el.dots > 0 && eu.dots == 0;
            let ((rv, re), (left_v, left_e)) = if swap { ((lv, le), (uv, ue)) } else { ((uv, ue), (lv, le)) };
            let (e_left, e_right) = (&st.voices[left_v].events[left_e], &st.voices[rv].events[re]);
            let sl = &self.shapes[si][left_v][left_e];
            let head_right = sl.head_dx.iter().cloned().fold(0.0, f64::max) + sl.head_w;
            // Both dotted: the left note's dots join the right note's column.
            let join_dots = e_left.dots > 0 && e_right.dots > 0 && d >= -1;
            // Noteheads that share a step or sit a step apart touch side by
            // side. Voices crossed by a third or more nest closer: the
            // heads never meet, so they may overlap horizontally, as long
            // as each stem stays clear of the other voice's head.
            let u_hi = eu.heads.iter().map(|h| h.pos).max().unwrap();
            let l_lo = el.heads.iter().map(|h| h.pos).min().unwrap();
            let mut off = if !swap && u_hi <= l_lo - 2 { head_right - sl.head_w * (1.0 - CROSSED_VOICE_SHIFT) } else { head_right };
            if e_left.dots > 0 && !join_dots {
                // Clear the left note's dots.
                off = off.max(sl.right + 0.2);
            }
            let other_min_acc = self.shapes[si][left_v][left_e].acc_dx.iter().flatten().cloned().fold(f64::INFINITY, f64::min);
            let sh = &mut self.shapes[si][rv][re];
            sh.x_off = off;
            sh.right += off;
            let right_dot_x = off + sh.dot_x;
            let right_right = sh.right;
            // Keep accidentals where they were (left of the whole column)…
            for a in sh.acc_dx.iter_mut().flatten() {
                *a -= off;
            }
            // …and left of the other voice's accidentals.
            if other_min_acc.is_finite() && sh.acc_dx.iter().any(|a| a.is_some()) {
                let own_right = sh.acc_dx.iter().flatten().cloned().fold(f64::NEG_INFINITY, f64::max) + 1.0;
                let delta = (other_min_acc - 0.15 - off) - own_right;
                if delta < 0.0 {
                    for a in sh.acc_dx.iter_mut().flatten() {
                        *a += delta;
                    }
                    sh.left -= delta;
                }
            }
            if join_dots {
                let sl = &mut self.shapes[si][left_v][left_e];
                sl.dot_x = sl.dot_x.max(right_dot_x);
                sl.right = sl.right.max(right_right);
            }
        }
    }

    /// Move rests of one voice clear of the other voice's notes.
    fn rest_avoidance(&mut self, si: usize) {
        let st = &self.s.staves[si];
        let pad = 0.35;
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if !matches!(e.kind, EvKind::Rest | EvKind::MeasureRest) || !self.shapes[si][vi][ei].shared || st.lines < 5 {
                    continue;
                }
                let upper = self.upper(si, vi, e.measure);
                // Obstacles: other voices' notes in the same column (or bar, for bar rests).
                let mut hi = i32::MIN;
                let mut lo = i32::MAX;
                for (ovi, ov) in st.voices.iter().enumerate() {
                    if ovi == vi {
                        continue;
                    }
                    for oe in &ov.events {
                        let hit = if e.kind == EvKind::MeasureRest { oe.bar == e.bar } else { oe.time == e.time };
                        if oe.kind == EvKind::Note && hit {
                            for h in &oe.heads {
                                hi = hi.max(h.pos);
                                lo = lo.min(h.pos);
                            }
                        }
                    }
                }
                if hi == i32::MIN {
                    continue;
                }
                let g = glyph(if e.kind == EvKind::MeasureRest { "restWhole" } else { rest_glyph(e.log) });
                let sh = &mut self.shapes[si][vi][ei];
                let half = 0.5 * self.hs;
                if upper {
                    let top = ypos(hi) - half;
                    // need ypos(pos) - bbox[1] <= top - pad
                    let need = -2.0 * (top - pad + g.bbox[1]);
                    let mut p = need.ceil() as i32;
                    if p % 2 != 0 {
                        p += 1;
                    }
                    sh.rest_pos = sh.rest_pos.max(p);
                } else {
                    let bottom = ypos(lo) + half;
                    let need = -2.0 * (bottom + pad + g.bbox[3]);
                    let mut p = need.floor() as i32;
                    if p % 2 != 0 {
                        p -= 1;
                    }
                    sh.rest_pos = sh.rest_pos.min(p);
                }
            }
        }
    }

    // ── horizontal spacing per unit ─────────────────────────────────────
    fn multi_rests_enabled(&self) -> bool {
        match self.st.rests.multi_rests.as_str() {
            "on" | "true" => true,
            "off" | "false" => false,
            _ => self.s.parts.len() == 1,
        }
    }

    fn compute_units(&mut self) {
        let s = self.s;
        let condense = self.multi_rests_enabled();
        let nm = s.measures.len();
        // Which measures are entirely rests in every staff?
        let mut all_rest = vec![true; nm];
        let mut has_any = vec![false; nm];
        for st in &s.staves {
            for v in &st.voices {
                for e in &v.events {
                    if e.kind == EvKind::Skip {
                        // A chord symbol keeps its bar out of a multi-bar rest.
                        if e.chord_symbol.is_some() {
                            all_rest[e.measure] = false;
                        }
                        continue;
                    }
                    has_any[e.measure] = true;
                    if e.kind != EvKind::MeasureRest {
                        all_rest[e.measure] = false;
                    }
                }
            }
        }
        for ((t, _), _) in s.chords.iter().zip(&self.system_chord_widths).filter(|(_, w)| w.is_some()) {
            all_rest[s.measure_at(*t)] = false;
        }
        let mut mark_measures = vec![false; nm];
        for m in &s.marks {
            // What is at the barline that ends a measure starts the next unit.
            let mi = mark_measure(s, m) + ends_bar(&m.1) as usize;
            if let Some(there) = mark_measures.get_mut(mi) {
                *there = true;
            }
        }
        for e in s.staves.iter().flat_map(|st| &st.voices).flat_map(|v| &v.events) {
            for b in e.texts.iter().filter_map(|m| m.bar) {
                let mi = s.bar_text_measure(e.time + b.after, b.start) + !b.start as usize;
                if let Some(there) = mark_measures.get_mut(mi) {
                    *there = true;
                }
            }
        }
        // Measures with a key change inside them are never part of a multi-bar rest.
        let mut inner_key = vec![false; nm];
        for st in &s.staves {
            for (t, _, _) in &st.inner_keys {
                inner_key[s.measure_at(*t)] = true;
            }
        }
        let mut i = 0;
        self.unit_of_measure = vec![0; nm];
        while i < nm {
            let mut j = i;
            // A pickup is not counted, so it is not one of the bars of rest.
            if condense && !s.measures[i].free && !s.measures[i].pickup && all_rest[i] && has_any[i] && s.measures[i].aligned && !inner_key[i] {
                while j + 1 < nm
                    && all_rest[j + 1]
                    && !inner_key[j + 1]
                    && has_any[j + 1]
                    && s.measures[j + 1].aligned
                    && !s.measures[j + 1].free
                    && !s.measures[j + 1].pickup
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
            let mut unit = Unit { first: i, last: j, multirest, cols: vec![], width: 0.0, change_width: 0.0, springs: None, stretch: 1.0 };
            self.space_unit(&mut unit);
            if let Some(sp) = &unit.springs {
                unit.stretch = sp.needed_stretch().min(self.st.spacing.max_stretch.max(1.0));
                (unit.cols, unit.width) = sp.place(unit.stretch);
            }
            self.units.push(unit);
            i = j + 1;
        }
    }

    /// Ideal horizontal space after a note of duration `d` (whole notes).
    fn ideal_space(&self, d: Frac) -> f64 {
        let sp = &self.st.spacing;
        let d = d.f64().max(1.0 / 128.0);
        sp.quarter * sp.ratio.powf((4.0 * d).log2()) * sp.factor
    }

    /// Barlines of individual staves that fall inside measure `m`
    /// (polymeter), with the extra space each needs before its notes.
    fn inner_bars(&self, m: usize) -> Vec<(Frac, f64)> {
        let meas = &self.s.measures[m];
        let end = meas.start + meas.len;
        let mut out: Vec<(Frac, f64)> = vec![];
        for st in &self.s.staves {
            for (t, _) in st.inner_bars.iter().filter(|b| b.0 > meas.start && b.0 < end) {
                let extra = self.st.barlines.padding + 0.6;
                match out.iter_mut().find(|x| x.0 == *t) {
                    Some(x) => x.1 = x.1.max(extra),
                    None => out.push((*t, extra)),
                }
            }
            for b in &st.bars {
                if !meas.aligned && b.start > meas.start && b.start < end {
                    let mut extra = self.st.barlines.padding + 0.6;
                    if b.show_time {
                        extra += time_sig_width(&b.time) + 0.8;
                    }
                    match out.iter_mut().find(|x| x.0 == b.start) {
                        Some(x) => x.1 = x.1.max(extra),
                        None => out.push((b.start, extra)),
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn space_unit(&self, u: &mut Unit) {
        let s = self.s;
        let m = &s.measures[u.first];
        if let Some(n) = u.multirest {
            u.cols = vec![(m.start, 1.0, 0.0)];
            // An instrument-change warning over a multi-bar rest widens it to fit.
            let fit = s
                .staves
                .iter()
                .flat_map(|st| st.voices.iter())
                .flat_map(|v| v.events.iter())
                .filter(|e| e.measure >= u.first && e.measure <= u.last)
                .flat_map(|e| e.texts.iter().filter(|m| m.fit_bar))
                .map(|m| staff_text(m, self.markup_size(m, self.st.text.expression_size)).width() + 3.0)
                .fold(0.0, f64::max);
            let symbols = if s.staves.iter().any(|st| old_style_rest(&self.st.rests, n, st)) { old_style_width(&old_style_symbols(n)) + 3.0 } else { 0.0 };
            let last = &s.measures[u.last];
            u.width = self.st.rests.multi_rest_width.max(fit).max(symbols) + self.clef_before_width(last.start + last.len);
            return;
        }
        let lyric_size = self.st.text.lyric_size;
        let chord_size = self.st.text.chord_size;
        // Collect column times and extents.
        // time, left, right, lyric half-width, chord-symbol width (left-aligned)
        let mut cols: Vec<(Frac, f64, f64, f64, f64, f64)> = vec![];
        let mut add = |t: Frac, l: f64, r: f64, ly: f64, cw: f64, cl: f64| match cols.binary_search_by(|c| c.0.cmp(&t)) {
            Ok(i) => {
                cols[i].1 = cols[i].1.max(l);
                cols[i].2 = cols[i].2.max(r);
                cols[i].3 = cols[i].3.max(ly);
                cols[i].4 = cols[i].4.max(cw);
                cols[i].5 = cols[i].5.max(cl);
            }
            Err(i) => cols.insert(i, (t, l, r, ly, cw, cl)),
        };
        let mut only_measure_rests = true;
        // Numerals and figures of each line: time, and the room they take
        // left and right of the note.
        let mut analysis: BTreeMap<(SymbolKind, usize), Vec<(Frac, f64, f64)>> = BTreeMap::new();
        // Syllables of each lyric line (staff, verse): time and the room
        // they take left and right of the note, and right before a barline.
        let mut lyric_lines: std::collections::BTreeMap<(usize, usize), Vec<(Frac, f64, f64, f64)>> = Default::default();
        // Fingering diagrams of each staff, above and below it.
        let mut diagrams: BTreeMap<(usize, bool), Vec<(Frac, f64, f64)>> = BTreeMap::new();
        // Dynamics that texts go beside, on the line of each staff.
        let mut dynamics: BTreeMap<_, Vec<DynamicPlace>> = BTreeMap::new();
        for (si, st) in s.staves.iter().enumerate() {
            for (vi, v) in st.voices.iter().enumerate() {
                for ei in events_in(v, u.first) {
                    let e = &v.events[ei];
                    for place in [Self::dynamic_place, Self::pedal_place] {
                        let Some((row, mut d)) = place(self, si, vi, ei) else { continue };
                        // One at the start of the next bar is on the same line.
                        let next = v.events.partition_point(|e| e.measure <= u.last);
                        if let Some((r, n)) = v.events.get(next).filter(|n| n.measure == u.last + 1).and_then(|_| place(self, si, vi, next)) {
                            d.next_bar = (r == row && (d.texts || n.texts)).then_some(n.left);
                        }
                        dynamics.entry(row).or_default().push(d);
                    }
                    for (f, d) in diagram::diagrams(e) {
                        let l = diagram::DiagramLayout::of(d, f.scope, self.st);
                        let mid = self.shapes[si][vi][ei].head_w / 2.0;
                        diagrams.entry((si, self.diagram_below(si, vi, ei, f))).or_default().push((e.time, l.left - mid, l.right + mid));
                    }
                    if e.kind == EvKind::Skip {
                        // A spacer in a chords line takes the room of its symbol.
                        if v.symbols != SymbolKind::Chords {
                            add(e.time, 0.0, 0.0, 0.0, 0.0, 0.0);
                            if let Some((d, _)) = self.chords.get(&(si, vi, ei)) {
                                let (l, r) = self.analysis_extent(d);
                                analysis.entry((v.symbols, si)).or_default().push((e.time, l, r));
                            }
                            continue;
                        }
                        let (cl, cw) = self.chord_room(si, vi, ei);
                        add(e.time, 0.0, 0.0, 0.0, cw, cl);
                        continue;
                    }
                    if !matches!(e.kind, EvKind::MeasureRest | EvKind::BarRepeat { .. }) {
                        only_measure_rests = false;
                    }
                    let sh = &self.shapes[si][vi][ei];
                    let mut ly: f64 = 0.0;
                    for (verse, l) in e.lyrics.iter().enumerate() {
                        let Some(l) = l else { continue };
                        let (left, right, at_barline) = lyric_extent(l, verse, lyric_size, sh.head_w, &self.st.lyrics);
                        ly = ly.max(left);
                        lyric_lines.entry((si, verse)).or_default().push((e.time, left, right, at_barline));
                    }
                    let (cl, mut cw) = self.chord_room(si, vi, ei);
                    // Texts that must fit in their bar reserve room like chord symbols.
                    for m in e.texts.iter().filter(|m| m.fit_bar) {
                        let size = self.markup_size(m, self.st.text.expression_size);
                        cw = cw.max(staff_text(m, size).width() + 1.0);
                    }
                    let mut left = sh.left;
                    if st.clefs.iter().any(|(t, _)| *t == e.time && !t.is_zero() && *t != m.start) {
                        left += 3.0 + places::start_key_room(st, e.time);
                    }
                    if let Some((k, old)) = st.inner_key_at(e.time).filter(|_| e.time != m.start && st.tab.is_none()) {
                        left += self.mid_key_room(k, old);
                    }
                    add(e.time, left, sh.right, ly, cw, cl);
                }
            }
        }
        // Key changes inside a bar: room for the signature before the notes there.
        for st in s.staves.iter().filter(|st| st.tab.is_none()) {
            for (t, k, old) in &st.inner_keys {
                if s.measure_at(*t) == u.first && *t != m.start {
                    let clef = if st.clefs.iter().any(|(ct, _)| ct == t) { 3.0 } else { 0.0 };
                    add(*t, self.mid_key_room(*k, *old) + clef, 0.0, 0.0, 0.0, 0.0);
                }
            }
        }
        // The system-wide chord line.
        for (n, ((t, _), w)) in s.chords.iter().zip(&self.system_chord_widths).enumerate() {
            let Some(w) = w.filter(|_| s.measure_at(*t) == u.first) else { continue };
            if let Some(d) = &self.system_analysis[n] {
                add(*t, 0.0, 0.0, 0.0, 0.0, 0.0);
                let (l, r) = self.analysis_extent(d);
                analysis.entry((d.kind, usize::MAX)).or_default().push((*t, l, r));
            } else {
                let (l, r) = self.chord_extent(w * chord_size);
                add(*t, 0.0, 0.0, 0.0, r, l);
            }
        }
        if cols.is_empty() {
            cols.push((m.start, 0.0, 0.0, 0.0, 0.0, 0.0));
        }
        // Barlines of single staves inside the measure need room.
        let inner = self.inner_bars(u.first);
        let note_left: Vec<(Frac, f64)> = cols.iter().map(|c| (c.0, c.1)).collect();
        for (t, extra) in &inner {
            match cols.binary_search_by(|c| c.0.cmp(t)) {
                Ok(i) => cols[i].1 += extra,
                Err(i) => cols.insert(i, (*t, *extra, 0.0, 0.0, 0.0, 0.0)),
            }
        }
        let end = m.start + m.len;
        let pad = self.st.barlines.padding;
        let n = cols.len();
        let col_of = |t: Frac| cols.binary_search_by(|c| c.0.cmp(&t)).ok();
        let mut lead = pad + cols[0].1;
        if cols[0].3 > 0.0 {
            lead = lead.max(cols[0].3 - LYRIC_LEAD);
        }
        if m.repeat_start && u.first > 0 {
            lead += 1.2;
        }
        // Ideal space by duration: each stretch of time between columns gets
        // its share of the space of the shortest note sounding there, so a
        // note's space does not depend on how other staves divide its time.
        let mut gaps = vec![0.0; n];
        for i in 0..n {
            let t = cols[i].0;
            let next_t = if i + 1 < n { cols[i + 1].0 } else { end };
            let delta = next_t - t;
            gaps[i] = if only_measure_rests {
                self.ideal_space(if m.free { m.len.min(Frac::int(1)) } else { m.len }).max(8.0).max(self.bar_repeat_room(u.first))
            } else if delta <= Frac::ZERO {
                0.0
            } else {
                let shortest = s
                    .staves
                    .iter()
                    .flat_map(|st| st.voices.iter())
                    .flat_map(|v| &v.events[events_in(v, u.first)])
                    .filter(|e| e.kind != EvKind::Skip && e.time <= t && t < e.time + e.dur)
                    .map(|e| e.dur)
                    .min()
                    .map_or(delta, |d| d.max(delta));
                self.ideal_space(shortest) * (delta / shortest).f64()
            };
        }
        // Notes of the same value in this measure get the same room: one that
        // another staff subdivides is wider, so its equals widen to match.
        if !only_measure_rests && self.st.spacing.even_rhythms {
            let col_at = |t: Frac| if t == end { Some(n) } else { cols.binary_search_by(|c| c.0.cmp(&t)).ok() };
            let mut by_dur: std::collections::BTreeMap<Frac, Vec<(usize, usize)>> = Default::default();
            for e in s.staves.iter().flat_map(|st| st.voices.iter()).flat_map(|v| &v.events[events_in(v, u.first)]) {
                if !matches!(e.kind, EvKind::Note | EvKind::Rest | EvKind::Slash) {
                    continue;
                }
                if let (Some(i), Some(j)) = (col_at(e.time), col_at(e.time + e.dur)) {
                    if j > i {
                        let spans = by_dur.entry(e.dur).or_default();
                        if !spans.contains(&(i, j)) {
                            spans.push((i, j));
                        }
                    }
                }
            }
            // One pass from the duration-based gaps: each stretch of time
            // widens by the largest factor any note over it needs.
            let mut factor = vec![1.0f64; n];
            for spans in by_dur.values().filter(|v| v.len() > 1) {
                let width = |&(i, j): &(usize, usize)| gaps[i..j].iter().sum::<f64>();
                let target = spans.iter().map(width).fold(0.0, f64::max);
                for sp in spans {
                    let w = width(sp);
                    if w > 1e-9 {
                        for f in &mut factor[sp.0..sp.1] {
                            *f = f.max(target / w);
                        }
                    }
                }
            }
            for (g, f) in gaps.iter_mut().zip(&factor) {
                *g *= f;
            }
        }
        // Room after the barline grows with the spacing of the notes, so the
        // first note does not look crowded against it in a loose measure.
        let lead_gap = if only_measure_rests { 0.0 } else { self.st.spacing.after_barline * gaps[0] };
        let min_gap = self.st.spacing.min_gap;
        let mut mins: Vec<(usize, usize, f64)> = vec![];
        // Notes (with their accidentals, dots, …) must not touch.
        for i in 0..n {
            if i + 1 < n {
                mins.push((i, i + 1, cols[i].2 + cols[i + 1].1 + min_gap));
            } else {
                mins.push((i, n, cols[i].2 + 1.0));
            }
        }
        // Consecutive syllables of a lyric line.
        for list in lyric_lines.values_mut() {
            list.sort_by(|a, b| a.0.cmp(&b.0));
            list.dedup_by(|b, a| {
                let same = a.0 == b.0;
                if same {
                    a.1 = a.1.max(b.1);
                    a.2 = a.2.max(b.2);
                    a.3 = a.3.max(b.3);
                }
                same
            });
            for w in list.windows(2) {
                if let (Some(i), Some(j)) = (col_of(w[0].0), col_of(w[1].0)) {
                    if j > i {
                        mins.push((i, j, w[0].2 + w[1].1 + LYRIC_GAP));
                    }
                }
            }
            if let Some(&(t, _, _, ly)) = list.last() {
                if let Some(i) = col_of(t) {
                    mins.push((i, n, ly + LYRIC_GAP));
                }
            }
        }
        // An ending of one bar holds its texts.
        let closes = !matches!(m.bar_end, BarType::Single) || s.measures.get(u.last + 1).is_none_or(|m| m.volta.is_some());
        if closes {
            let room = self.volta_room(u.first);
            if room > 0.0 {
                mins.push((0, n, room));
            }
        }
        // Consecutive dynamics, where a text beside one needs room: else the
        // second would move to the right of its note (Gould, p. 103).
        for list in dynamics.values_mut() {
            list.sort_by_key(|d| d.time);
            for w in list.windows(2).filter(|w| w[0].texts || w[1].texts) {
                if let (Some(i), Some(j)) = (col_of(w[0].time), col_of(w[1].time)) {
                    if j > i {
                        mins.push((i, j, w[0].right + w[1].left + w[0].gap));
                    }
                }
            }
            if let Some((i, d, left)) = list.last().and_then(|d| Some((col_of(d.time)?, d, d.next_bar?))) {
                mins.push((i, n, d.right + left + d.gap - pad));
            }
        }
        // Consecutive fingering diagrams of one staff.
        for list in diagrams.values_mut() {
            list.sort_by(|a, b| a.0.cmp(&b.0));
            if let Some(&(t, l, _)) = list.first() {
                if t == cols[0].0 {
                    lead = lead.max(l);
                }
            }
            for w in list.windows(2) {
                if let (Some(i), Some(j)) = (col_of(w[0].0), col_of(w[1].0)) {
                    if j > i {
                        mins.push((i, j, w[0].2 + w[1].1 + diagram::GAP));
                    }
                }
            }
            if let Some((i, r)) = list.last().and_then(|&(t, _, r)| Some((col_of(t)?, r))) {
                mins.push((i, n, r));
            }
        }
        // Consecutive numerals and figures of one line.
        for list in analysis.values_mut() {
            list.sort_by(|a, b| a.0.cmp(&b.0));
            for w in list.windows(2) {
                if let (Some(i), Some(j)) = (col_of(w[0].0), col_of(w[1].0)) {
                    if j > i {
                        mins.push((i, j, w[0].2 + w[1].1 + ANALYSIS_GAP));
                    }
                }
            }
            if let Some((i, r)) = list.last().and_then(|&(t, _, r)| Some((col_of(t)?, r))) {
                mins.push((i, n, r + ANALYSIS_GAP - pad));
            }
        }
        // Consecutive chord symbols (left-aligned on their notes).
        let chords: Vec<usize> = (0..n).filter(|&i| cols[i].4 > 0.0).collect();
        for w in chords.windows(2) {
            mins.push((w[0], w[1], cols[w[0]].4 + cols[w[1]].5 + 0.8));
        }
        if let Some(&i) = chords.last() {
            mins.push((i, n, cols[i].4 + 0.8 - pad));
        }
        let mut tail = 0.0;
        // A clef change at the next barline is drawn before it: make room.
        tail += self.clef_before_width(end);
        // A barline wider than a single line (double, final, end repeat)
        // reaches left of the measure's end: keep the last note's room clear of it.
        tail += self.bar_end_reach(u.last);
        let times = cols
            .iter()
            .map(|c| (c.0, note_left.iter().find(|x| x.0 == c.0).map_or(0.0, |x| x.1)))
            .collect();
        u.springs = Some(Springs { times, lead, lead_gap, gaps, mins, tail });
        // Key / time changes at the start of the measure (drawn when not at a system start).
        let mut cw = 0.0;
        if self.shows_keys(u.first) {
            let maxk = s.staves.iter().map(|st| {
                let b = st.bar_at(m.start);
                st.keys[b].fifths().abs().max(st.keys[b.saturating_sub(1)].fifths().abs())
            }).max().unwrap_or(0);
            cw += maxk as f64 * 1.1 + 1.0;
        }
        if m.show_time && u.first > 0 {
            cw += self.time_room(m.start, 1.0);
        }
        cw += self.clef_after_width(m.start);
        u.change_width = cw;
    }

    /// The barline drawn at the end of measure `mi`, before any start
    /// repeat of the next system is combined with it.
    fn bar_end_kind(&self, mi: usize) -> BarType {
        let s = self.s;
        let kind = s.measures[mi].bar_end;
        if kind == BarType::Single && self.st.barlines.double_before_key_change && mi + 1 < s.measures.len() && s.measures[mi + 1].key_change {
            return BarType::Double;
        }
        // Bars with a meter and bars without are set apart (Gould, p. 612).
        if kind == BarType::Single && self.st.free_meter.double_barlines && mi + 1 < s.measures.len() && s.measures[mi].time.is_free() != s.measures[mi + 1].time.is_free() {
            return BarType::Double;
        }
        kind
    }

    /// The barline at the end of measure `mi` in a system that shows the
    /// staves `vis`: a key change only on staves left out of it (see
    /// [`crate::model::CondensedGroup`]) makes no double barline.
    fn bar_end_kind_on(&self, mi: usize, vis: &[bool]) -> BarType {
        let kind = self.bar_end_kind(mi);
        let s = self.s;
        if s.condensed.is_empty() || kind != BarType::Double || s.measures[mi].bar_end == BarType::Double || s.measures[mi].time.is_free() != s.measures[mi + 1].time.is_free() {
            return kind;
        }
        let t = s.measures[mi + 1].start;
        let seen = s.staves.iter().zip(vis).any(|(st, v)| *v && st.bars.iter().any(|b| b.start == t && b.key_change));
        if seen { kind } else { BarType::Single }
    }

    /// Whether a bar divided between systems is marked where it breaks off.
    fn split_bar_mark(&self) -> bool {
        match self.st.barlines.split_bar_mark.as_str() {
            "always" => true,
            "never" => false,
            _ => self.o.is_part_score(),
        }
    }

    /// Two short diagonal strokes on the middle line of each staff, ending
    /// at `x`: where a bar divided between systems breaks off (Gould, p. 490).
    fn draw_split_bar_mark(&self, c: &mut Canvas, x: f64, mids: &[f64], staves: &[usize]) {
        let (w, rise, t, gap) = (SPLIT_MARK_WIDTH, 0.6, 0.3, 0.38);
        let a = x - 0.3 - w;
        for &si in staves {
            let st = &self.s.staves[si];
            if st.ossia.is_some() {
                continue;
            }
            let y0 = mids[si];
            for cy in [y0 - gap, y0 + gap] {
                c.poly(vec![(a, cy + rise / 2.0 + t / 2.0), (a, cy + rise / 2.0 - t / 2.0), (a + w, cy - rise / 2.0 - t / 2.0), (a + w, cy - rise / 2.0 + t / 2.0)]);
            }
        }
    }

    /// How far the barline at the end of measure `mi` reaches left of its x
    /// beyond a single thin line, repeat dots included.
    fn bar_end_reach(&self, mi: usize) -> f64 {
        let bs = &self.st.barlines;
        let (thin, thick) = (bs.thin_thickness, bs.thick_thickness);
        let tts = self.ed.thin_thick_barline_separation;
        let dots = bs.repeat_dot_separation + glyph("repeatDot").width();
        if self.s.measures[mi].split_end && self.split_bar_mark() {
            return SPLIT_MARK_WIDTH + 0.5;
        }
        match self.bar_end_kind(mi) {
            BarType::Double => thin + bs.separation,
            BarType::Final => thick + tts,
            BarType::RepeatEnd => thick + tts + dots,
            BarType::RepeatBoth => thick / 2.0 + tts + dots,
            _ => 0.0,
        }
    }

    /// Room for clef changes drawn before the barline at `t`.
    fn clef_before_width(&self, t: Frac) -> f64 {
        let w = self
            .s
            .staves
            .iter()
            .flat_map(|st| st.clefs.iter().filter(|(ct, _)| *ct == t && !t.is_zero() && !st.clefs_after.contains(ct)))
            .map(|(_, c)| c.change_width())
            .fold(0.0, f64::max);
        if w > 0.0 { w + CLEF_CHANGE_GAP + 0.4 } else { 0.0 }
    }

    /// Room for clef changes drawn after the barline at `t` (cue clefs).
    fn clef_after_width(&self, t: Frac) -> f64 {
        if t.is_zero() {
            return 0.0;
        }
        // An ossia staff starting here also shows its key signature after its clef.
        let w = self
            .s
            .staves
            .iter()
            .flat_map(|st| st.clefs.iter().filter(|(ct, _)| *ct == t && st.clefs_after.contains(ct)).map(move |c| (st, c)))
            .map(|(st, (_, c))| match &st.ossia {
                Some(o) => (c.change_width() + if st.key_at(t).fifths() != 0 { key_width(st.key_at(t), None) + 0.4 } else { 0.0 }) * o.scale,
                None => c.change_width(),
            })
            .fold(0.0, f64::max);
        // So does a staff that starts here (`crate::doubling`).
        let w = self
            .s
            .staves
            .iter()
            .filter(|st| places::starts(st, t))
            .filter(|st| st.clefs_after.contains(&t))
            .map(|st| st.clef_at(t).change_width())
            .fold(w, f64::max);
        if w > 0.0 { w + CLEF_CHANGE_GAP + 0.4 } else { 0.0 }
    }

    /// Widest time signature any staff shows at `t`.
    fn max_time_width(&self, t: Frac) -> f64 {
        self.s.staves.iter().map(|st| time_sig_width(&st.bars[st.bar_at(t)].time)).fold(0.0, f64::max)
    }

    /// Room for the time signatures at `t` and the gap after them: none where
    /// a free meter shows no sign.
    fn time_room(&self, t: Frac, gap: f64) -> f64 {
        let w = self.max_time_width(t);
        if w > 0.0 { w + gap } else { 0.0 }
    }

    // ── line breaking ───────────────────────────────────────────────────
    /// The rules in music in effect on staff `si` at `t`.
    fn scope_at(&self, si: usize, t: Frac) -> u32 {
        let st = &self.s.staves[si];
        st.scope_at(t).unwrap_or(self.s.parts[st.part].scope)
    }

    /// The fields of an instrument name, on the first system or a later one.
    fn name_fields(&self, p: &crate::model::Part, first: bool, name: &str) -> [(&'static str, FieldValue); 3] {
        let short = match self.st.names.show.as_str() {
            "full" => false,
            "short" => true,
            _ => !first,
        };
        [("part", p.handle.clone().into()), ("short", FieldValue::Bool(short)), ("text", name.replace('\n', " ").into())]
    }

    fn name_of(&self, p: &crate::model::Part, first: bool, t: Frac) -> Option<String> {
        let show = self.st.names.show.as_str();
        if matches!(show, "none" | "staves") || (self.s.parts.len() == 1 && (!self.st.names.single_part || !first)) {
            return None;
        }
        // After an instrument change, the new instrument's names.
        let (full, short) = p.names_at(t);
        let n = match show {
            "full" => full,
            "short" => short,
            _ => if first { full } else { short },
        };
        if n.is_empty() { None } else { Some(n.to_string()) }
    }

    /// The name of a part's divided staff `k` in a system from `t`: the
    /// part's name and the division (`Vln. I 2`, `Vln. I solo`).
    fn divided_name(&self, p: &crate::model::Part, first: bool, t: Frac, k: usize) -> Option<String> {
        let name = self.name_of(p, first, t);
        if !self.st.divisi.staff_labels {
            return if k == 0 { name } else { None };
        }
        // The widest divisi on staves in the system names the staves.
        let d = p.divisi.iter().filter(|d| d.mode == crate::ast::DivisiMode::Staves && d.end > t).min_by_key(|d| d.start)?;
        let label = d.names.get(k.min(d.names.len().saturating_sub(1)))?;
        Some(match name {
            Some(n) => format!("{n} {label}"),
            None => label.clone(),
        })
    }

    /// The names that a part's staves may have at the start of a system, the
    /// first one or a later one.
    fn possible_names(&self, p: &crate::model::Part, first: bool) -> Vec<String> {
        let slots = self.slots(p, None);
        let mut times: Vec<Frac> = std::iter::once(Frac::ZERO).chain(p.changes.iter().map(|c| c.time)).collect();
        let mut names = vec![];
        if !slots.is_empty() {
            // Any of the staves may be shown alone, or with others.
            let mut sets: Vec<Vec<usize>> = std::iter::once(slots.clone()).chain(slots.iter().map(|&s| vec![s])).collect();
            sets.extend(slots.iter().enumerate().flat_map(|(i, &a)| slots[i + 1..].iter().map(move |&b| vec![a, b])));
            for t in times {
                names.extend(sets.iter().flat_map(|set| self.place_names(p, first, t, set)).map(|(_, name)| name));
            }
        } else {
            // Any system may start after an instrument change.
            names.extend(times.iter().take(if first { 1 } else { usize::MAX }).filter_map(|&t| self.name_of(p, first, t)));
            // Divided staves: the name and the division.
            let staves = || p.divisi.iter().filter(|d| d.mode == crate::ast::DivisiMode::Staves);
            times.extend(staves().map(|d| d.start));
            let most = staves().map(|d| d.divisions).max().unwrap_or(0);
            names.extend(times.iter().flat_map(|&t| (0..most).filter_map(move |k| self.divided_name(p, first, t, k))));
        }
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Call `f` with each line of text that an instrument name may have, in
    /// every scope and with the fields it may be drawn in.
    fn each_name_line(&self, first: bool, mut f: impl FnMut(u32, &[(&'static str, FieldValue)], &str)) {
        for p in &self.s.parts {
            let names = self.possible_names(p, first);
            if names.is_empty() {
                continue;
            }
            let starts = self.s.measures.iter().take(if first { 1 } else { usize::MAX }).map(|m| m.start);
            let mut scopes: Vec<u32> = starts.flat_map(|t| p.staves.clone().map(move |si| self.scope_at(si, t))).collect();
            scopes.sort_unstable();
            scopes.dedup();
            for name in &names {
                let fields = self.name_fields(p, first, name);
                for &scope in &scopes {
                    name.split('\n').for_each(|line| f(scope, &fields, line));
                }
            }
        }
    }

    fn names_width(&self, first: bool) -> f64 {
        *self.name_widths[first as usize].get_or_init(|| {
            let mut w: f64 = 0.0;
            self.each_name_line(first, |scope, fields, line| w = w.max(Text::plain("name", scope, line, self.st.text.name_size).with(fields).width()));
            if w > 0.0 { w + 1.2 } else { 0.0 }
        })
    }

    /// How far the staves of a system start from the left margin: room for
    /// the names and brackets, and on the first system for the indent
    /// (`layout.first-indent`), measured from where the later systems start
    /// (`layout.indent`).
    fn system_indent(&self, first: bool) -> f64 {
        let half = self.page.line_width / 2.0;
        let later = self.names_width(false).max(self.st.later_indent(self.page.staff_space_mm).min(half));
        let mut names = if first { self.names_width(true).max(later) } else { later };
        if first {
            let indent = self.st.first_indent(self.page.staff_space_mm).unwrap_or_else(|| self.auto_first_indent(self.names_width(false)));
            if indent > 0.0 {
                names = names.max((later + indent).min(half.max(later)));
            }
        }
        names + self.bracket_space()
    }

    /// The indent of the first system with `layout.first-indent: auto`.
    /// Gould (p. 486) indents the first system of a piece and of each
    /// movement, also where no names need the room. Where the later systems
    /// have names (`later`, their width), the full names see to it. Not where
    /// the music is a snippet, with no page of its own.
    fn auto_first_indent(&self, later: f64) -> f64 {
        let on_paper = self.page.width_mm.is_some() && self.o.line_width_mm.is_none() && self.o.width.is_none();
        if on_paper && later == 0.0 && !self.o.is_lead_sheet() && self.st.layout.template != "blank" { FIRST_INDENT } else { 0.0 }
    }

    fn bracket_space(&self) -> f64 {
        let mut sp: f64 = 0.0;
        if self.s.staves.len() > 1 {
            sp = 0.5;
        }
        if self.s.parts.iter().any(places::braced) {
            sp = sp.max(0.8 + self.st.brackets.brace_width);
        }
        if !self.bracket_groups().is_empty() {
            let braces = self.s.parts.iter().any(|p| p.staves.len() > 1 && p.divisi.is_empty() && (self.slots(p, None).is_empty() || places::braced(p)));
            sp = sp.max(1.4 + self.st.brackets.thickness + if braces { self.st.brackets.brace_width + 0.4 } else { 0.0 });
        }
        // Room for a sub-bracket outside the bracket.
        if self.st.divisi.sub_bracket && self.s.parts.iter().any(|p| p.divisi.iter().any(|d| d.mode == crate::ast::DivisiMode::Staves)) {
            sp += 1.0;
        } else if self.s.parts.iter().any(|p| self.slots(p, None).len() > 1) {
            sp += 1.0;
        }
        sp
    }

    /// Clef, key, time and start-repeat positions at a system start.
    fn prefix(&self, unit: usize, first_system: bool) -> Prefix {
        let m = &self.s.measures[self.units[unit].first];
        let there = || self.s.staves.iter().filter(|st| places::there(st, m.start));
        let clef_w = there().map(|st| glyph(st.clef_at(m.start).info().glyph).width()).fold(0.0, f64::max);
        let clef_x = 0.8;
        let mut x = clef_x + clef_w + 0.9;
        let key_x = x;
        let maxk = there().map(|st| st.key_at(m.start).fifths().abs()).max().unwrap_or(0);
        if maxk > 0 {
            x += maxk as f64 * (glyph("accidentalSharp").width() + 0.1) + 0.7;
        }
        let time_x = x;
        let shows_time = first_system || self.s.staves.iter().any(|st| {
            let b = &st.bars[st.bar_at(m.start)];
            b.show_time && b.start == m.start
        });
        if shows_time {
            x += self.time_room(m.start, 0.9);
        }
        let mut repeat_x = None;
        if m.repeat_start {
            repeat_x = Some(x);
            x += 2.1;
        }
        Prefix { clef_x, key_x, time_x, repeat_x, end: x }
    }

    fn justify_mode(&self) -> &str {
        self.st.spacing.justify.as_str()
    }

    /// The width a bar needs for the bar repeat sign in it (or half of one
    /// on its barline), so that a sign of many slashes stays inside its bars.
    fn bar_repeat_room(&self, mi: usize) -> f64 {
        let one = glyph("repeat1Bar").width();
        let step = glyph("repeat2Bars").width() - one;
        let mut room: f64 = 0.0;
        for e in self.s.staves.iter().flat_map(|st| st.voices.iter()).flat_map(|v| v.events.iter()).filter(|e| e.measure == mi) {
            if let EvKind::BarRepeat { bars, index, .. } = e.kind {
                let w = one + step * (bars as f64 - 1.0);
                let even = bars > 1 && bars % 2 == 0;
                if index == bars / 2 {
                    room = room.max(if even { w / 2.0 + 2.0 } else { w + 3.0 });
                } else if even && index + 1 == bars / 2 {
                    room = room.max(w / 2.0 + 2.0);
                }
            }
        }
        room
    }

    /// For each measure, whether a multi-bar repeat sign goes on past its
    /// end, so that no system may end there.
    fn inside_bar_repeats(&self) -> Vec<bool> {
        let mut keep = vec![false; self.s.measures.len()];
        for e in self.s.staves.iter().flat_map(|st| st.voices.iter()).flat_map(|v| v.events.iter()) {
            if let EvKind::BarRepeat { bars, index, .. } = e.kind {
                if index + 1 < bars {
                    if let Some(k) = keep.get_mut(e.measure) {
                        *k = true;
                    }
                }
            }
        }
        keep
    }

    /// Bars in measures `a..=b`: the rest of a bar divided between systems
    /// is not another bar.
    fn bars_in(&self, a: usize, b: usize) -> usize {
        (a..=b).filter(|&m| !self.s.measures[m].split_start).count()
    }

    /// Where to divide the bars too wide for a system of their own (Gould,
    /// p. 489: a bar may be split between systems when it does not fit on
    /// one): into as few pieces as fit, as even as the beats allow, each
    /// ending on a beat.
    fn long_bars(&self) -> Vec<Frac> {
        if !self.st.layout.split_long_bars || self.page.line_width >= UNBROKEN {
            return vec![];
        }
        let mut out = vec![];
        for (ui, u) in self.units.iter().enumerate() {
            let m = &self.s.measures[u.first];
            if u.first != u.last || u.multirest.is_some() || !m.aligned || m.pickup || u.cols.is_empty() {
                continue;
            }
            let avail = self.page.line_width - self.system_indent(ui == 0) - self.prefix(ui, ui == 0).end;
            // A bar that only has to give up some of the even widening for its
            // accidentals or texts, or be a little tight, still fits.
            let width = u.width_at(1.0);
            if avail <= 0.0 || u.width_at(self.min_stretch()) <= avail {
                continue;
            }
            // Beats that start a column: where the bar may be divided. A bar
            // without a meter may be divided before any beam or note.
            let unmetered = m.free || self.s.staves.iter().any(|st| !st.bars[st.bar_at(m.start)].stops.is_empty());
            let beats: Vec<Frac> = if unmetered {
                self.free_divisions(u.first)
            } else {
                // A bar longer than its meter goes on with the same beats.
                let cycles = (0..).map(|k| m.time.len() * Frac::int(k)).take_while(|c| *c < m.len);
                cycles.flat_map(|c| m.time.beats().into_iter().map(move |b| m.start + c + b)).collect()
            };
            let cols = u.springs.as_ref().map_or_else(|| u.cols.clone(), |sp| sp.place(1.0).0);
            let beats: Vec<(Frac, f64)> = beats
                .into_iter()
                .filter_map(|t| cols.iter().find(|c| c.0 == t).map(|c| (t, c.1)))
                .collect();
            if beats.is_empty() {
                continue;
            }
            // A continuing system also needs room for its clef and key.
            let room = avail * 0.95;
            let pieces = (width / room).ceil().max(2.0) as usize;
            let mut from = 0.0;
            let mut chosen: Vec<Frac> = vec![];
            for k in 1..pieces {
                let target = width * k as f64 / pieces as f64;
                let best = beats
                    .iter()
                    .filter(|b| b.1 > from && b.1 - from <= room && chosen.last().is_none_or(|c| b.0 > *c))
                    .min_by(|a, b| (a.1 - target).abs().total_cmp(&(b.1 - target).abs()));
                let Some(&(t, x)) = best else { break };
                chosen.push(t);
                from = x;
            }
            out.extend(chosen);
        }
        out
    }

    /// Times inside measure `mi`, which has no meter or a cadenza in it, where it may be divided:
    /// where a note or rest starts and no beam, tuplet or other note goes on.
    fn free_divisions(&self, mi: usize) -> Vec<Frac> {
        let m = &self.s.measures[mi];
        let (mut starts, mut blocked): (Vec<Frac>, Vec<(Frac, Frac)>) = (vec![], vec![]);
        for st in &self.s.staves {
            for (vi, v) in st.voices.iter().enumerate() {
                for e in v.events.iter().filter(|e| e.measure == mi && matches!(e.kind, EvKind::Note | EvKind::Rest)) {
                    starts.push(e.time);
                    blocked.push((e.time, e.end()));
                }
                blocked.extend(v.tuplets.iter().map(|t| (v.events[t.first].time, v.events[t.last].end())));
                blocked.extend(beam_event_groups(st, vi, &self.st.beams).iter().map(|g| (v.events[g[0]].time, v.events[g[g.len() - 1]].end())));
            }
        }
        starts.retain(|t| *t > m.start && !blocked.iter().any(|b| b.0 < *t && *t < b.1));
        starts.sort();
        starts.dedup();
        starts
    }

    /// Whether a system must end after unit `j`, when it starts at unit `i`:
    /// at a `#break`, or once it holds its `bars` (`layout.bars-per-system`).
    fn must_end(&self, i: usize, j: usize, bars: Option<usize>) -> bool {
        let (a, b) = (self.units[i].first, self.units[j].last);
        self.s.measures[b].break_after || bars.is_some_and(|n| self.bars_in(a, b) >= n)
    }

    /// The width systems fill, and where each ends. On a page as wide as the
    /// music, a system ends only where the score asks for it, and all of them
    /// are as wide as the widest, so that they share a right edge; if that is
    /// wider than `page.auto-width`, they break and fill that width as on paper.
    fn system_ends(&self) -> (f64, Vec<usize>) {
        let line = self.page.line_width;
        // Empty staves have no music to give them a width.
        if !self.page.fit_width || (self.st.layout.template == "blank" && line < UNBROKEN) {
            return (line, self.choose_breaks(line));
        }
        let counts = self.st.bars_per_system();
        let mut ends = vec![];
        let mut widest: f64 = 0.0;
        let mut i = 0;
        while i < self.units.len() {
            let bars = counts.get(ends.len()).or(counts.last()).copied().flatten();
            let j = (i..self.units.len()).find(|&j| self.must_end(i, j, bars)).unwrap_or(self.units.len() - 1);
            let first = i == 0;
            let start = self.system_indent(first) + self.prefix(i, first).end;
            widest = widest.max(start + self.place_units(i..j + 1, f64::INFINITY).2);
            i = j + 1;
            ends.push(i);
        }
        if widest <= line {
            (widest, ends)
        } else {
            (line, self.choose_breaks(line))
        }
    }

    /// Space the units of a system at one stretch, so equal durations get
    /// equal room in every measure, narrower if that overflows `avail`: the
    /// columns and width of each unit, and the width of them all.
    fn place_units(&self, units: std::ops::Range<usize>, avail: f64) -> (Vec<Vec<(Frac, f64, f64)>>, Vec<f64>, f64) {
        let max_stretch = self.units[units.clone()].iter().map(|u| u.stretch).fold(1.0, f64::max);
        let place = |s: f64| -> (Vec<Vec<(Frac, f64, f64)>>, Vec<f64>) {
            self.units[units.clone()]
                .iter()
                .map(|u| match &u.springs {
                    Some(sp) => sp.place(s),
                    None => (u.cols.clone(), u.width),
                })
                .unzip()
        };
        let changes: f64 = self.units[units.clone()].iter().skip(1).map(|u| u.change_width).sum();
        let total_at = |w: &[f64]| w.iter().sum::<f64>() + changes;
        let (mut cols, mut widths) = place(max_stretch);
        let min_stretch = self.min_stretch();
        if total_at(&widths) > avail && max_stretch > min_stretch {
            let (mut lo, mut hi) = (min_stretch, max_stretch);
            for _ in 0..24 {
                let mid = (lo + hi) / 2.0;
                if total_at(&place(mid).1) > avail {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            (cols, widths) = place(lo);
        }
        let total = total_at(&widths);
        (cols, widths, total)
    }

    /// The least the ideal spacing may be stretched by (`spacing.min-stretch`).
    fn min_stretch(&self) -> f64 {
        self.st.spacing.min_stretch.clamp(0.5, 1.0)
    }

    /// Choose line breaks that balance the systems (minimum total squared
    /// slack, like Knuth–Plass for paragraphs), honouring forced breaks and
    /// avoiding a nearly empty last system.
    ///
    /// Measures are weighed by the room their rhythm takes (stretch 1). The
    /// even widening that makes room for accidentals and texts is wanted, but
    /// gives way: a system too narrow for all of it costs in proportion to
    /// what it has to give up, as [`Engraver::place_units`] will. Only where
    /// the systems would else be sparse, such as one bar in each, is the
    /// rhythm itself drawn tighter (down to `spacing.min-stretch`).
    fn choose_breaks(&self, total: f64) -> Vec<usize> {
        let n = self.units.len();
        if n == 0 {
            return vec![];
        }
        let (first_indent, later_indent) = (self.system_indent(true), self.system_indent(false));
        let avail_from = |i: usize| total - if i == 0 { first_indent } else { later_indent } - self.prefix(i, i == 0).end;
        let counts = self.st.bars_per_system();
        let (listed, per_system) = counts.split_at(counts.len() - 1);
        let per_system = per_system[0];
        let keep = self.inside_bar_repeats();
        // Systems that end at a long rest leave time to turn the page.
        let turns: Option<Vec<f64>> = (self.st.layout.page_turns == "rests" && self.turns().is_some()).then(|| (0..n).map(|k| self.turn_after(k)).collect());
        // A system starting at unit 0 is the first; others are not.
        let fill = self.st.spacing.last_system_fill;
        let mut best = vec![f64::INFINITY; n + 1];
        let mut next = vec![n; n + 1];
        best[n] = 0.0;
        let normal: Vec<f64> = self.units.iter().map(|u| u.width_at(1.0)).collect();
        let least: Vec<f64> = self.units.iter().map(|u| u.width_at(self.min_stretch())).collect();
        // The systems that a list gives their bars one by one come first.
        let mut ends: Vec<usize> = vec![];
        for bars in listed {
            let i = ends.last().copied().unwrap_or(0);
            let avail = avail_from(i).max(1.0);
            let mut squeezed = 0.0;
            let mut end = n;
            for j in i..n {
                squeezed += least[j] + if j > i { self.units[j].change_width } else { 0.0 };
                if squeezed > avail && j > i {
                    end = j;
                    break;
                }
                if self.must_end(i, j, *bars) {
                    end = j + 1;
                    break;
                }
            }
            if i == n {
                break;
            }
            ends.push(end);
        }
        let start = ends.last().copied().unwrap_or(0);
        for i in (start..n).rev() {
            let avail = avail_from(i).max(1.0);
            let (mut squeezed, mut used, mut wanted) = (0.0, 0.0, 0.0);
            for j in i..n {
                let u = &self.units[j];
                let change = if j > i { u.change_width } else { 0.0 };
                squeezed += least[j] + change;
                used += normal[j] + change;
                wanted += u.width + change;
                if squeezed > avail && j > i {
                    break;
                }
                let end = j + 1;
                let bars = self.bars_in(self.units[i].first, self.units[j].last);
                // `layout.bars-per-system`: a system ends once it holds that
                // many bars, and a shorter one costs as if it were nearly empty.
                let full = per_system.is_some_and(|n| bars >= n);
                let forced = self.s.measures[u.last].break_after || full;
                // Never inside the bars of a multi-bar repeat sign.
                if !forced && end < n && keep[u.last] {
                    continue;
                }
                let slack = ((avail - used) / avail).max(0.0);
                let tight = ((wanted - avail) / wanted.max(1.0)).max(0.0);
                let cost = if end == n {
                    // The last system may be ragged, but should not be nearly empty.
                    let short = (fill - wanted / avail).max(0.0);
                    short * short * 40.0
                } else {
                    slack * slack * 10.0 + 1.0
                };
                let squeeze = ((used - avail) / avail).max(0.0);
                let cost = cost + tight * tight * 10.0 + if squeeze > 0.0 { 1.5 + squeeze * squeeze * 100.0 } else { 0.0 };
                // Between layouts that are about as evenly full, prefer even
                // numbers of bars per system (phrases are usually 2, 4 or 8 bars).
                let turn = turns.as_ref().filter(|_| end < n).map_or(0.0, |t| (t[j] / turns::SECONDS).min(1.0));
                let cost = cost + if bars % 2 == 1 && per_system.is_none() && turn < 1.0 { self.st.spacing.odd_bars_penalty } else { 0.0 };
                let short = per_system.filter(|_| end < n && !self.s.measures[u.last].break_after).map_or(0, |n| n.saturating_sub(bars));
                let cost = cost + short as f64 * 50.0;
                let cost = cost - TURN_BONUS * turn;
                if best[end].is_finite() && cost + best[end] < best[i] {
                    best[i] = cost + best[end];
                    next[i] = end;
                }
                if forced {
                    break;
                }
            }
            if !best[i].is_finite() {
                // Even one unit is too wide: give it a system of its own.
                best[i] = best[i + 1] + 100.0;
                next[i] = i + 1;
            }
        }
        let mut i = start;
        while i < n {
            i = next[i];
            ends.push(i);
        }
        ends
    }

    fn break_systems(&self) -> Vec<SystemPlan> {
        let mut plans = vec![];
        let mut i = 0;
        let n = self.units.len();
        let (total, ends) = self.system_ends();
        for j in ends {
            let first = plans.is_empty();
            let indent = self.system_indent(first);
            let prefix = self.prefix(i, first).end;
            let avail = total - indent - prefix;
            let used: f64 = (i..j).map(|k| self.units[k].width + if k > i { self.units[k].change_width } else { 0.0 }).sum();
            let last_system = j >= n;
            let only_system = last_system && plans.is_empty();
            let fill = self.st.spacing.last_system_fill;
            // (A hair of slack: the widest system is exactly `avail` wide.)
            let (cols, widths, natural) = self.place_units(i..j, avail + 1e-6);
            // Whether the last system is full enough to stretch goes by the
            // measures' own widths, as used for line breaking.
            let auto_ragged = if only_system { used < avail * fill.min(0.35) } else { used < avail * fill };
            let ragged = match self.justify_mode() {
                "ragged" => true,
                "all" => false,
                "ragged-last" => last_system,
                _ => last_system && auto_ragged,
            };
            let scale = if ragged && natural <= avail { 1.0 } else { avail / natural };
            let mut unit_x = vec![];
            let mut x = indent + prefix;
            for k in i..j {
                let u = &self.units[k];
                let cw = if k > i { u.change_width } else { 0.0 };
                x += cw;
                unit_x.push(x);
                x += widths[k - i] * scale;
            }
            plans.push(SystemPlan { units: i..j, first, prefix, indent, scale, unit_x, cols, widths, around: Around::default() });
            i = j;
        }
        plans
    }

    /// Work out what drawing a system asks about whole voices and staves, so
    /// that a system is drawn from its own music alone (see [`slice`]).
    fn compute_whole(&mut self) {
        let voice = |v: &crate::model::Voice| {
            let shown: Vec<usize> = (0..v.lines.len()).filter(|&i| v.lines[i].spec.notes != Some(true)).collect();
            let lanes = lines::span_lanes(&shown.iter().map(|&i| (v.lines[i].start, v.lines[i].end)).collect::<Vec<_>>(), false);
            let mut line_lanes = vec![0; v.lines.len()];
            for (&i, lane) in shown.iter().zip(lanes) {
                line_lanes[i] = lane;
            }
            WholeVoice {
                hairpin_lanes: lines::span_lanes(&v.hairpins.iter().map(|h| (h.start, h.end)).collect::<Vec<_>>(), true),
                line_lanes,
                spacers: !v.events.is_empty() && v.events.iter().all(|e| e.kind == EvKind::Skip),
            }
        };
        self.whole = self.s.staves.iter().map(|st| st.voices.iter().map(voice).collect()).collect();
        let reach = |st: &Staff, line: &(Frac, Frac, i8)| {
            let on = || notes_under(st, *line).map(|n| n.3);
            Some((on().min()?, on().max()?))
        };
        self.octave_reach = self.s.staves.iter().map(|st| st.octave_lines.iter().map(|l| reach(st, l)).collect()).collect();
    }

    /// Work out what each system shows because of the systems before it or
    /// of the whole score.
    fn resolve_systems(&self, plans: &mut [SystemPlan]) {
        let s = self.s;
        let divides = self.divides_systems();
        let mut before: Option<(Frac, Frac)> = None;
        for (i, plan) in plans.iter_mut().enumerate() {
            let (m_first, m_last) = self.measures_of(plan);
            let now = (s.measures[m_first].start, s.measures[m_last].start + s.measures[m_last].len);
            plan.around = Around {
                vis: self.visible_staves(m_first, m_last, i),
                restated: (0..s.staves.len()).map(|si| self.restated_label(si, m_first, m_last, before).map(|(m, l)| (m, l.to_string()))).collect(),
                divisi: (0..s.staves.len()).map(|si| self.divisi_system_label(si, now, before)).collect(),
                divider: i > 0 && divides,
            };
            before = Some(now);
        }
    }

    /// The first and last measure of a system.
    fn measures_of(&self, plan: &SystemPlan) -> (usize, usize) {
        (self.units[plan.units.start].first, self.units[plan.units.end - 1].last)
    }

    /// The staves that show the system-wide line of `kind` in a system with
    /// these visible staves (`chords.system`, `chords.part-scores`): the
    /// highest shown staff of each group, of each part, of each part named,
    /// or of the system. Numerals and figures go under the lowest instead.
    fn system_symbol_staves(&self, kind: SymbolKind, vis: &[bool]) -> Vec<bool> {
        let s = self.s;
        let mut out = vec![false; vis.len()];
        if !s.chord_kinds.contains(&kind) {
            return out;
        }
        let first_shown = |parts: std::ops::RangeInclusive<usize>| {
            let mut shown = parts.flat_map(|pi| s.parts[pi].staves.clone()).filter(|&si| vis[si]);
            if kind == SymbolKind::Chords { shown.next() } else { shown.last() }
        };
        let staves = self.st.symbol_staves(kind, self.part_score());
        match &staves {
            ChordStaves::Nowhere => {}
            // A lead sheet has them, whichever parts the full score puts them on.
            ChordStaves::Labelled(l) if self.o.is_lead_sheet() && !s.parts.iter().any(|p| l.contains(&p.handle)) => {
                if let Some(si) = vis.iter().position(|v| *v) {
                    out[si] = true;
                }
            }
            ChordStaves::Top => {
                if let Some(si) = vis.iter().position(|v| *v) {
                    out[si] = true;
                }
            }
            ChordStaves::Bottom => {
                if let Some(si) = vis.iter().rposition(|v| *v) {
                    out[si] = true;
                }
            }
            ChordStaves::Parts | ChordStaves::Labelled(_) => {
                for pi in (0..s.parts.len()).filter(|&pi| staves.include(&s.parts[pi])) {
                    if let Some(si) = first_shown(pi..=pi) {
                        out[si] = true;
                    }
                }
            }
            ChordStaves::Groups => {
                let groups = self.bracket_groups();
                let mut pi = 0;
                while pi < s.parts.len() {
                    let last = groups.iter().find(|g| g.0 == pi).map_or(pi, |g| g.1);
                    if let Some(si) = first_shown(pi..=last) {
                        out[si] = true;
                    }
                    pi = last + 1;
                }
            }
        }
        out
    }

    /// Engraving a part score, not a full score.
    fn part_score(&self) -> bool {
        self.st.layout.template == "parts"
    }

    fn bracket_groups(&self) -> Vec<(usize, usize)> {
        if !self.st.brackets.show {
            return vec![];
        }
        // Consecutive parts of the same bracketable family.
        let parts = &self.s.parts;
        let mut groups = vec![];
        let mut i = 0;
        while i < parts.len() {
            let fam = parts[i].family;
            let bracketable = !matches!(fam, Family::Keyboard | Family::PluckedStrings) || parts[i].staves.len() == 1 && fam == Family::PluckedStrings;
            let mut j = i;
            while self.st.brackets.by_family && j + 1 < parts.len() && parts[j + 1].family == fam && bracketable {
                j += 1;
            }
            if j > i {
                groups.push((i, j));
            }
            i = j + 1;
        }
        groups
    }

    /// Which staves are shown in a system (empty staves may be hidden).
    fn visible_staves(&self, m_first: usize, m_last: usize, sys_index: usize) -> Vec<bool> {
        let s = self.s;
        let mut vis = self.visible_staves_base(m_first, m_last, sys_index);
        // An ossia staff shows over its music, beside a shown staff of its part.
        let (from, to) = (s.measures[m_first].start, s.measures[m_last].start + s.measures[m_last].len);
        for p in &s.parts {
            let others = p.staves.clone().any(|i| vis[i] && s.staves[i].ossia.is_none());
            for si in p.staves.clone() {
                if let Some(o) = &s.staves[si].ossia {
                    vis[si] = others && o.overlaps(from, to);
                }
            }
        }
        vis
    }

    fn visible_staves_base(&self, m_first: usize, m_last: usize, sys_index: usize) -> Vec<bool> {
        let s = self.s;
        let hide = self.st.staves.hide_empty || (self.st.condense.enabled && self.st.condense.hide_empty_staves);
        let mut vis = vec![true; s.staves.len()];
        // A divided section shows its divided staves in a system that holds
        // a divisi on staves, and its own staff otherwise.
        let (from, to) = (s.measures[m_first].start, s.measures[m_last].start + s.measures[m_last].len);
        for p in s.parts.iter().filter(|p| p.staves.len() > 1 && !p.divisi.is_empty()) {
            let n = p.divided_staves(from, to);
            for si in p.staves.clone() {
                vis[si] = match s.staves[si].divisi {
                    Some(k) => k < n,
                    None => n == 0,
                };
            }
        }
        self.show_places(&mut vis, m_first, m_last);
        // Players who are on different instruments in the system are on staves
        // of their own, and otherwise on a shared one.
        for g in &s.condensed {
            let shown: Vec<usize> = g.shown(m_first, m_last).iter().map(|x| x.part).collect();
            for x in g.staves.iter().filter(|x| !shown.contains(&x.part)) {
                for si in s.parts[x.part].staves.clone() {
                    vis[si] = false;
                }
            }
        }
        // Tacet players shown for the movement's first system only.
        if sys_index > 0 {
            for p in s.parts.iter().filter(|p| p.tacet) {
                for si in p.staves.clone() {
                    vis[si] = false;
                }
            }
        }
        if !hide || (sys_index == 0 && !self.st.staves.hide_empty_first_system) || s.parts.len() < 2 {
            return vis;
        }
        let lead = vis.iter().position(|v| *v).unwrap_or(0);
        for p in s.parts.iter().filter(|p| !p.tacet) {
            let empty = s.staves[p.staves.clone()].iter().enumerate().filter(|(k, _)| vis[p.staves.start + k]).all(|(_, st)| {
                st.voices.iter().all(|v| v.events.iter().filter(|e| e.measure >= m_first && e.measure <= m_last).all(|e| e.kind != EvKind::Note))
            });
            if empty {
                for si in p.staves.clone() {
                    vis[si] = false;
                }
            }
        }
        if vis.iter().all(|v| !v) {
            vis[lead] = true;
        }
        vis
    }

    // ── positions ───────────────────────────────────────────────────────
    fn x_of(&self, plan: &SystemPlan, t: Frac, measure: usize) -> f64 {
        let ui = self.unit_of_measure[measure];
        let k = ui - plan.units.start;
        let cols = &plan.cols[k];
        let base = plan.unit_x[k];
        match cols.binary_search_by(|c| c.0.cmp(&t)) {
            Ok(i) => base + cols[i].1 * plan.scale,
            Err(i) => {
                // Interpolate between columns (for marks between notes).
                if i == 0 {
                    base + cols[0].1 * plan.scale
                } else if i >= cols.len() {
                    base + cols.last().unwrap().1 * plan.scale
                } else {
                    let (t0, x0, _) = cols[i - 1];
                    let (t1, x1, _) = cols[i];
                    let r = ((t - t0) / (t1 - t0)).f64();
                    base + (x0 + (x1 - x0) * r) * plan.scale
                }
            }
        }
    }

    /// x of an event's notehead origin (including any voice offset).
    fn ex(&self, plan: &SystemPlan, si: usize, vi: usize, ei: usize) -> f64 {
        let e = &self.s.staves[si].voices[vi].events[ei];
        self.x_of(plan, e.time, e.measure) + self.shapes[si][vi][ei].x_off + Self::moved(e).0
    }

    fn unit_end_x(&self, plan: &SystemPlan, ui: usize) -> f64 {
        let k = ui - plan.units.start;
        plan.unit_x[k] + plan.widths[k] * plan.scale
    }

    /// x of a barline of a single staff at `t` inside measure `mi`.
    fn inner_bar_x(&self, plan: &SystemPlan, t: Frac, mi: usize) -> f64 {
        let ui = self.unit_of_measure[mi];
        let extra = self.inner_bars(mi).iter().find(|x| x.0 == t).map_or(0.0, |x| x.1);
        let nl = plan.cols[ui - plan.units.start].iter().find(|c| c.0 == t).map_or(0.0, |c| c.2);
        self.x_of(plan, t, mi) - nl - extra + 0.5
    }

    /// Horizontal extent of a staff's bar within a system.
    fn bar_extent(&self, plan: &SystemPlan, b: &Bar, mi: usize) -> (f64, f64) {
        let ui = self.unit_of_measure[mi];
        let m = &self.s.measures[mi];
        let start = if b.start <= m.start { plan.unit_x[ui - plan.units.start] } else { self.inner_bar_x(plan, b.start, mi) };
        let end = if b.end() >= m.start + m.len { self.unit_end_x(plan, ui) } else { self.inner_bar_x(plan, b.end(), mi) };
        (start, end)
    }

    // ── drawing ─────────────────────────────────────────────────────────
    fn draw_system(&self, plan: &SystemPlan) -> SystemOut {
        let s = self.s;
        let first_unit = &self.units[plan.units.start];
        let last_unit = &self.units[plan.units.end - 1];
        let m_first = first_unit.first;
        let m_last = last_unit.last;
        let x0 = plan.indent;
        let x_end = self.unit_end_x(plan, plan.units.end - 1);
        let staff_count = s.staves.len();
        let vis = plan.around.vis.clone();
        // The staves without ossia staves: what barlines, brackets, names and
        // system marks go by.
        let main_vis: Vec<bool> = vis.iter().enumerate().map(|(i, v)| *v && s.staves[i].ossia.is_none()).collect();
        // Staves drawn in one place, one after the other, stack as one: the
        // first stands for them.
        let lead: Vec<usize> = (0..staff_count).map(|i| if main_vis[i] { self.row_lead(i, m_first, m_last) } else { i }).collect();
        let lead_vis: Vec<bool> = main_vis.iter().enumerate().map(|(i, v)| *v && lead[i] == i).collect();
        let top_staff = lead_vis.iter().position(|v| *v).unwrap_or(0);
        let bottom_staff = lead_vis.iter().rposition(|v| *v).unwrap_or(0);

        let symbol_staves = SymbolKind::ALL.map(|k| self.system_symbol_staves(k, &lead_vis));

        // Draw each staff into its own canvas (y relative to its middle line).
        let mut canvases: Vec<Option<Canvas>> = vec![];
        for si in 0..staff_count {
            if !vis[si] || lead[si] != si {
                canvases.push(None);
                continue;
            }
            let mut c = Canvas::new();
            // Texts that belong to no note follow the rules in effect where
            // the system starts.
            c.scope = self.scope_at(si, s.measures[m_first].start);
            if let Some(o) = &s.staves[si].ossia {
                // An ossia staff: drawn at full size in units 1/k as large, then reduced.
                let k = o.scale;
                self.draw_staff(&mut c, &plan.scaled(1.0 / k), si, m_first, m_last, x0 / k, x_end / k, false, false, [false; 3]);
                canvases.push(Some(c.scaled(k)));
                continue;
            }
            // The others in its place first, so that system marks clear them.
            for i in (si + 1..staff_count).filter(|&i| lead[i] == si) {
                self.draw_staff(&mut c, plan, i, m_first, m_last, x0, x_end, false, false, [false; 3]);
            }
            self.draw_staff(&mut c, plan, si, m_first, m_last, x0, x_end, si == top_staff, si == bottom_staff, [0, 1, 2].map(|k| symbol_staves[k][si]));
            canvases.push(Some(c));
        }

        // Dynamics lines and harp pedals between two staves, each on its own
        // canvas: they are centred once the distance between the staves is
        // known.
        let extent = techniques::Extent { m_first, m_last, x0, x_end };
        let mut between: Vec<Vec<Centred>> = (0..staff_count).map(|_| vec![]).collect();
        for si in (0..staff_count).filter(|&si| vis[si]) {
            for (vi, _) in s.staves[si].voices.iter().enumerate().filter(|(_, v)| v.dyn_line == Some(DynPlace::Between)) {
                let c = self.draw_between(plan, si, vi, extent);
                if c.boxes.is_empty() {
                    continue;
                }
                if (si + 1..staff_count).any(|i| vis[i] && lead[i] == i && s.staves[i].part == s.staves[si].part) {
                    between[lead[si]].push(Centred { canvas: c, middle: DYNAMIC_MIDDLE, dy: 0.0, gap: MARK_GAP });
                } else if let Some(own) = &mut canvases[lead[si]] {
                    // No staff to go between in this system: below its own.
                    let half = staff_half_height(&s.staves[si]) * self.staff_k(si);
                    let y = between_bounds(&c, own, half, &Canvas::new(), 0.0, MARK_GAP).0.max(half + self.st.dynamics.staff_distance);
                    own.append(c, 0.0, y);
                }
            }
        }
        // Pedals after the dynamics, from left to right: where two would meet,
        // the later one goes below.
        let mut pedals: Vec<(f64, usize, Centred)> = vec![];
        for si in (0..staff_count).filter(|&si| vis[si]) {
            for (vi, v) in s.staves[si].voices.iter().enumerate().filter(|(_, v)| !v.cue) {
                for (ei, e) in v.events.iter().enumerate().filter(|(_, e)| (m_first..=m_last).contains(&e.measure)) {
                    let Some(p) = &e.harp_pedals else { continue };
                    let Some((upper, _)) = self.pedal_gap(plan, si, e.time, p) else { continue };
                    let mut c = Canvas::new();
                    let x = self.ex(plan, si, vi, ei);
                    let mut bottom = 0.0;
                    let middle = self.draw_pedals(&mut c, (si, vi, ei), x, true, |_, r| {
                        let y = bottom + r.extent.above;
                        bottom = y + r.extent.below + 0.15;
                        y
                    });
                    if !c.boxes.is_empty() {
                        pedals.push((x, upper, Centred { canvas: c, middle: -middle, dy: p.tweak.as_ref().map_or(0.0, |t| t.dy), gap: PEDAL_GAP }));
                    }
                }
            }
        }
        pedals.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, upper, p) in pedals {
            between[upper].push(p);
        }
        // Each with its place, and how far it moves when the system is spread.
        let mut centred: Vec<(Canvas, f64, [f64; 2])> = vec![];
        // How far each staff moves down when the staves are spread, for each
        // staff space that a gap between two parts grows.
        // And how far it could move up, with all staves as close as they may be.
        let mut drop = vec![[0.0; 2]; staff_count];

        // Vertical stacking.
        let mut mids = vec![f64::NAN; staff_count];
        let half_of = |si: usize| (si..staff_count).filter(|&i| i == si || lead[i] == si).map(|i| staff_half_height(&s.staves[i]) * self.staff_k(i)).fold(0.0, f64::max);
        let mut prev: Option<usize> = None;
        for si in 0..staff_count {
            let Some(c) = &canvases[si] else { continue };
            let st = &s.staves[si];
            let k = self.staff_k(si);
            let half = half_of(si);
            let top_ext = c.min_y.min(-half).min(-2.0 * k);
            let y = match prev {
                None => -top_ext,
                Some(pi) => {
                    let ps = &s.staves[pi];
                    let pc = canvases[pi].as_ref().unwrap();
                    let pk = self.staff_k(pi);
                    let prev_bot = pc.max_y.max(half_of(pi)).max(2.0 * pk);
                    let min_gap = if st.ossia.is_some() || ps.ossia.is_some() {
                        self.st.staves.gap_within_part.min(3.0)
                    } else if ps.part == st.part {
                        self.st.staves.gap_within_part
                    } else {
                        self.st.staves.gap
                    };
                    let need = prev_bot + self.st.staves.clearance - top_ext;
                    let ph = half_of(pi);
                    let mut dist = need.max(min_gap + ph + half);
                    let lines = if ps.part == st.part { std::mem::take(&mut between[pi]) } else { vec![] };
                    let room = CentredRoom::new(&lines, pc, ph, c, half);
                    dist = dist.max(room.least);
                    let share = self.spread_share(pi, si);
                    let least = self.st.staves.least_gap.min(min_gap) + ph + half;
                    // (What is centred between two staves needs the room it has.)
                    let close = if share == 0.0 || !lines.is_empty() { 0.0 } else { dist - need.max(least) };
                    drop[si] = [drop[pi][0] + share, drop[pi][1] + close];
                    // Centred between the staves' outer lines.
                    let places = room.places(&lines, (ph + dist - half) / 2.0, dist);
                    for (l, y) in lines.into_iter().zip(places) {
                        centred.push((l.canvas, mids[pi] + y, [drop[pi][0] + share / 2.0, drop[pi][1]]));
                    }
                    mids[pi] + dist
                }
            };
            mids[si] = y;
            prev = Some(si);
        }
        for si in 0..staff_count {
            mids[si] = mids[lead[si]];
            drop[si] = drop[lead[si]];
        }
        // On a page that is filled, staves may move apart too: what they
        // carry moves with them, and the rest is drawn between them.
        let [weight, close] = prev.map_or([0.0; 2], |last| drop[last]);
        let spreads = weight > 0.0 && self.page.height_mm.is_some() && self.st.page.justify != "none" && (self.st.page.max_staff_spread > 0.0 || self.st.page.justify == "all");
        // The whole system, with its staves `by` times as far down as the
        // `k`th number of `drop` says.
        let assemble = |k: usize, by: f64| {
            let mids: Vec<f64> = mids.iter().zip(&drop).map(|(m, d)| m + d[k] * by).collect();
            let mut sys = Canvas::new();
            let staves = canvases.iter().enumerate().filter_map(|(si, c)| Some((c.as_ref()?, mids[si] - drop[si][k] * by, drop[si])));
            for (c, y, drop) in staves.chain(centred.iter().map(|(c, y, d)| (c, *y, *d))) {
                if spreads {
                    sys.append_shifted(c.clone(), y, drop[k] * by);
                } else {
                    sys.append(c.clone(), 0.0, y);
                }
            }

            // Barlines and connections.
            sys.in_color(Style::color(&self.st.barlines.color), |c| {
                self.draw_barlines(c, plan, &mids, &main_vis, x0);
                self.draw_ossia_barlines(c, plan, &mids, &vis, x0);
            });
            let t0 = s.measures[first_unit.first].start;
            let start_vis: Vec<bool> = main_vis.iter().enumerate().map(|(i, v)| *v && places::there(&s.staves[i], t0)).collect();
            self.draw_brackets(&mut sys, &mids, &start_vis, x0, t0);
            for p in &s.parts {
                // A player's staves for several instruments: each named.
                let slots = self.slots(p, Some(&start_vis));
                if !slots.is_empty() {
                    let size = self.st.text.name_size;
                    for (slot, name) in self.place_names(p, plan.first, t0, &slots) {
                        let shown: Vec<usize> = p.staves.clone().filter(|&i| start_vis[i] && s.staves[i].place.as_ref().is_some_and(|x| x.slot == slot)).collect();
                        let (Some(&a), Some(&b)) = (shown.first(), shown.last()) else { continue };
                        let lines: Vec<&str> = name.split('\n').collect();
                        let (a, b) = self.name_reach(&shown).unwrap_or((a, b));
                        let cy = (mids[a] + mids[b]) / 2.0 + size * 0.33 - (lines.len() as f64 - 1.0) * size * 0.6;
                        let fields = self.name_fields(p, plan.first, &name);
                        sys.linked((a, 0, 0), Drawn::Part, |sys| sys.in_scope(self.scope_at(a, t0), |sys| sys.with_fields(&fields, |sys| {
                            for (li, line) in lines.iter().enumerate() {
                                sys.text(x0 - self.bracket_space() - 1.0, cy + li as f64 * size * 1.2, *line, size, "end", "normal", "name");
                            }
                        })));
                    }
                    continue;
                }
                // Divided staves: each named on its own.
                if p.staves.clone().any(|i| main_vis[i] && s.staves[i].divisi.is_some()) {
                    let size = self.st.text.name_size;
                    for si in p.staves.clone().filter(|&i| main_vis[i]) {
                        let Some(name) = self.divided_name(p, plan.first, t0, s.staves[si].divisi.unwrap_or(0)) else { continue };
                        let lines: Vec<&str> = name.split('\n').collect();
                        let cy = mids[si] + size * 0.33 - (lines.len() as f64 - 1.0) * size * 0.6;
                        let fields = self.name_fields(p, plan.first, &name);
                        sys.linked((si, 0, 0), Drawn::Part, |sys| sys.in_scope(self.scope_at(si, t0), |sys| sys.with_fields(&fields, |sys| {
                            for (li, line) in lines.iter().enumerate() {
                                sys.text(x0 - self.bracket_space() - 1.0, cy + li as f64 * size * 1.2, *line, size, "end", "normal", "name");
                            }
                        })));
                    }
                    continue;
                }
                let Some(name) = self.name_of(p, plan.first, s.measures[first_unit.first].start) else { continue };
                let shown: Vec<usize> = p.staves.clone().filter(|&i| main_vis[i]).collect();
                if shown.is_empty() {
                    continue;
                }
                let size = self.st.text.name_size;
                let top = mids[shown[0]];
                let bot = mids[*shown.last().unwrap()];
                let lines: Vec<&str> = name.split('\n').collect();
                sys.scope = self.scope_at(shown[0], t0);
                let fields = self.name_fields(p, plan.first, &name);
                let (a, b) = self.name_reach(&shown).unwrap_or((shown[0], shown[0]));
                let cy = (mids[a] + mids[b]) / 2.0 + size * 0.33 - (lines.len() as f64 - 1.0) * size * 0.6;
                sys.linked((shown[0], 0, 0), Drawn::Part, |sys| sys.with_fields(&fields, |sys| {
                    for (li, line) in lines.iter().enumerate() {
                        sys.text(x0 - self.bracket_space() - 1.0, cy + li as f64 * size * 1.2, *line, size, "end", "normal", "name");
                    }
                }));
                if p.tacet && plan.first {
                    let x = x0 + (x_end - x0) / 2.0;
                    sys.text(x, (top + bot) / 2.0 + 0.7, self.st.movements.tacet_text.clone(), self.st.text.name_size, "middle", "italic", "tacet");
                }
                sys.scope = 0;
            }
            sys
        };
        let sys = assemble(0, 0.0);

        let top = sys.min_y.min(0.0) - 0.5;
        let bottom = sys.max_y + 0.5;
        let height = bottom - top;
        let width = if self.page.fit_width { sys.max_x + 0.5 } else { self.page.line_width.max(sys.max_x + 0.2) };
        let air = sys.air(x0, x_end, top, bottom);
        // Normalize so that the system's top is y = 0.
        let mut norm = Canvas::new();
        norm.append(sys, 0.0, -top);
        let mut svg = norm.to_svg(width, 0.0, height, self.o.embed_text, &self.st.text.font);
        let spread = spreads.then(|| {
            // Everything moves in proportion: a second drawing says how far.
            const BY: f64 = 100.0;
            // (How fast they close up too: that is the same the other way.)
            let far = |k: usize, high: f64| {
                let mut far = Canvas::new();
                far.append(assemble(k, BY), 0.0, -top);
                let svg = far.to_svg(width, 0.0, height + high * BY, self.o.embed_text, &self.st.text.font);
                (far, svg)
            };
            Spread::between(&mut svg, &mut norm, [(weight, Some(far(0, weight))), (close, (close > 0.0).then(|| far(1, close)))], BY)
        });
        SystemOut {
            dynamics: named_dynamics(&norm.texts, self.st.dynamics.scale),
            glyphs: symbol_glyphs(&norm.texts),
            width,
            height,
            svg,
            texts: norm.texts,
            links: norm.links,
            staves: mids.iter().map(|m| m - top).collect(),
            measures: (s.measures[m_first].number, s.measures[m_last].number),
            divider: plan.around.divider.then(|| {
                inline_glyph(match self.st.system_dividers.length.as_str() {
                    "long" => "systemDividerLong",
                    "extra-long" => "systemDividerExtraLong",
                    _ => "systemDivider",
                })
            }),
            keep_with_next: s.measures[m_last].split_end && self.o.is_part_score(),
            turn: None,
            air,
            spread: spread.flatten(),
        }
    }

    /// How much of the room that filling a page puts between two staves goes
    /// between staves `a` and `b`, one below the other, against the staves
    /// of two parts: more where the instrument family changes, less inside a
    /// part, which should stay easy to read as one (Gould, p. 488), and none
    /// between an ossia and its staff.
    fn spread_share(&self, a: usize, b: usize) -> f64 {
        let (x, y) = (&self.s.staves[a], &self.s.staves[b]);
        if x.part == y.part {
            if x.ossia.is_some() || y.ossia.is_some() { 0.0 } else { 0.5 }
        } else if self.s.parts[x.part].family != self.s.parts[y.part].family {
            1.5
        } else {
            1.0
        }
    }

    /// Whether dividers go between this score's systems (`system-dividers`).
    /// Gould (p. 521) puts them in orchestral and ensemble scores, not in
    /// chamber or choral ones, whose systems all look alike.
    fn divides_systems(&self) -> bool {
        let st = &self.st.system_dividers;
        match st.show.as_str() {
            "all" => true,
            "none" => false,
            _ => {
                let full_score = !self.o.is_part_score() && matches!(self.st.layout.template.as_str(), "" | "score");
                let mut parts: std::collections::BTreeSet<usize> = self.s.staves.iter().map(|s| s.part).collect();
                // Of the staves that take turns, count those of one system.
                for g in &self.s.condensed {
                    let shown: Vec<usize> = g.shown(0, 0).iter().map(|x| x.part).collect();
                    parts.retain(|p| shown.contains(p) || g.staves.iter().all(|x| x.part != *p));
                }
                full_score && parts.len() >= st.min_parts as usize && parts.iter().any(|&p| self.s.parts[p].family != Family::Voice)
            }
        }
    }

    /// Ranges of visible staves joined by barlines.
    fn barline_spans(&self, vis: &[bool]) -> Vec<(usize, usize)> {
        let s = self.s;
        let groups = self.bracket_groups();
        // The group a staff is in, and its set of staves within an organ.
        let key = |si: usize| -> (usize, StaffSet) {
            let pi = s.staves[si].part;
            match self.st.barlines.connect.as_str() {
                "all" => (0, StaffSet::Whole),
                "none" => (10_000 + si, StaffSet::Whole),
                "parts" => (1 + pi, self.staff_set(si)),
                _ => match groups.iter().position(|g| g.0 <= pi && pi <= g.1) {
                    Some(gi) if s.parts[pi].family != Family::Voice => (5_000 + gi, self.staff_set(si)),
                    _ => (1 + pi, self.staff_set(si)),
                },
            }
        };
        let mut spans: Vec<(usize, usize)> = vec![];
        let mut last_key = None;
        for si in (0..s.staves.len()).filter(|&i| vis[i]) {
            let k = key(si);
            match spans.last_mut() {
                Some(sp) if Some(k) == last_key => sp.1 = si,
                _ => spans.push((si, si)),
            }
            last_key = Some(k);
        }
        spans
    }

    fn staff_top(&self, mids: &[f64], i: usize) -> f64 {
        mids[i] - staff_half_height(&self.s.staves[i]).max(if self.s.staves[i].lines == 1 { 1.0 } else { 0.0 }) * self.staff_k(i)
    }
    fn staff_bot(&self, mids: &[f64], i: usize) -> f64 {
        mids[i] + staff_half_height(&self.s.staves[i]).max(if self.s.staves[i].lines == 1 { 1.0 } else { 0.0 }) * self.staff_k(i)
    }
    /// The size of staff `i` against a normal staff (an ossia staff is smaller).
    fn staff_k(&self, i: usize) -> f64 {
        self.s.staves[i].ossia.as_ref().map_or(1.0, |o| o.scale)
    }

    /// The staff an ossia staff belongs to: the nearest other shown staff of
    /// its part, below it if it is above.
    fn ossia_host(&self, si: usize, vis: &[bool]) -> Option<usize> {
        let s = self.s;
        let st = &s.staves[si];
        let o = st.ossia.as_ref()?;
        let p = &s.parts[st.part];
        let ok = |i: &usize| vis[*i] && s.staves[*i].ossia.is_none() && o.segments.iter().any(|g| places::there(&s.staves[*i], g.0));
        if o.above { (si + 1..p.staves.end).find(ok) } else { (p.staves.start..si).rev().find(ok) }
    }

    /// Where the music of an ossia segment `start..end` begins and ends on its
    /// staff in this system, if it is in it.
    fn ossia_extent(&self, plan: &SystemPlan, si: usize, start: Frac, end: Frac, x0: f64, x_end: f64) -> Option<(f64, f64)> {
        let s = self.s;
        let (m_first, m_last) = (self.units[plan.units.start].first, self.units[plan.units.end - 1].last);
        let (sys_start, sys_end) = (s.measures[m_first].start, s.measures[m_last].start + s.measures[m_last].len);
        if end <= sys_start || start >= sys_end {
            return None;
        }
        let st = &s.staves[si];
        let a = if start <= sys_start {
            x0
        } else {
            let mi = s.measure_at(start);
            let clef = st.clef_at(start);
            // The staff begins at its clef (after the barline, or before the note).
            let shows_clef = self.st.ossia.clef && st.clefs.iter().any(|c| c.0 == start);
            if shows_clef {
                self.clef_change_x(plan, si, start, mi, clef) - 0.4
            } else if s.measures[mi].start == start {
                self.barline_x_before(plan, mi) + 0.1
            } else {
                self.x_of(plan, start, mi) - 1.0
            }
        };
        let b = if end >= sys_end {
            x_end
        } else {
            let mi = s.measure_at(end);
            if s.measures[mi].start == end { self.barline_x_before(plan, mi) } else { self.x_of(plan, end, mi) - 0.8 }
        };
        Some((a, b))
    }

    /// x of the barline at the start of measure `mi` (not the first of its system).
    fn barline_x_before(&self, plan: &SystemPlan, mi: usize) -> f64 {
        let ui = self.unit_of_measure[mi];
        if self.units[ui].first == mi && ui > plan.units.start {
            self.unit_end_x(plan, ui - 1)
        } else {
            self.inner_bar_x(plan, self.s.measures[mi].start, mi)
        }
    }

    /// Ossia staves' barlines (Gould, "The ossia"): a solid line joins an
    /// ossia staff to its part's staff at the start of a system; each barline
    /// inside or at the end of an ossia goes through the ossia staff, and a
    /// dotted line joins it to the part's staff. Where an ossia starts at a
    /// barline, only the dotted line between the staves is drawn there.
    fn draw_ossia_barlines(&self, c: &mut Canvas, plan: &SystemPlan, mids: &[f64], vis: &[bool], x0: f64) {
        let s = self.s;
        let thin = self.st.barlines.thin_thickness;
        let (m_first, m_last) = (self.units[plan.units.start].first, self.units[plan.units.end - 1].last);
        let sys_start = s.measures[m_first].start;
        let style = self.st.ossia.barlines.as_str();
        for si in (0..s.staves.len()).filter(|&i| vis[i]) {
            let Some(o) = &s.staves[si].ossia else { continue };
            let Some(host) = self.ossia_host(si, vis) else { continue };
            let k = o.scale;
            // The gap between the staves, from the ossia's edge to the host's.
            let (gap_a, gap_b) = if o.above { (self.staff_bot(mids, si), self.staff_top(mids, host)) } else { (self.staff_bot(mids, host), self.staff_top(mids, si)) };
            let join = |c: &mut Canvas, x: f64| match style {
                "none" => {}
                "solid" => c.line(x - thin / 2.0, gap_a, x - thin / 2.0, gap_b, thin),
                _ => c.dashed(x - thin / 2.0, gap_a, x - thin / 2.0, gap_b, thin, 0.4, 0.3),
            };
            // System start: a solid line through both, when the ossia is there.
            if o.segments.iter().any(|g| g.0 <= sys_start && g.1 > sys_start) {
                let (a, b) = if o.above { (si, host) } else { (host, si) };
                c.line(x0, self.staff_top(mids, a), x0, self.staff_bot(mids, b), thin);
            }
            for ui in plan.units.clone() {
                let u = &self.units[ui];
                let x = self.unit_end_x(plan, ui);
                let t = s.measures[u.last].start + s.measures[u.last].len;
                let through = o.segments.iter().any(|g| g.0 < t && t <= g.1);
                let starts = o.segments.iter().any(|g| g.0 == t) && ui + 1 < plan.units.end;
                if through {
                    let kind = self.bar_end_kind_on(u.last, vis);
                    let kind = if matches!(kind, BarType::RepeatEnd | BarType::RepeatStart | BarType::RepeatBoth) { BarType::Single } else { kind };
                    self.barline(c, x, self.staff_top(mids, si), self.staff_bot(mids, si), kind, &[mids[si]], &[&s.staves[si]]);
                }
                if (through || starts) && u.last < m_last + 1 {
                    join(c, x);
                }
            }
            let _ = k;
        }
    }

    fn draw_barlines(&self, c: &mut Canvas, plan: &SystemPlan, mids: &[f64], vis: &[bool], x0: f64) {
        let s = self.s;
        let spans = self.barline_spans(vis);
        let shown: Vec<usize> = (0..s.staves.len()).filter(|&i| vis[i]).collect();
        let (Some(&first), Some(&last)) = (shown.first(), shown.last()) else { return };
        // System start line.
        let t0 = s.measures[self.units[plan.units.start].first].start;
        let at_start = self.at_barline(first, last, vis, t0, false, true);
        if at_start.len() > 1 {
            let (top, bottom) = self.reach(mids, &at_start);
            c.line(x0, top, x0, bottom, self.st.barlines.thin_thickness);
        }
        let span_mids = |idx: &[usize]| -> (Vec<f64>, Vec<&Staff>) {
            (idx.iter().map(|&i| mids[i]).collect(), idx.iter().map(|&i| &*s.staves[i]).collect())
        };
        for ui in plan.units.clone() {
            let u = &self.units[ui];
            let x = self.unit_end_x(plan, ui);
            let mut kind = self.bar_end_kind_on(u.last, vis);
            let next_repeat = u.last + 1 < s.measures.len() && s.measures[u.last + 1].repeat_start && ui + 1 < plan.units.end;
            if next_repeat {
                kind = if kind == BarType::RepeatEnd { BarType::RepeatBoth } else { BarType::RepeatStart };
            }
            let end = s.measures[u.last].start + s.measures[u.last].len;
            if s.measures[u.last].split_end && self.split_bar_mark() {
                self.draw_split_bar_mark(c, x, mids, &self.at_barline(first, last, vis, end, true, false));
            }
            for &(a, b) in &spans {
                // Through the staves that end here, and those that start.
                let idx = self.at_barline(a, b, vis, end, true, ui + 1 < plan.units.end);
                if idx.is_empty() {
                    continue;
                }
                let (top, bottom) = self.reach(mids, &idx);
                // The dots of a start repeat are on the staves that go on.
                let (ms, sts) = span_mids(&self.at_barline(a, b, vis, end, kind != BarType::RepeatStart, kind == BarType::RepeatStart));
                let from = c.mark();
                self.barline(c, x, top, bottom, kind, &ms, &sts);
                self.link_barline(c, &from, end, idx.iter().copied(), mids);
            }
        }
        // Start-repeat at the beginning of the system.
        let pf = self.prefix(plan.units.start, plan.first);
        if let Some(rx) = pf.repeat_x {
            let start = s.measures[self.units[plan.units.start].first].start;
            for &(a, b) in &spans {
                let idx = self.at_barline(a, b, vis, start, false, true);
                if idx.is_empty() {
                    continue;
                }
                let (ms, sts) = span_mids(&idx);
                let (top, bottom) = self.reach(mids, &idx);
                let from = c.mark();
                self.barline(c, x0 + rx, top, bottom, BarType::RepeatStart, &ms, &sts);
                self.link_barline(c, &from, start, idx.iter().copied(), mids);
            }
        }
        // Double barlines before key changes inside bars: through each run of
        // connected staves that change key there, left of the furthest-left signature.
        if self.st.barlines.double_before_mid_bar_key_change {
            for ui in plan.units.clone() {
                let u = &self.units[ui];
                if u.multirest.is_some() {
                    continue;
                }
                for mi in u.first..=u.last {
                    let m = &s.measures[mi];
                    let mut times: Vec<Frac> = s
                        .staves
                        .iter()
                        .filter(|st| st.tab.is_none())
                        .flat_map(|st| st.inner_keys.iter().map(|k| k.0))
                        .filter(|t| *t > m.start && *t < m.start + m.len)
                        .collect();
                    times.sort();
                    times.dedup();
                    for t in times {
                        let changes = |i: usize| vis[i] && places::there(&s.staves[i], t) && s.staves[i].tab.is_none() && s.staves[i].inner_key_at(t).is_some();
                        for &(a, b) in &spans {
                            let mut i = a;
                            while i <= b {
                                if !changes(i) {
                                    i += 1;
                                    continue;
                                }
                                // A run of staves that change key here (hidden staves skipped).
                                let mut run = vec![i];
                                let mut j = i + 1;
                                while j <= b && (!vis[j] || changes(j)) {
                                    if vis[j] {
                                        run.push(j);
                                    }
                                    j += 1;
                                }
                                let x = run
                                    .iter()
                                    .map(|&si| {
                                        let (k, old) = s.staves[si].inner_key_at(t).unwrap();
                                        self.mid_key_x(plan, si, t, mi, k, old)
                                    })
                                    .fold(f64::INFINITY, f64::min)
                                    - MID_KEY_BAR_GAP;
                                let (first, last) = (run[0], *run.last().unwrap());
                                let ms: Vec<f64> = run.iter().map(|&k| mids[k]).collect();
                                let sts: Vec<&Staff> = run.iter().map(|&k| &*s.staves[k]).collect();
                                self.barline(c, x, self.staff_top(mids, first), self.staff_bot(mids, last), BarType::Double, &ms, &sts);
                                i = j;
                            }
                        }
                    }
                }
            }
        }
        // Barlines of individual parts inside polymetric stretches, and
        // inside bars (dashed ones, and those of a cadenza).
        let joined = self.st.barlines.connect == "all";
        for ui in plan.units.clone() {
            let mi = self.units[ui].first;
            let m = &s.measures[mi];
            for p in &s.parts {
                let idx: Vec<usize> = p.staves.clone().filter(|&i| vis[i]).collect();
                let Some(&first) = idx.first() else { continue };
                let st = &s.staves[first];
                let own = st.bars.windows(2).filter(|_| !m.aligned).map(|w| (w[1].start, w[0].bar_end));
                let inside = |b: &(Frac, BarType)| b.0 > m.start && b.0 < m.start + m.len;
                for (t, kind) in own.chain(st.inner_bars.iter().copied()).filter(inside) {
                    for set in idx.chunk_by(|&i, &j| joined || self.staff_set(i) == self.staff_set(j)) {
                        let idx = self.at_barline(set[0], *set.last().unwrap(), vis, t, true, false);
                        if idx.is_empty() {
                            continue;
                        }
                        let x = self.inner_bar_x(plan, t, mi);
                        let (top, bottom) = self.reach(mids, &idx);
                        let ms: Vec<f64> = idx.iter().map(|&i| mids[i]).collect();
                        let sts: Vec<&Staff> = idx.iter().map(|&i| &*s.staves[i]).collect();
                        let from = c.mark();
                        self.barline(c, x, top, bottom, kind, &ms, &sts);
                        self.link_barline(c, &from, t, idx.iter().copied(), mids);
                    }
                }
            }
        }
    }

    /// Adjust the barline at time `t` drawn since `from`, and link it to where
    /// each of the `staves` it crosses writes it: one link per staff, over
    /// that staff.
    fn link_barline(&self, c: &mut Canvas, from: &crate::render::Mark, t: Frac, staves: impl Iterator<Item = usize>, mids: &[f64]) {
        c.adjust(from, tweak::at(&self.s.tweaks, t, Obj::Barline), None);
        let drawn = c.boxes[from.boxes()..].to_vec();
        let Some(x0) = drawn.iter().map(|b| b[0]).reduce(f64::min) else { return };
        let x1 = drawn.iter().map(|b| b[2]).fold(f64::NEG_INFINITY, f64::max);
        for si in staves {
            let (top, bot) = (self.staff_top(mids, si) - 1.0, self.staff_bot(mids, si) + 1.0);
            let at = c.boxes.len();
            c.boxes.push([x0, top, x1, bot]);
            c.link_to(at, (si, 0, 0), Drawn::Barline(t));
            c.boxes.pop();
        }
    }

    fn barline(&self, c: &mut Canvas, x: f64, y0: f64, y1: f64, kind: BarType, mids: &[f64], staves: &[&Staff]) {
        let ed = self.ed;
        let bs = &self.st.barlines;
        let thin = bs.thin_thickness;
        let thick = bs.thick_thickness;
        let sep = bs.separation;
        let dsep = bs.repeat_dot_separation;
        let dots = |c: &mut Canvas, x: f64| {
            for (i, st) in staves.iter().enumerate() {
                if let Some(t) = &st.tab {
                    c.glyph("repeatDot", x, mids[i] - t.line_spacing);
                    c.glyph("repeatDot", x, mids[i] + t.line_spacing);
                } else if st.lines >= 5 {
                    c.glyph("repeatDot", x, mids[i] - 0.5);
                    c.glyph("repeatDot", x, mids[i] + 0.5);
                }
            }
        };
        let dw = glyph("repeatDot").width();
        let tts = ed.thin_thick_barline_separation;
        match kind {
            BarType::Single => c.line(x - thin / 2.0, y0, x - thin / 2.0, y1, thin),
            BarType::Dashed => c.dashed(x, y0, x, y1, thin, ed.dashed_barline_dash_length, ed.dashed_barline_gap_length),
            BarType::Invisible => {}
            BarType::Double => {
                c.line(x - thin / 2.0, y0, x - thin / 2.0, y1, thin);
                c.line(x - thin * 1.5 - sep, y0, x - thin * 1.5 - sep, y1, thin);
            }
            BarType::Final => {
                c.rect(x - thick, y0, thick, y1 - y0);
                let tx = x - thick - tts - thin / 2.0;
                c.line(tx, y0, tx, y1, thin);
            }
            BarType::RepeatEnd => {
                c.rect(x - thick, y0, thick, y1 - y0);
                let tx = x - thick - tts - thin / 2.0;
                c.line(tx, y0, tx, y1, thin);
                dots(c, tx - thin / 2.0 - dsep - dw);
            }
            BarType::RepeatStart => {
                let x = x + 0.2;
                c.rect(x, y0, thick, y1 - y0);
                let tx = x + thick + tts + thin / 2.0;
                c.line(tx, y0, tx, y1, thin);
                dots(c, tx + thin / 2.0 + dsep);
            }
            BarType::RepeatBoth => {
                let tx1 = x - thick / 2.0 - tts - thin / 2.0;
                c.line(tx1, y0, tx1, y1, thin);
                c.rect(x - thick / 2.0, y0, thick, y1 - y0);
                let tx2 = x + thick / 2.0 + tts + thin / 2.0;
                c.line(tx2, y0, tx2, y1, thin);
                dots(c, tx1 - thin / 2.0 - dsep - dw);
                dots(c, tx2 + thin / 2.0 + dsep);
            }
        }
    }

    fn draw_brackets(&self, c: &mut Canvas, mids: &[f64], vis: &[bool], x0: f64, t0: Frac) {
        let s = self.s;
        let bw = self.st.brackets.brace_width;
        let sub_bracket = |c: &mut Canvas, shown: &[usize]| {
            let (top, bot) = self.reach(mids, shown);
            let x = x0 - self.bracket_space() + 0.35;
            let w = self.ed.sub_bracket_thickness;
            c.rect(x, top, w, bot - top);
            c.rect(x, top, 0.9, w);
            c.rect(x, bot - w, 0.9, w);
        };
        // Braces for multi-staff instruments.
        for p in &s.parts {
            let (mut braced, several) = self.place_groups(p, vis, t0);
            let shown: Vec<usize> = p.staves.clone().filter(|&i| vis[i]).collect();
            if shown.len() > 1 && p.grouping == StaffGrouping::Brace && self.slots(p, None).is_empty() {
                braced.push(shown);
            }
            for shown in braced.iter().flat_map(|b| self.braces_in(b)) {
                let top = self.staff_top(mids, shown[0]);
                let bot = self.staff_bot(mids, *shown.last().unwrap());
                let h = bot - top;
                let g = glyph("brace");
                let sy = h / 4.0;
                let sx = bw / g.width();
                c.glyph_scaled("brace", x0 - 0.3 - bw, bot, sx, sy);
            }
            // A sub-bracket joins one player's instruments.
            if !several.is_empty() {
                sub_bracket(c, &several);
            }
        }
        // Sub-brackets joining a section's divided staves, outside the bracket.
        if self.st.divisi.sub_bracket {
            for p in s.parts.iter().filter(|p| !p.divisi.is_empty()) {
                let shown: Vec<usize> = p.staves.clone().filter(|&i| vis[i] && s.staves[i].divisi.is_some()).collect();
                if shown.len() >= 2 {
                    sub_bracket(c, &shown);
                }
            }
        }
        // Brackets for instrument families.
        let t = self.st.brackets.thickness;
        for (a, b) in self.bracket_groups() {
            let shown: Vec<usize> = (s.parts[a].staves.start..s.parts[b].staves.end).filter(|&i| vis[i]).collect();
            if shown.len() < 2 {
                continue;
            }
            let top = self.staff_top(mids, shown[0]);
            let bot = self.staff_bot(mids, *shown.last().unwrap());
            let has_brace = s.parts[a..=b].iter().any(places::braced);
            let bx = x0 - 0.7 - t - if has_brace { bw + 0.4 } else { 0.0 };
            c.rect(bx, top - 0.25, t, bot - top + 0.5);
            // The tips are drawn to fit the font's own bracket.
            let sc = t / crate::glyphs::current().defaults.bracket_thickness;
            c.glyph_scaled("bracketTop", bx, top - 0.25, sc, sc);
            c.glyph_scaled("bracketBottom", bx, bot + 0.25, sc, sc);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_bar_number(&self, c: &mut Canvas, si: usize, mi: usize, x: f64, y: f64, n: i32, anchor: &'static str) {
        let bn = &self.st.bar_numbers;
        let style: &'static str = match bn.style.as_str() {
            "normal" => "normal",
            "bold" => "bold",
            "bold-italic" => "bold-italic",
            _ => "italic",
        };
        // A bar that goes on from the system before (Gould, p. 490).
        let label = if self.s.measures[mi].split_start && bn.split_bars != "plain" { format!("({n})") } else { n.to_string() };
        c.linked((si, 0, 0), Drawn::BarNumber(mi), |c| {
            c.with_fields(&[("number", FieldValue::Int(n as i64))], |c| {
                let own = tweak::at(&self.s.tweaks, self.s.measures[mi].start, Obj::BarNumber);
                c.tweaked(own, Some((x, y)), |c| c.enclosed_text(self.s.measures[mi].number_scope, x, y, label, bn.size, anchor, style, "measure-number", bn.enclosure.as_str(), 0.12, 0.35))
            })
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_bar_numbers(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, x0: f64, is_top: bool) {
        let s = self.s;
        let st = &s.staves[si];
        let half = staff_half_height(st);
        if !is_top && self.st.bar_numbers.staves != "all" {
            return;
        }
        let y = -half.max(2.0) - 1.6;
        let mode = self.st.bar_numbers.show.as_str();
        let hide_split = |mi: usize| s.measures[mi].split_start && self.st.bar_numbers.split_bars == "none"
            // A pickup after the start of the music is not counted.
            || mi > 0 && s.measures[mi].pickup;
        let interval = self.st.bar_numbers.interval.max(1) as i32;
        // Whether the settings ask for a bar's number.
        let asked = |mi: usize| match mode {
            "system" => mi == m_first && !plan.first && !hide_split(mi),
            "interval" | "all" => {
                let n = s.measures[mi].number;
                let piece_start = mi == 0 || (mi == 1 && s.measures[0].pickup);
                !piece_start && n > 0 && (mode == "all" || n % interval == 0) && !hide_split(mi)
                    // The rest of a divided bar is numbered only at a system start.
                    && (!s.measures[mi].split_start || mi == m_first)
            }
            _ => false,
        };
        for ui in plan.units.clone() {
            // Bars inside a multi-bar rest have no place of their own.
            let mi = self.units[ui].first;
            let own = tweak::at(&s.tweaks, s.measures[mi].start, Obj::BarNumber).and_then(|t| t.flag("show"));
            if !own.unwrap_or_else(|| asked(mi)) {
                continue;
            }
            let n = s.measures[mi].number;
            if mi == m_first {
                self.draw_bar_number(c, si, mi, x0, y, n, "start");
            } else {
                self.draw_bar_number(c, si, mi, plan.unit_x[ui - plan.units.start] - self.units[ui].change_width, y, n, "middle");
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_staff(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize, x0: f64, x_end: f64, is_top: bool, is_bottom: bool, system_symbols: [bool; 3]) {
        let s = self.s;
        let st = &s.staves[si];
        if st.tab.is_some() {
            self.draw_tab_staff(c, plan, si, m_first, m_last, x0, x_end, is_top, is_bottom, system_symbols);
            return;
        }
        let m0 = &s.measures[m_first];
        // Staff lines: over the system, or an ossia staff's music in it.
        let line_runs: Vec<(f64, f64)> = match &st.ossia {
            Some(o) => o.segments.iter().filter_map(|g| self.ossia_extent(plan, si, g.0, g.1, x0, x_end)).collect(),
            None => self.line_runs(plan, si, x0, x_end),
        };
        c.in_color(self.staff_color(), |c| {
            for &(a, b) in &line_runs {
                for p in staff_line_positions(st.lines) {
                    c.line(a, ypos(p), b, ypos(p), self.st.staves.line_thickness);
                }
            }
        });
        if let Some(o) = &st.ossia {
            // Its key signature after the clef where it starts at a barline.
            for g in &o.segments {
                if g.0 <= m0.start || g.0 >= s.measures[m_last].start + s.measures[m_last].len || !st.clefs_after.contains(&g.0) || !self.st.ossia.clef {
                    continue;
                }
                let key = st.key_at(g.0);
                if key.fifths() == 0 {
                    continue;
                }
                let mi = s.measure_at(g.0);
                let clef = st.clef_at(g.0);
                let kx = self.clef_change_x(plan, si, g.0, mi, clef) + clef.change_width() + 0.3;
                c.linked((si, 0, 0), Drawn::Key(g.0), |c| c.tweaked(tweak::at(&st.tweaks, g.0, Obj::Key), None, |c| self.draw_key(c, kx, key, None, clef)));
            }
        }
        // Prefix: clef, key, time (an ossia staff's only where it is there).
        let at_start = places::there(st, m0.start) && st.ossia.as_ref().is_none_or(|o| o.segments.iter().any(|g| g.0 <= m0.start && g.1 > m0.start));
        let pf = self.prefix(plan.units.start, plan.first);
        let clef = st.clef_at(m0.start);
        let ci = clef.info();
        if at_start {
            c.linked((si, 0, 0), Drawn::Clef(m0.start), |c| c.tweaked(tweak::at(&st.tweaks, m0.start, Obj::Clef), Some((x0 + pf.clef_x, ypos(ci.glyph_pos))), |c| c.glyph(ci.glyph, x0 + pf.clef_x, ypos(ci.glyph_pos))));
        }
        let key = st.key_at(m0.start);
        if key.fifths() != 0 && at_start {
            c.linked((si, 0, 0), Drawn::Key(m0.start), |c| c.tweaked(tweak::at(&st.tweaks, m0.start, Obj::Key), None, |c| self.draw_key(c, x0 + pf.key_x, key, None, clef)));
        }
        let b0 = &st.bars[st.bar_at(m0.start)];
        if at_start && (plan.first || (b0.show_time && b0.start == m0.start)) {
            let tw = self.max_time_width(m0.start);
            let w = time_sig_width(&b0.time);
            c.linked((si, 0, 0), Drawn::Time(b0.start), |c| c.tweaked(tweak::at(&st.tweaks, b0.start, Obj::Time), None, |c| self.draw_time(c, x0 + pf.time_x + (tw - w) / 2.0, &b0.time)));
        }

        // Bar numbers.
        if st.ossia.is_none() && self.row_lead(si, m_first, m_last) == si {
            self.draw_bar_numbers(c, plan, si, m_first, x0, is_top);
        }

        // Mid-system key/time changes.
        for ui in plan.units.clone().skip(1) {
            let u = &self.units[ui];
            let m = &s.measures[u.first];
            if !places::there(st, m.start) || st.ossia.as_ref().is_some_and(|o| !o.segments.iter().any(|g| g.0 < m.start && g.1 > m.start)) {
                continue;
            }
            let mut cx = plan.unit_x[ui - plan.units.start] - u.change_width + 0.5 + self.clef_after_width(m.start);
            let bi = st.bar_at(m.start);
            let b = &st.bars[bi];
            if self.shows_keys(u.first) {
                if b.start == m.start && b.key_change && !places::starts(st, m.start) {
                    cx = c.linked((si, 0, 0), Drawn::Key(m.start), |c| c.tweaked(tweak::at(&st.tweaks, m.start, Obj::Key), None, |c| self.draw_key(c, cx, st.keys[bi], Some(st.keys[bi.saturating_sub(1)]), st.clef_at(m.start))));
                    cx += 0.6;
                } else {
                    let maxk = s.staves.iter().map(|o| o.key_at(m.start).fifths().abs()).max().unwrap_or(0);
                    cx += maxk as f64 * 1.1 + 0.6;
                }
            }
            if b.show_time && b.start == m.start {
                let w = time_sig_width(&b.time);
                c.linked((si, 0, 0), Drawn::Time(b.start), |c| c.tweaked(tweak::at(&st.tweaks, b.start, Obj::Time), None, |c| self.draw_time(c, cx + (self.max_time_width(m.start) - w) / 2.0, &b.time)));
            }
        }
        // Time signatures after this staff's own barlines inside polymetric stretches.
        for ui in plan.units.clone() {
            let mi = self.units[ui].first;
            let m = &s.measures[mi];
            if m.aligned {
                continue;
            }
            for b in &st.bars {
                if b.start > m.start && b.start < m.start + m.len && b.show_time && places::there(st, b.start) {
                    let bx = self.inner_bar_x(plan, b.start, mi);
                    c.linked((si, 0, 0), Drawn::Time(b.start), |c| c.tweaked(tweak::at(&st.tweaks, b.start, Obj::Time), None, |c| self.draw_time(c, bx + 0.7, &b.time)));
                }
            }
        }
        // Clef changes.
        for (t, clef) in &st.clefs {
            if t.is_zero() {
                continue;
            }
            let mi = s.measure_at(*t);
            // A change at the start of the next system is announced at the
            // end of this one (Gould, p. 7).
            let warning = mi == m_last + 1 && *t == s.measures[mi].start && st.ossia.is_none() && !st.clefs_after.contains(t) && st.place.as_ref().is_none_or(|p| p.there_before(*t));
            if !warning && (mi < m_first || mi > m_last || *t == s.measures[m_first].start) {
                continue;
            }
            if st.ossia.is_some() && !self.st.ossia.clef {
                continue;
            }
            let info = clef.info();
            let g = clef.change_glyph();
            let gx = if warning { x_end - self.bar_end_reach(m_last) - clef.change_width() - CLEF_CHANGE_GAP } else { self.clef_change_x(plan, si, *t, mi, *clef) };
            let k = clef.change_scale();
            c.linked((si, 0, 0), Drawn::Clef(*t), |c| c.tweaked(tweak::at(&st.tweaks, *t, Obj::Clef), Some((gx, ypos(info.glyph_pos))), |c| c.glyph_scaled(g, gx, ypos(info.glyph_pos), k, k)));
        }
        self.draw_start_keys(c, plan, si, m_first, m_last);
        // Key changes inside bars: just before the notes there.
        for (t, k, old) in st.inner_keys.iter().filter(|k| places::there(st, k.0)) {
            let mi = s.measure_at(*t);
            if mi < m_first || mi > m_last || *t == s.measures[mi].start {
                continue;
            }
            let kx = self.mid_key_x(plan, si, *t, mi, *k, *old);
            c.linked((si, 0, 0), Drawn::Key(*t), |c| c.tweaked(tweak::at(&st.tweaks, *t, Obj::Key), None, |c| self.draw_key(c, kx, *k, Some(*old), st.clef_at(*t))));
        }

        // Events.
        for (vi, v) in st.voices.iter().enumerate() {
            let lines = self.beam_lines(plan, si, vi, m_first, m_last);
            for (ei, e) in v.events.iter().enumerate() {
                if e.measure < m_first || e.measure > m_last {
                    continue;
                }
                let tip = self.tip(&lines, si, vi, ei);
                self.draw_event(c, plan, si, vi, ei, e, tip);
            }
            self.draw_beams(c, plan, si, vi, &lines);
            c.in_color(Style::color(&self.st.slurs.color), |c| {
                self.draw_ties(c, plan, si, vi, m_first, m_last, x0, x_end);
                self.draw_slurs(c, plan, si, vi, m_first, m_last, x_end, &lines);
            });
            self.draw_techniques(c, plan, si, vi, techniques::Extent { m_first, m_last, x0, x_end });
            self.draw_tuplets(c, plan, si, vi, m_first, m_last, &lines);
        }
        self.draw_counts(c, plan, si, m_first, m_last);
        self.draw_fret_labels(c, plan, si, m_first, m_last, x0);
        // Expression layer: dynamics, hairpins, lyrics, chords, texts.
        self.draw_annotations(c, plan, si, m_first, m_last, x0, x_end, is_top, is_bottom, system_symbols);
        // An ossia's label where it starts, above its music, at the size of a
        // normal staff's text.
        if let Some(o) = &st.ossia {
            for g in o.segments.iter().filter(|g| !g.2.is_empty()) {
                if g.0 < s.measures[m_first].start || g.0 >= s.measures[m_last].start + s.measures[m_last].len {
                    continue;
                }
                let mi = s.measure_at(g.0);
                let x = self.x_of(plan, g.0, mi) - 0.3;
                let size = self.st.text.expression_size / o.scale;
                let t = Text::plain("ossia", c.scope, &g.2, size).styled("italic").extent();
                let y = c.top_over(x, x + t.width).min(-staff_half_height(st)) - 0.6 - t.lower(size);
                c.text(x, y, g.2.clone(), size, "start", "italic", "ossia");
            }
        }
        // A section that divides onto staves, or joins again, at this system.
        if let Some(label) = &plan.around.divisi[si] {
            let x = self.x_of(plan, s.measures[m_first].start, m_first) - 0.3;
            let size = self.st.text.label_size;
            let t = Text::plain("label", c.scope, label, size).extent();
            let y = c.top_over(x, x + t.width).min(-2.5) - 0.5 - t.lower(size);
            c.text(x, y, label.clone(), size, "start", "normal", "label");
        }
    }

    /// The label of a passage where some of a shared staff's players rest,
    /// said again in the first system after they were on staves of their own:
    /// the measure it goes in, and who plays.
    fn restated_label(&self, si: usize, m_first: usize, m_last: usize, before: Option<(Frac, Frac)>) -> Option<(usize, &str)> {
        let s = self.s;
        let pi = s.staves[si].part;
        let (g, x) = s.condensed.iter().find_map(|g| Some((g, g.staves.iter().find(|x| x.part == pi && x.players.len() > 1)?)))?;
        let (from, to) = before?;
        let last = (0..m_first).rfind(|&m| s.measures[m].start < to)?;
        if g.shown(s.measure_at(from), last).iter().any(|y| y.players == x.players) {
            return None;
        }
        (m_first..=m_last).find_map(|m| x.labels[m].as_deref().map(|l| (m, l))).filter(|l| !l.1.is_empty())
    }

    /// Gould's traditional layout of divided staves: `div.` at the start of
    /// the first system on divided staves (or where their number changes),
    /// on the top one; `unis.` (or `tutti`) at the start of the first system
    /// back on one staff.
    fn divisi_system_label(&self, si: usize, (from, to): (Frac, Frac), system_before: Option<(Frac, Frac)>) -> Option<String> {
        let s = self.s;
        let st = &s.staves[si];
        let p = &s.parts[st.part];
        if p.divisi.is_empty() || p.staves.len() < 2 {
            return None;
        }
        let now = p.divided_staves(from, to);
        let before = system_before.map_or(0, |(a, b)| p.divided_staves(a, b));
        let staves = |d: &&crate::model::DivisiPassage| d.mode == crate::ast::DivisiMode::Staves;
        match st.divisi {
            Some(0) if now > 0 && now != before => {
                let d = p.divisi.iter().filter(staves).find(|d| d.start < to && d.end > from)?;
                (!d.solo).then(|| self.st.divisi.label.clone())
            }
            None if now == 0 && before > 0 => {
                let (a, b) = system_before?;
                p.divisi.iter().filter(staves).rfind(|d| d.start < b && d.end > a).map(|d| d.unison.clone())
            }
            _ => None,
        }
    }

    /// x of a clef change of staff `si` at `t`, in measure `mi`.
    fn clef_change_x(&self, plan: &SystemPlan, si: usize, t: Frac, mi: usize, clef: crate::instruments::ClefKind) -> f64 {
        let s = self.s;
        let st = &s.staves[si];
        let ex = self.x_of(plan, t, mi);
        let first_of_unit = self.units[self.unit_of_measure[mi]].first == mi && self.unit_of_measure[mi] > plan.units.start;
        if s.measures[mi].start == t && st.clefs_after.contains(&t) && first_of_unit {
            // After the barline (a cue's clef), before any key or time change.
            plan.unit_x[self.unit_of_measure[mi] - plan.units.start] - self.units[self.unit_of_measure[mi]].change_width + 0.5
        } else if s.measures[mi].start == t {
            // Before the barline, clear of it.
            let ui = self.unit_of_measure[mi];
            let bar_x = if self.units[ui].first == mi && ui > plan.units.start {
                plan.unit_x[ui - plan.units.start] - self.units[ui].change_width - self.bar_end_reach(mi - 1)
            } else {
                ex - 1.2 + CLEF_CHANGE_GAP
            };
            bar_x - clef.change_width() - CLEF_CHANGE_GAP
        } else {
            // Left of a key change at the same time.
            let key_room = st.inner_key_at(t).map_or(0.0, |(k, old)| self.mid_key_room(k, old));
            ex - clef.change_width() - 0.8 - self.max_left_at(si, t) - key_room - places::start_key_room(st, t)
        }
    }

    /// `#count[ … ]`: the numbers of the counted bars in this system, above
    /// whatever is drawn in each bar.
    fn draw_counts(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize) {
        let st = &self.s.staves[si];
        let cs = &self.st.count;
        let top = -staff_half_height(st);
        for (vi, v) in st.voices.iter().enumerate() {
            for (ci, bc) in v.counts.iter().enumerate() {
                let every = bc.every.unwrap_or(cs.every).max(1);
                let parens = bc.parens.unwrap_or(cs.parentheses);
                let bars = st.bars.iter().filter(|b| b.start >= bc.start && b.start < bc.end);
                let mut numbers = vec![];
                for (k, b) in bars.enumerate() {
                    let n = bc.from + k as u32;
                    let mi = self.s.measure_at(b.start);
                    if n % every != 0 || mi < m_first || mi > m_last {
                        continue;
                    }
                    let (start, end) = self.bar_extent(plan, b, mi);
                    let label = if parens { format!("({n})") } else { n.to_string() };
                    let w = text_width(&label, cs.size, false);
                    let mid = (start + end) / 2.0;
                    let under = c.top_over(mid - w / 2.0, mid + w / 2.0).min(top);
                    numbers.push((n, mid - w / 2.0, mid + w / 2.0, under - cs.gap));
                    c.linked((si, vi, 0), Drawn::Count(ci), |c| {
                        c.with_fields(&[("number", FieldValue::Int(n as i64))], |c| {
                            c.tweaked(bc.tweak.as_deref(), Some((mid, under - cs.gap)), |c| c.text_in(bc.scope, mid, under - cs.gap, label, cs.size, "middle", "normal", "count"))
                        })
                    });
                }
                c.linked((si, vi, 0), Drawn::Count(ci), |c| {
                    c.tweaked(bc.tweak.as_deref(), None, |c| self.draw_count_texts(c, plan, si, bc, &numbers, every, (m_first, m_last), top))
                });
            }
        }
    }

    /// Width of the double barline before a key change inside a bar, with
    /// the gaps around it (`barlines.double-before-mid-bar-key-change`).
    fn mid_key_bar_room(&self) -> f64 {
        let bs = &self.st.barlines;
        if bs.double_before_mid_bar_key_change { 2.0 * bs.thin_thickness + bs.separation + MID_KEY_BAR_GAP + 0.8 } else { 0.0 }
    }

    /// Room a key change inside a bar takes before the notes there: its
    /// double barline, the signature and the gap after it.
    fn mid_key_room(&self, key: Key, old: Key) -> f64 {
        self.mid_key_bar_room() + key_width(key, Some(old)) + MID_KEY_GAP
    }

    /// x where a key signature inside a bar starts, on staff `si`.
    fn mid_key_x(&self, plan: &SystemPlan, si: usize, t: Frac, mi: usize, key: Key, old: Key) -> f64 {
        self.x_of(plan, t, mi) - self.max_left_at(si, t) - MID_KEY_GAP - key_width(key, Some(old))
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
            let mut pos = step as i32 + 28 - info.middle;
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
            if p.shows_cancellation(key) {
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

    fn draw_time(&self, c: &mut Canvas, x: f64, t: &TimeSig) {
        let w = time_sig_width(t);
        if let Some(sym) = t.symbol {
            if let Some(g) = time_symbol_glyph(sym) {
                c.glyph(g, x, 0.0);
            }
            return;
        }
        let num = if t.groups.is_empty() { t.num.to_string() } else { t.groups.iter().map(|g| g.to_string()).collect::<Vec<_>>().join("+") };
        let den = t.den.to_string();
        draw_digits(c, &num, x + (w - digits_width(&num)) / 2.0, -1.0, "timeSig");
        draw_digits(c, &den, x + (w - digits_width(&den)) / 2.0, 1.0, "timeSig");
    }

    #[allow(clippy::too_many_arguments)]
    /// Draw an event in its colour (`notes.color`, or set in music).
    fn draw_event(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, ei: usize, e: &Event, tip: Option<f64>) {
        if e.levers.is_some() {
            self.draw_levers(c, self.ex(plan, si, vi, ei), e, (si, vi, ei));
        }
        let from = c.boxes.len();
        c.tweaked(Self::event_tweak(e).as_ref(), None, |c| {
            c.in_color(self.note_color(e), |c| self.draw_event_in(c, plan, si, vi, ei, e, tip));
        });
        c.link(from, (si, vi, ei));
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_event_in(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, ei: usize, e: &Event, tip: Option<f64>) {
        let st = &self.s.staves[si];
        let sh = &self.shapes[si][vi][ei];
        let x = self.ex(plan, si, vi, ei);
        self.cur.set((si, vi, ei));
        match e.kind {
            _ if sh.hidden => {}
            EvKind::Skip => {
                // A damping sign where no note starts.
                if e.arts.iter().any(|a| matches!(a, Articulation::Harp(..))) {
                    let mut e = e.clone();
                    e.arts.retain(|a| matches!(a, Articulation::Harp(..)));
                    self.draw_articulations(c, x, sh.head_w, &e, sh, si, true, None);
                }
            }
            EvKind::Rest => {
                let g = rest_glyph(e.log);
                let mut pos = sh.rest_pos;
                if (2..=3).contains(&e.log) && st.lines >= 5 && !self.shapes[si][vi][ei].shared {
                    pos = pos.clamp(-4, 4);
                }
                c.glyph(g, x, ypos(pos));
                let ds = self.st.notes.dot_scale;
                let dx = x + glyph(g).width() + 0.35;
                c.tweaked(e.tweak(Obj::Dots), Some((dx, ypos(pos | 1))), |c| {
                    for d in 0..e.dots {
                        c.glyph_scaled("augmentationDot", dx + d as f64 * 0.5 * ds, ypos(pos | 1), ds, ds);
                    }
                });
                // Ledger line for whole/half rests outside the staff.
                if e.log <= 2 && !(-4..=4).contains(&pos) && st.lines >= 5 {
                    let gw = glyph(g).width();
                    c.line(x - 0.4, ypos(pos), x + gw + 0.4, ypos(pos), self.st.staves.ledger_line_thickness);
                }
                self.draw_articulations(c, x, sh.head_w.max(glyph(g).width()), e, sh, si, true, None);
            }
            EvKind::MeasureRest => {
                let ui = self.unit_of_measure[e.measure];
                let u = &self.units[ui];
                if let Some(n) = u.multirest {
                    if u.first != e.measure {
                        return; // drawn once for the whole multi-rest
                    }
                    let start = plan.unit_x[ui - plan.units.start];
                    let last = &self.s.measures[u.last];
                    let end = self.unit_end_x(plan, ui) - self.clef_before_width(last.start + last.len);
                    let (l, r) = (start + 1.5, end - 1.5);
                    if old_style_rest(&self.st.rests, n, st) {
                        let symbols = old_style_symbols(n);
                        let mut x = (l + r - old_style_width(&symbols)) / 2.0;
                        for (g, y) in symbols {
                            c.glyph(g, x, y);
                            x += glyph(g).width() + OLD_STYLE_GAP;
                        }
                    } else {
                        c.rect(l, -0.5, r - l, 1.0);
                        c.line(l, -1.0, l, 1.0, self.st.barlines.thin_thickness * 1.5);
                        c.line(r, -1.0, r, 1.0, self.st.barlines.thin_thickness * 1.5);
                    }
                    let num = n.to_string();
                    // The digits are two spaces tall and centred on their
                    // origin; the H-bar's ends reach one space from the middle.
                    let y = -staff_half_height(st).max(1.0) - self.st.rests.number_gap - 1.0;
                    draw_digits(c, &num, (l + r) / 2.0 - digits_width(&num) / 2.0, y, "timeSig");
                    return;
                }
                let b = &st.bars[e.bar];
                let (start, end) = self.bar_extent(plan, b, e.measure);
                let g = if b.len >= Frac::int(2) && !b.free { "restDoubleWhole" } else { "restWhole" };
                let gw = glyph(g).width();
                let cx = (start + end) / 2.0 - gw / 2.0;
                c.glyph(g, cx, ypos(sh.rest_pos));
                if !(-4..=4).contains(&sh.rest_pos) && st.lines >= 5 {
                    c.line(cx - 0.4, ypos(sh.rest_pos), cx + gw + 0.4, ypos(sh.rest_pos), self.st.staves.ledger_line_thickness);
                }
                self.draw_articulations(c, cx, gw, e, sh, si, true, None);
            }
            EvKind::Note => self.draw_note(c, x, e, sh, si, tip),
            EvKind::Slash => {
                let k = Self::k(e);
                c.glyph_scaled(SLASH_GLYPH, x, ypos(sh.rest_pos), k, k);
                self.draw_articulations(c, x, sh.head_w, e, sh, si, true, None);
            }
            EvKind::BarRepeat { bars, index, .. } => self.draw_bar_repeat(c, plan, si, e, bars, index),
        }
    }

    /// One bar of a bar repeat. A one-bar sign goes in the middle of its bar;
    /// a sign for more bars is drawn once, on the middle barline of the bars
    /// it stands for (in the middle bar, for an odd number), with the number
    /// of bars above it.
    #[allow(clippy::too_many_arguments)]
    fn draw_bar_repeat(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, e: &Event, bars: u32, index: u32) {
        let st = &self.s.staves[si];
        let br = &self.st.bar_repeats;
        if index != bars / 2 {
            return;
        }
        let b = &st.bars[e.bar];
        let (start, end) = self.bar_extent(plan, b, e.measure);
        // The sign has one slash per bar: the font's own signs for 1, 2 and
        // 4 bars, and for any other number the dots with that many slashes
        // between them, spaced as in the two-bar sign.
        let one = glyph("repeat1Bar");
        let step = glyph("repeat2Bars").width() - one.width();
        let width = one.width() + step * (bars as f64 - 1.0);
        // On the barline before this bar for an even number of bars,
        // otherwise in the middle of the bar.
        let mid = if bars > 1 && bars % 2 == 0 { start } else { (start + end) / 2.0 };
        let gx = mid - width / 2.0;
        match bars {
            1 => c.glyph("repeat1Bar", gx, 0.0),
            2 => c.glyph("repeat2Bars", gx, 0.0),
            4 => c.glyph("repeat4Bars", gx, 0.0),
            _ => {
                c.glyph("repeatBarUpperDot", gx, 0.0);
                for k in 0..bars {
                    c.glyph("repeatBarSlash", gx + step * k as f64, 0.0);
                }
                let low = glyph("repeatBarLowerDot");
                c.glyph(low.name, gx + width - low.width(), 0.0);
            }
        }
        // The number of bars, in the time signature's digits, which are two
        // spaces tall and centred on their origin, `number-gap` above the staff.
        if bars > 1 && br.number {
            let scale = br.number_size;
            let y = -staff_half_height(st) - br.number_gap - scale;
            let label = bars.to_string();
            let mut x = mid - digits_width_family(&label, "timeSig") * scale / 2.0;
            for ch in label.chars() {
                let dg = glyph(&format!("timeSig{ch}"));
                c.glyph_scaled(dg.name, x, y, scale, scale);
                x += dg.width() * scale;
            }
        }
    }

    fn draw_note(&self, c: &mut Canvas, x: f64, e: &Event, sh: &Shape, si: usize, tip: Option<f64>) {
        let st = &self.s.staves[si];
        let ns = &self.st.notes;
        let w = sh.head_w;
        let k = Self::k(e);
        let hs = self.hs * k;
        let top_line = staff_half_height(st) as i32 * 2;
        let ledger_t = self.st.staves.ledger_line_thickness;
        // Ledger lines, in the staff's colour.
        let before = c.set_color(self.staff_color());
        if st.lines >= 5 {
            let hi = e.heads.iter().map(|h| h.pos).max().unwrap_or(0);
            let lo = e.heads.iter().map(|h| h.pos).min().unwrap_or(0);
            let min_dx = sh.head_dx.iter().cloned().fold(0.0, f64::min);
            let max_dx = sh.head_dx.iter().cloned().fold(0.0, f64::max);
            let ext = self.st.staves.ledger_line_extension * k;
            let mut p = top_line + 2;
            while p <= hi {
                c.line(x + min_dx - ext, ypos(p), x + max_dx + w + ext, ypos(p), ledger_t);
                p += 2;
            }
            let mut p = -top_line - 2;
            while p >= lo {
                c.line(x + min_dx - ext, ypos(p), x + max_dx + w + ext, ypos(p), ledger_t);
                p -= 2;
            }
        }
        c.set_color(before);
        // Heads, accidentals, dots.
        let asc = ns.accidental_scale * k;
        let ds = ns.dot_scale * k;
        let mut dot_positions: Vec<i32> = vec![];
        let draw_dots = |c: &mut Canvas, dp: i32| {
            for d in 0..e.dots {
                c.glyph_scaled("augmentationDot", x + sh.dot_x + d as f64 * 0.5 * ds, ypos(dp), ds, ds);
            }
        };
        let dots_own = e.tweak(Obj::Dots);
        let up = sh.stem.map_or(true, |d| d == Dir::Up);
        let lower_dots = !up && sh.shared && st.tab.is_none();
        let acc_color = Style::color(&self.st.accidentals.color);
        for (i, h) in e.heads.iter().enumerate() {
            let g = self.head_glyph_of(si, e, h, up);
            let hx = x + sh.head_dx[i];
            if crate::noteheads::is_named(g) {
                // The letter is cut out of the head: hide the staff and
                // ledger lines behind it, so it reads cleanly.
                let gd = glyph(g);
                let (gw, gh) = (gd.width() * hs, (gd.bbox[3] - gd.bbox[1]) * hs);
                let cy = ypos(h.pos) - (gd.bbox[3] + gd.bbox[1]) / 2.0 * hs;
                c.erase(hx + gd.bbox[0] * hs + gw * 0.15, cy - gh * 0.35, gw * 0.7, gh * 0.7);
            }
            let gs = self.head_scale(g) * k;
            let own = h.look.tweak.as_deref();
            // A resized head stays on its stem.
            let on_stem = match sh.stem {
                Some(Dir::Up) if e.log >= 2 => 1.0,
                Some(Dir::Down) if e.log >= 2 => 0.0,
                _ => 0.5,
            };
            c.tweaked(own, Some((hx + glyph(g).width() * gs * on_stem, ypos(h.pos))), |c| {
                c.in_color(self.head_color(e, h), |c| {
                    c.glyph_scaled(g, hx, ypos(h.pos), gs, gs);
                    if own.is_some_and(|t| t.flag("parentheses") == Some(true)) {
                        let left = glyph("noteheadParenthesisLeft");
                        c.glyph_scaled(left.name, hx - 0.1 * k - left.bbox[2] * hs, ypos(h.pos), hs, hs);
                        let right = glyph("noteheadParenthesisRight");
                        c.glyph_scaled(right.name, hx + glyph(g).width() * gs + 0.1 * k - right.bbox[0] * hs, ypos(h.pos), hs, hs);
                    }
                });
            });
            let before = c.set_color(acc_color.clone().or_else(|| c.color.clone()));
            if let Some(Some(ax)) = sh.acc_dx.get(i) {
                draw_accidental(c, h, x + ax, asc);
            }
            c.set_color(before);
            if e.dots > 0 {
                // A dot on a line moves into the space above, or below in the
                // down-stem voice of two voices on a staff (Gould), so the two
                // voices' dots stay apart.
                let mut dp = if h.pos % 2 != 0 { h.pos } else if lower_dots { h.pos - 1 } else { h.pos + 1 };
                if dot_positions.contains(&dp) {
                    dp -= 2;
                }
                if !dot_positions.contains(&dp) {
                    dot_positions.push(dp);
                    if dots_own.is_none() {
                        draw_dots(c, dp);
                    }
                }
            }
        }
        if let (Some(_), Some(first)) = (dots_own, dot_positions.first()) {
            c.tweaked(dots_own, Some((x + sh.dot_x, ypos(*first))), |c| dot_positions.iter().for_each(|&dp| draw_dots(c, dp)));
        }
        // Branches of a split stem to altered unisons beside the chord.
        if let Some(dir) = sh.stem {
            if e.log >= 2 && sh.split.iter().any(|&s| s != 0) {
                let (sx, _, y1) = self.stem_geometry(si, x, e, dir);
                let k = Self::k(e);
                // Branches on both sides of the stem all leave it near its tip,
                // so they clear the chord's other heads and accidentals.
                let both = sh.split.contains(&-1);
                let join = match dir {
                    Dir::Up => {
                        let hi = e.heads.iter().map(|h| h.pos).max().unwrap_or(0);
                        (tip.unwrap_or(y1) + k).min(ypos(hi) - 2.0 * k)
                    }
                    Dir::Down => {
                        let lo = e.heads.iter().map(|h| h.pos).min().unwrap_or(0);
                        (tip.unwrap_or(y1) - k).max(ypos(lo) + 2.0 * k)
                    }
                };
                for (i, h) in e.heads.iter().enumerate() {
                    if sh.split.get(i).copied().unwrap_or(0) == 0 {
                        continue;
                    }
                    let y = ypos(h.pos);
                    let hx = x + sh.head_dx[i];
                    // To the head's corner nearest the stem's side.
                    let near = if dir == Dir::Down && sh.split[i] > 0 { hx + 0.08 } else { hx + w - 0.08 };
                    let (from, to) = match dir {
                        Dir::Up => ((sx, if both { join } else { y - 2.0 }), (near, y - 0.25)),
                        Dir::Down => ((sx, if both { join } else { y + 2.0 }), (near, y + 0.25)),
                    };
                    c.line(from.0, from.1, to.0, to.1, ns.stem_thickness);
                }
            }
        }
        // Stem and flag (beamed stems are drawn with the beam).
        if let Some(dir) = sh.stem {
            if sh.beam.is_none() && e.log >= 2 {
                let (sx, y0, y1) = self.stem_geometry(si, x, e, dir);
                c.tweaked(stem_rest(e).as_ref(), Some((sx, y0)), |c| {
                    c.line(sx, y0, sx, y1, self.stem_width(e));
                    if let Some(fg) = flag_glyph(e.log, dir == Dir::Up) {
                        let fx = sx - ns.stem_thickness / 2.0;
                        c.tweaked(e.tweak(Obj::Flag), Some((fx, y1)), |c| c.glyph_scaled(fg, fx, y1, k, k));
                    }
                });
            }
        }
        if !e.graces.is_empty() {
            self.draw_graces(c, x, e, sh, top_line);
        }
        if !e.sounding.is_empty() {
            self.draw_sounding(c, x + sh.sounding, e, top_line);
        }
        if let Some(hx) = sh.hands {
            self.draw_hands(c, x + hx, e);
        }
        self.draw_articulations(c, x, w, e, sh, si, false, tip);
    }

    /// Draw the brackets of the hands that take a chord's notes, `x` their
    /// upright: for the right hand from the lowest note up, for the left from
    /// the highest down (Gould, p. 305).
    fn draw_hands(&self, c: &mut Canvas, x: f64, e: &Event) {
        let hs = &self.st.hand;
        for hand in &e.hands {
            let Some((low, high, other)) = hand.reach(&e.heads) else { continue };
            // Off the staff line at the edge of a note in a space, and short
            // of halfway to the nearest note of the other hand.
            let pad = other.map_or(HAND_PAD, |o| HAND_PAD.min(f64::from((o - if hand.right { low } else { high }).abs()) / 4.0 - 0.1));
            let (bottom, top) = (ypos(low) + if hand.right { pad } else { 0.5 }, ypos(high) - if hand.right { 0.5 } else { pad });
            let length = (bottom - top).max(hs.bracket_length * Self::k(e));
            let (hook, end) = if hand.right { (bottom, bottom - length) } else { (top, top + length) };
            c.tweaked(tweak::rest(&hand.tweak).as_ref(), Some((x, hook)), |c| {
                let t = hs.bracket_thickness;
                c.line(x, if hand.right { hook + t / 2.0 } else { hook - t / 2.0 }, x, end, t);
                c.line(x, hook, x + hs.bracket_hook, hook, t);
            });
        }
    }

    fn draw_graces(&self, c: &mut Canvas, x: f64, e: &Event, sh: &Shape, top_line: i32) {
        // One adjustment for the whole group, or one for each of its notes.
        let first = tweak::rest(&e.graces[0].tweak);
        let whole = e.graces.iter().all(|g| g.tweak == e.graces[0].tweak);
        c.tweaked(first.as_ref().filter(|_| whole), None, |c| self.draw_graces_in(c, x, e, sh, top_line, !whole));
    }

    /// `each`: the notes are adjusted one by one.
    fn draw_graces_in(&self, c: &mut Canvas, x: f64, e: &Event, sh: &Shape, top_line: i32, each: bool) {
        let ns = &self.st.notes;
        let n = e.graces.len();
        let size_of = |g: &crate::model::GraceNote| ns.grace_scale * Self::k(e) * tweak::size(&g.tweak);
        let gl = self.grace_layout(e);
        // Left edge of the main note with its accidentals and fingerings.
        let mut main_left = sh.head_dx.iter().cloned().fold(0.0, f64::min);
        for (h, ax) in e.heads.iter().zip(&sh.acc_dx) {
            if let Some(ax) = ax {
                main_left = main_left.min(ax - acc_lead(h, ns.accidental_scale * Self::k(e)));
            }
        }
        let flw = self.finger_left_width(e);
        if flw > 0.0 {
            main_left = main_left.min(sh.finger_left - flw);
        }
        if let Some(hx) = sh.hands {
            main_left = main_left.min(hx - self.st.hand.bracket_thickness / 2.0);
        }
        let gx0 = x + main_left - gl.width;
        let acc_color = Style::color(&self.st.accidentals.color);
        let beamed = n > 1 && self.st.beams.grace_beams && e.graces.iter().all(|g| g.log >= 4);
        // Stem x and head extremes per grace.
        let mut stems = vec![];
        for ((gn, hx), acc_dx) in e.graces.iter().zip(&gl.head_x).zip(&gl.acc_dx) {
            let gx = gx0 + hx;
            let gs = size_of(gn);
            let hw = glyph("noteheadBlack").width() * self.hs * gs;
            let stem_len = ns.stem_length * gs + 0.4;
            let hg = head_glyph(3, Notehead::Normal);
            let mark = c.mark();
            let hi = gn.heads.iter().map(|h| h.pos).max().unwrap_or(0);
            let lo = gn.heads.iter().map(|h| h.pos).min().unwrap_or(0);
            if gn.prebend {
                // In parentheses, joined to the note it is bent to.
                let k = self.hs * gs;
                let left = acc_dx.iter().zip(&gn.heads).filter_map(|(a, h)| a.map(|a| a - acc_lead(h, ns.accidental_scale * gs))).fold(0.0, f64::min);
                for h in &gn.heads {
                    let y = ypos(h.pos);
                    c.glyph_scaled("noteheadParenthesisLeft", gx + left - 0.1 - glyph("noteheadParenthesisLeft").width() * k, y, k, k);
                    c.glyph_scaled("noteheadParenthesisRight", gx + hw + 0.1, y, k, k);
                }
                let up = sh.stem != Some(Dir::Up);
                let outer = |heads: &[crate::model::Head]| ypos(if up { heads.iter().map(|h| h.pos).max() } else { heads.iter().map(|h| h.pos).min() }.unwrap_or(0));
                let sign = if up { -1.0 } else { 1.0 };
                let (a, b) = ((gx + hw / 2.0, outer(&gn.heads) + sign * 0.6), (x + sh.head_w / 2.0, outer(&e.heads) + sign * 0.8));
                let m = ((a.0 + b.0) / 2.0, if up { a.1.min(b.1) - 0.7 } else { a.1.max(b.1) + 0.7 });
                let t = self.st.techniques.bend_thickness;
                c.line(a.0, a.1, m.0, m.1, t);
                c.line(m.0, m.1, b.0, b.1, t);
            }
            for (h, ax) in gn.heads.iter().zip(acc_dx) {
                c.glyph_scaled(hg, gx, ypos(h.pos), self.hs * gs, self.hs * gs);
                if let Some(ax) = ax {
                    c.in_color(acc_color.clone(), |c| draw_accidental(c, h, gx + ax, ns.accidental_scale * gs));
                }
            }
            let mut p = top_line + 2;
            while p <= hi {
                c.line(gx - GRACE_LEDGER, ypos(p), gx + hw + GRACE_LEDGER, ypos(p), self.st.staves.ledger_line_thickness);
                p += 2;
            }
            let mut p = -top_line - 2;
            while p >= lo {
                c.line(gx - GRACE_LEDGER, ypos(p), gx + hw + GRACE_LEDGER, ypos(p), self.st.staves.ledger_line_thickness);
                p -= 2;
            }
            if each {
                c.adjust(&mark, tweak::rest(&gn.tweak).as_ref(), None);
            }
            let sx = gx + hw - ns.stem_thickness * gs / 2.0;
            stems.push((sx, ypos(lo) - 0.1, ypos(hi) - stem_len, gn.log));
        }
        let st_t = ns.stem_thickness * 0.8;
        if beamed {
            let gs = size_of(&e.graces[0]);
            // One beam over all grace notes, sloped gently with the melody.
            let (xa, xb) = (stems[0].0, stems.last().unwrap().0);
            let dy = (stems.last().unwrap().2 - stems[0].2).clamp(-0.6, 0.6);
            let slope = if xb > xa { dy / (xb - xa) } else { 0.0 };
            let mut b = f64::INFINITY;
            for s in &stems {
                b = b.min(s.2 - slope * (s.0 - xa));
            }
            let th = self.st.beams.thickness * gs;
            let gap = th + self.st.beams.spacing * gs;
            for s in &stems {
                c.line(s.0, s.1, s.0, b + slope * (s.0 - xa), st_t);
            }
            let levels = e.graces.iter().map(|g| g.log.saturating_sub(3)).min().unwrap_or(1);
            for l in 0..levels {
                let off = l as f64 * gap;
                let (y1, y2) = (b + off, b + slope * (xb - xa) + off);
                c.poly(vec![(xa - st_t / 2.0, y1), (xb + st_t / 2.0, y2), (xb + st_t / 2.0, y2 + th), (xa - st_t / 2.0, y1 + th)]);
            }
            if e.graces[0].slash {
                let s0 = stems[0];
                let y = b + 0.9;
                c.line(s0.0 - 0.6, y + 0.6, s0.0 + 0.7, y - 0.4, ns.stem_thickness);
            }
        } else {
            for (s, gn) in stems.iter().zip(&e.graces).filter(|(_, g)| !g.prebend) {
                let gs = size_of(gn);
                let mark = c.mark();
                c.line(s.0, s.1, s.0, s.2, st_t);
                if let Some(fg) = flag_glyph(gn.log.max(4), true) {
                    c.glyph_scaled(fg, s.0 - ns.stem_thickness * gs / 2.0, s.2, gs, gs);
                }
                if gn.slash {
                    c.line(s.0 - 0.7, s.2 + 1.6, s.0 + 0.9, s.2 + 0.4, ns.stem_thickness);
                }
                if each {
                    c.adjust(&mark, tweak::rest(&gn.tweak).as_ref(), None);
                }
            }
        }
    }

    /// How thick an event's stem is.
    fn stem_width(&self, e: &Event) -> f64 {
        self.st.notes.stem_thickness * e.tweak(Obj::Stem).map_or(1.0, |t| t.scale.0.abs())
    }

    /// Returns (stem x, y at notehead end, y at free end) for an unbeamed stem.
    fn stem_geometry(&self, si: usize, x: f64, e: &Event, dir: Dir) -> (f64, f64, f64) {
        let t = self.st.notes.stem_thickness;
        let k = Self::k(e);
        let hg_name = e.heads.first().map_or_else(|| head_glyph(e.log, Notehead::Normal), |h| self.head_glyph_of(si, e, h, dir == Dir::Up));
        let hs = self.head_scale(hg_name) * k;
        let hg = glyph(hg_name);
        let hi = e.heads.iter().map(|h| h.pos).max().unwrap_or(0);
        let lo = e.heads.iter().map(|h| h.pos).min().unwrap_or(0);
        let own = e.tweak(Obj::Stem);
        let fixed = own.and_then(|t| t.number("length"));
        let mut len = fixed.unwrap_or(self.st.notes.stem_length * k);
        if fixed.is_none() {
            len += k * match e.log {
                6 => 0.5,
                7 => 1.0,
                l if l >= 8 => 1.5,
                _ => 0.0,
            };
        }
        len *= own.map_or(1.0, |t| t.scale.1.abs());
        // Stems far outside the staff reach its middle line.
        let reach = fixed.is_none() && own.is_none_or(|t| t.scale.1 == 1.0);
        match dir {
            Dir::Up => {
                let (ax, ay) = hg.anchor("stemUpSE").unwrap_or((hg.width(), -0.168));
                let sx = x + ax * hs - t / 2.0;
                let y0 = ypos(lo) + ay * hs;
                let mut y1 = ypos(hi) - len;
                if hi <= -7 && reach {
                    y1 = y1.min(0.0);
                }
                (sx, y0, y1)
            }
            Dir::Down => {
                let (ax, ay) = hg.anchor("stemDownNW").unwrap_or((0.0, 0.168));
                let sx = x + ax * hs + t / 2.0;
                let y0 = ypos(hi) + ay * hs;
                let mut y1 = ypos(lo) + len;
                if lo >= 7 && reach {
                    y1 = y1.max(0.0);
                }
                (sx, y0, y1)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_articulations(&self, c: &mut Canvas, x: f64, w: f64, e: &Event, sh: &Shape, si: usize, rest: bool, tip: Option<f64>) {
        c.in_color(Style::color(&self.st.articulations.color), |c| self.draw_articulations_in(c, x, w, e, sh, si, rest, tip));
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_articulations_in(&self, c: &mut Canvas, x: f64, w: f64, e: &Event, sh: &Shape, si: usize, rest: bool, tip: Option<f64>) {
        let has_fingers = !rest && e.heads.iter().any(|h| !h.fingers.is_empty());
        if e.arts.is_empty() && !has_fingers {
            return;
        }
        let st = &self.s.staves[si];
        let a_st = &self.st.articulations;
        let sc = a_st.scale * Self::k(e);
        let half = staff_half_height(st);
        let hi = e.heads.iter().map(|h| h.pos).max().unwrap_or(sh.rest_pos);
        let lo = e.heads.iter().map(|h| h.pos).min().unwrap_or(sh.rest_pos);
        let stem_up = sh.stem == Some(Dir::Up);
        let multi_voice = sh.shared;
        let stem_end = |dir: Dir| tip.unwrap_or_else(|| self.stem_geometry(si, x, e, dir).2);
        // Close articulations go on the notehead side; others above the staff.
        let close_above = if multi_voice { stem_up } else { !stem_up || rest };
        let head_half = 0.5 * self.hs;
        // Where the next close mark's edge goes, above and below the note,
        // clear of a stem on that side (several voices, `placement`).
        let mut above = Side { close: ypos(hi) - head_half - a_st.gap, far: 0.0, edge: ypos(hi) - head_half };
        let mut below = Side { close: ypos(lo) + head_half + a_st.gap, far: 0.0, edge: ypos(lo) + head_half };
        if !rest {
            match sh.stem {
                Some(Dir::Up) => above.close = above.close.min(stem_end(Dir::Up) - a_st.gap),
                Some(Dir::Down) => below.close = below.close.max(stem_end(Dir::Down) + a_st.gap),
                None => {}
            }
        }
        let pad = a_st.staff_padding;
        // Marks beyond the staff go above it, or below it for the lower of
        // several voices.
        let far_below = multi_voice && !stem_up;
        above.far = (ypos(hi) - 1.5).min(-half - pad);
        if stem_up && !rest {
            above.far = above.far.min(stem_end(Dir::Up) - 0.8);
        }
        below.far = (ypos(lo) + 1.5).max(half + pad);
        if !far_below && !rest && sh.stem == Some(Dir::Down) {
            below.far = below.far.max(stem_end(Dir::Down) + 0.8);
        }
        let cx = x + w / 2.0;
        // Where fingerings may start: beyond the noteheads, the stem end on
        // the stem side, and the close articulations.
        if !rest && e.log >= 2 {
            match sh.stem {
                Some(Dir::Up) => above.edge = above.edge.min(stem_end(Dir::Up)),
                Some(Dir::Down) => below.edge = below.edge.max(stem_end(Dir::Down)),
                None => {}
            }
        }
        // Close articulations first, then fingering, then the rest beyond
        // them: bowings nearest, ornaments next, fermatas outermost.
        let mut arts = e.arts.clone();
        arts.sort_by_key(|a| art_far_rank(*a));
        // Harp signs may go on the other side from the rest of the marks.
        let upper_staff = st.place.as_ref().map_or(st.index_in_part, |p| p.row) == 0;
        let grand = self.s.parts[st.part].staves.len() > 1;
        let harp_above = |place: SignPlace| match place {
            SignPlace::Above => true,
            SignPlace::Below => false,
            SignPlace::Between if grand => !upper_staff,
            _ => !far_below,
        };
        for pass in 0..2 {
            if pass == 1 && has_fingers {
                let (top, bottom) = self.draw_fingers(c, x, w, e, sh, multi_voice, above.edge, below.edge);
                if top.is_finite() {
                    above.far = above.far.min(top - a_st.stack_gap);
                }
                if bottom.is_finite() {
                    below.far = below.far.max(bottom + a_st.stack_gap);
                }
                self.finger_edges.borrow_mut().insert(self.cur.get(), (top, bottom));
            }
            for a in &arts {
                let close = art_is_close(*a) && !rest;
                if (pass == 0) != close {
                    continue;
                }
                let own = e.tweak(Obj::Art(*a));
                let sc = sc * own.map_or(1.0, Tweak::size);
                let left_over = own.map(Tweak::rest);
                if let Some((g, up)) = break_glyph(*a, own) {
                    let (gx, gy) = (x + w + 0.8, -half - up);
                    c.tweaked(left_over.as_ref(), Some((gx, gy)), |c| c.glyph_scaled(g, gx, gy, sc, sc));
                    continue;
                }
                if let Articulation::Harp(sign, SignPlace::Stem) = a {
                    self.draw_stem_sign(c, x, e, sh, si, sign.glyph, tip, rest, own);
                    continue;
                }
                let up = match a {
                    Articulation::Harp(_, place) => harp_above(*place),
                    _ if close => own.and_then(Tweak::above).unwrap_or(close_above),
                    _ => own.and_then(Tweak::above).unwrap_or(!far_below),
                };
                let side = if up { &mut above } else { &mut below };
                let sign = if up { -1.0 } else { 1.0 };
                let further = |a: f64, b: f64| if up { a.min(b) } else { a.max(b) };
                let Some(gn) = art_glyph(*a, up, own) else { continue };
                let g = glyph(gn);
                let (b0, b1, b2, b3) = (g.bbox[0] * sc, g.bbox[1] * sc, g.bbox[2] * sc, g.bbox[3] * sc);
                let gx = cx - (b2 - b0) / 2.0 - b0;
                let hgt = b3 - b1;
                if close {
                    // `close` is the edge nearest the note; centre the glyph beyond it.
                    let mut y = side.close + sign * hgt / 2.0;
                    // Staccato and tenuto inside the staff sit in spaces.
                    if y.abs() < half && matches!(a, Articulation::Staccato | Articulation::Tenuto | Articulation::Staccatissimo) {
                        let p = (-y * 2.0).round() as i32;
                        if p % 2 == 0 {
                            y += sign * 0.5;
                        } else {
                            y = -(p as f64) / 2.0;
                        }
                    }
                    if matches!(a, Articulation::Accent) && y.abs() < half + 0.5 {
                        y = sign * (half + 0.9);
                    }
                    let gy = y + (b1 + b3) / 2.0;
                    // It grows away from the note.
                    c.tweaked(left_over.as_ref(), Some((cx, y - sign * hgt / 2.0)), |c| c.glyph_scaled(gn, gx, gy, sc, sc));
                    let end = y + sign * hgt / 2.0;
                    side.edge = further(side.edge, end);
                    side.close = end + sign * a_st.stack_gap;
                    if up || !far_below {
                        side.far = further(side.far, side.close + sign * 0.2);
                    }
                } else {
                    let (lower, upper) = ornament_accidentals(*a, e, own);
                    // From the staff outwards.
                    let (inner, outer) = if up { (lower, upper) } else { (upper, lower) };
                    let start = side.far;
                    let mark = c.mark();
                    // An accidental of the note above or below, small. It sits
                    // closer to the sign than another sign would.
                    let small = |c: &mut Canvas, y: f64, alter: i8| {
                        let ag = acc_glyph(alter);
                        let s = 0.65 * sc;
                        let (a0, a1, a2, a3) = { let b = glyph(ag).bbox; (b[0] * s, b[1] * s, b[2] * s, b[3] * s) };
                        c.glyph_scaled(ag, cx - (a2 - a0) / 2.0 - a0, if up { y + a1 } else { y + a3 }, s, s);
                        y + sign * (a3 - a1 + a_st.stack_gap)
                    };
                    let closer = -sign * (a_st.stack_gap - 0.1);
                    if let Some(alter) = inner {
                        side.far = small(c, side.far, alter) + closer;
                    }
                    // `far` is the baseline: above → glyph bottom sits on it.
                    let gy = if up { side.far + b1.min(0.0) } else { side.far + b3 };
                    c.glyph_scaled(gn, gx, gy, sc, sc);
                    side.far += sign * (hgt + a_st.stack_gap);
                    // The upper note's accidental goes above the sign.
                    if let Some(alter) = outer {
                        side.far = small(c, side.far + closer, alter);
                    }
                    c.adjust(&mark, left_over.as_ref(), Some((cx, start)));
                }
            }
        }
    }

    /// A sign on a note's stem, halfway along the part outside the noteheads;
    /// where there is no stem, above the note or rest.
    #[allow(clippy::too_many_arguments)]
    fn draw_stem_sign(&self, c: &mut Canvas, x: f64, e: &Event, sh: &Shape, si: usize, name: &str, tip: Option<f64>, rest: bool, own: Option<&Tweak>) {
        let k = self.st.articulations.scale * Self::k(e) * own.map_or(1.0, Tweak::size);
        let hi = e.heads.iter().map(|h| h.pos).max().unwrap_or(sh.rest_pos);
        let lo = e.heads.iter().map(|h| h.pos).min().unwrap_or(sh.rest_pos);
        let (cx, cy) = match sh.stem.filter(|_| !rest && e.log >= 2) {
            Some(dir) => {
                let (sx, _, y1) = self.stem_geometry(si, x, e, dir);
                let near = if dir == Dir::Up { ypos(hi) - 0.5 * k } else { ypos(lo) + 0.5 * k };
                (sx, (near + tip.unwrap_or(y1)) / 2.0)
            }
            None => (x + sh.head_w / 2.0, ypos(hi) - 2.5 * k),
        };
        let b = glyph(name).bbox;
        c.tweaked(own.map(Tweak::rest).as_ref(), Some((cx, cy)), |c| {
            c.glyph_scaled(name, cx - k * (b[0] + b[2]) / 2.0, cy + k * (b[1] + b[3]) / 2.0, k, k);
        });
    }

    // ── beams ───────────────────────────────────────────────────────────
    /// Beam geometry for every beam group of a voice in this system.
    fn beam_lines(&self, plan: &SystemPlan, si: usize, vi: usize, m_first: usize, m_last: usize) -> Vec<Option<(BeamLine, Vec<(usize, f64, f64)>)>> {
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        let bs = &self.st.beams;
        let mut out = vec![];
        for g in &self.beams[si][vi] {
            let evs: Vec<usize> = g.events.iter().cloned().filter(|&i| v.events[i].kind == EvKind::Note).collect();
            let m = v.events[evs[0]].measure;
            let m2 = v.events[*evs.last().unwrap()].measure;
            if evs.len() < 2 || m < m_first || m2 > m_last {
                out.push(None);
                continue;
            }
            let up = g.dir == Dir::Up;
            let mut pts = vec![];
            for &i in &evs {
                let e = &v.events[i];
                let x = self.ex(plan, si, vi, i);
                let (sx, y0, _) = self.stem_geometry(si, x, e, g.dir);
                let far = if up { ypos(e.heads.iter().map(|h| h.pos).max().unwrap_or(0)) } else { ypos(e.heads.iter().map(|h| h.pos).min().unwrap_or(0)) };
                let y = Self::moved(e).1;
                pts.push((i, sx, y0 + y, far + y));
            }
            // Stems given a length of their own place the beam.
            let length = |i: usize| v.events[i].tweak(Obj::Stem).and_then(|t| Some(t.number("length")? * t.scale.1.abs()));
            let own = beam_tweak(v, &evs);
            let levels = evs.iter().map(|&i| v.events[i].log.saturating_sub(3)).max().unwrap_or(1);
            let k = Self::k(&v.events[evs[0]]);
            let (xa, xb) = (pts[0].1, pts.last().unwrap().1);
            let (fa, fb) = (pts[0].3, pts.last().unwrap().3);
            let mut slope_total = ((fb - fa) * 0.5).clamp(-bs.max_slope, bs.max_slope);
            // Flat beam if inner notes are more extreme than both ends.
            let inner_extreme = pts[1..pts.len() - 1].iter().any(|p| if up { p.3 < fa.min(fb) } else { p.3 > fa.max(fb) });
            if inner_extreme || (fa - fb).abs() < 0.01 {
                slope_total = 0.0;
            }
            let mut slope = if xb > xa { slope_total / (xb - xa) } else { 0.0 };
            if let Some(t) = own.filter(|t| t.rotate != 0.0) {
                slope = (slope.atan() + t.rotate.to_radians()).tan().clamp(-3.0, 3.0);
            }
            let min_len = k * (bs.min_stem.max(self.st.notes.stem_length - 0.25) + (bs.thickness + bs.spacing) * (levels as f64 - 1.0));
            let mut b = if up { f64::INFINITY } else { f64::NEG_INFINITY };
            let some_fixed = pts.iter().any(|p| length(p.0).is_some());
            for p in pts.iter().filter(|p| !some_fixed || length(p.0).is_some()) {
                let len = length(p.0).unwrap_or(min_len);
                let need = if up { p.3 - len } else { p.3 + len };
                let yb = need - slope * (p.1 - xa);
                b = if up { b.min(yb) } else { b.max(yb) };
            }
            // Beams far outside the staff reach the middle line.
            if !some_fixed && up && b + slope * (xb - xa) / 2.0 > 0.0 && pts.iter().all(|p| p.3 > 3.0) {
                b = b.min(0.0);
            }
            if !some_fixed && !up && b + slope * (xb - xa) / 2.0 < 0.0 && pts.iter().all(|p| p.3 < -3.0) {
                b = b.max(0.0);
            }
            b += own.map_or(0.0, |t| t.dy);
            out.push(Some((BeamLine { xa, b, slope, up, levels }, pts.iter().map(|p| (p.0, p.1, p.2)).collect())));
        }
        out
    }

    /// y of the stem tip of a beamed event (the beam's outer edge).
    fn tip(&self, lines: &[Option<(BeamLine, Vec<(usize, f64, f64)>)>], si: usize, vi: usize, ei: usize) -> Option<f64> {
        let gi = self.shapes[si][vi][ei].beam?;
        let (bl, stems) = lines.get(gi)?.as_ref()?;
        let (_, sx, _) = stems.iter().find(|s| s.0 == ei)?;
        Some(bl.y(*sx))
    }

    fn draw_beams(&self, c: &mut Canvas, _plan: &SystemPlan, si: usize, vi: usize, lines: &[Option<(BeamLine, Vec<(usize, f64, f64)>)>]) {
        let v = &self.s.staves[si].voices[vi];
        let bs = &self.st.beams;
        let stem_t = self.st.notes.stem_thickness;
        for line in lines.iter().flatten() {
            let (bl, stems) = line;
            let kz = stems.first().map_or(1.0, |s| Self::k(&v.events[s.0]));
            let own = beam_tweak(v, &stems.iter().map(|s| s.0).collect::<Vec<_>>());
            let grown = own.map_or(1.0, |t| t.scale.1.abs());
            let th = own.and_then(|t| t.number("thickness")).unwrap_or(bs.thickness * kz) * grown;
            let gap = th + bs.spacing * kz * grown;
            let dir_in = if bl.up { 1.0 } else { -1.0 };
            // Stems in their notes' colours; the beam in `beams.color`, or
            // its notes' colour when they share one.
            for &(ei, sx, y0) in stems {
                let e = &v.events[ei];
                // The stem's own adjustment, in the note's.
                let note = e.tweak(Obj::Event).map(|t| Tweak { opacity: t.opacity, hide: t.hide, ..Tweak::default() });
                c.tweaked(note.as_ref(), None, |c| {
                    c.tweaked(stem_rest(e).as_ref(), Some((sx, y0)), |c| {
                        c.in_color(self.note_color(e), |c| c.line(sx, y0, sx, bl.y(sx), self.stem_width(e)));
                    });
                });
            }
            let colors: Vec<Option<String>> = stems.iter().map(|s| self.note_color(&v.events[s.0])).collect();
            let shared = colors.first().filter(|c0| colors.iter().all(|c| c == *c0)).cloned().flatten();
            // As with the colour, a beam fades with its notes, or goes with them.
            let look = |s: &(usize, f64, f64)| v.events[s.0].tweak(Obj::Event).map_or((1.0, false), |t| (t.opacity, t.hide));
            let faded = stems.first().map(look).filter(|l| stems.iter().all(|s| look(s) == *l)).unwrap_or((1.0, false));
            let mark = c.mark();
            let before = c.set_color(Style::color(&bs.color).or(shared).or_else(|| c.color.clone()));
            let half_stem = stem_t / 2.0;
            let evs: Vec<usize> = stems.iter().map(|s| s.0).collect();
            for level in 1..=bl.levels {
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
                        let px = stems[start].1;
                        let hook = 1.1 * kz;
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
                        (stems[start].1 - half_stem, stems[end].1 + half_stem)
                    };
                    let (y1, y2) = (bl.y(x1) + off, bl.y(x2) + off);
                    c.poly(vec![(x1, y1), (x2, y2), (x2, y2 + th * dir_in), (x1, y1 + th * dir_in)]);
                    k += 1;
                }
            }
            c.set_color(before);
            // Its height and slope are those of its line, so the stems reach it.
            let rest = own.map(|t| Tweak { dy: 0.0, rotate: 0.0, ..t.unscaled() });
            c.adjust(&mark, rest.as_ref(), None);
            c.adjust(&mark, Some(&Tweak { opacity: faded.0, hide: faded.1, ..Tweak::default() }), None);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_ties(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, m_first: usize, m_last: usize, x0: f64, x_end: f64) {
        let ss = &self.st.slurs;
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        let gap = ss.tie_gap;
        for (ei, e) in v.events.iter().enumerate() {
            if e.kind != EvKind::Note {
                continue;
            }
            let multi = self.shapes[si][vi][ei].shared;
            let in_sys = e.measure >= m_first && e.measure <= m_last;
            let sh = &self.shapes[si][vi][ei];
            let n = e.heads.len();
            for (hi, h) in e.heads.iter().enumerate() {
                // Direction: away from the stem; chords split.
                let own = if h.tie { e.tie_tweak(h) } else { None };
                let own = own.as_deref();
                let up = if n > 1 { hi * 2 >= n } else if multi { sh.stem == Some(Dir::Up) } else { sh.stem != Some(Dir::Up) };
                let up = own.and_then(Tweak::above).unwrap_or(up);
                let sign = if up { -1.0 } else { 1.0 };
                // Incoming tie at the start of the system.
                if in_sys && e.measure == m_first && e.time == self.s.measures[m_first].start {
                    if let Some((prev, p)) = v.tied_from(ei, h).filter(|(prev, _)| prev.measure < m_first) {
                        // The end of the tie looks as its start does.
                        let own = prev.tie_tweak(p);
                        let own = own.as_deref();
                        let sign = own.and_then(Tweak::above).map_or(sign, |up| if up { -1.0 } else { 1.0 });
                        let x = self.ex(plan, si, vi, ei);
                        let xs = (x - 3.0).max(x0 + plan.prefix - 1.0);
                        let y = ypos(h.pos) + Self::moved(e).1 + sign * 0.55;
                        c.linked((si, vi, ei - 1), Drawn::Tie, |c| draw_curve(c, own, xs, y, x - gap, y, sign * 0.7, ss.tie_midpoint_thickness, ss.tie_endpoint_thickness));
                    }
                }
                if !h.tie || !in_sys {
                    continue;
                }
                let x = self.ex(plan, si, vi, ei) + sh.head_dx[hi];
                let next = v.events.get(ei + 1).filter(|n| n.kind == EvKind::Note && n.heads.iter().any(|nh| nh.written.diatonic() == h.written.diatonic()));
                let y = ypos(h.pos) + Self::moved(e).1 + sign * 0.55;
                let x1 = x + sh.head_w + gap;
                let x2 = match next {
                    Some(n) if n.measure <= m_last => self.ex(plan, si, vi, ei + 1) - gap,
                    Some(_) => x_end - 0.3,
                    None => x1 + 2.0,
                };
                if x2 <= x1 {
                    continue;
                }
                let h_curve = (0.25 * (x2 - x1)).clamp(0.45, 1.2);
                c.linked((si, vi, ei), Drawn::Tie, |c| draw_curve(c, own, x1, y, x2, y, sign * h_curve, ss.tie_midpoint_thickness, ss.tie_endpoint_thickness));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slurs(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, m_first: usize, m_last: usize, x_end: f64, lines: &[Option<(BeamLine, Vec<(usize, f64, f64)>)>]) {
        let ss = &self.st.slurs;
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        let clear = ss.clearance;
        for (n, &(a, b)) in v.slurs.iter().enumerate() {
            let ea = &v.events[a];
            let eb = &v.events[b];
            if eb.measure < m_first || ea.measure > m_last {
                continue;
            }
            let own = ea.tweak(Obj::Slur(v.slurs[..n].iter().filter(|s| s.0 == a).count()));
            let multi = (a..=b).any(|k| self.shapes[si][vi][k].shared);
            let sa = &self.shapes[si][vi][a];
            let sb = &self.shapes[si][vi][b];
            // Above unless all stems go up (single voice); in voices, on the stem side.
            let above = if let Some(up) = own.and_then(Tweak::above) {
                up
            } else if multi {
                sa.stem == Some(Dir::Up)
            } else {
                !(a..=b).filter(|&k| v.events[k].kind == EvKind::Note).all(|k| self.shapes[si][vi][k].stem == Some(Dir::Up))
            };
            let sign = if above { -1.0 } else { 1.0 };
            // Furthest point of a note on the slur's side (notehead or stem/beam).
            let extent = |k: usize, x: f64| -> f64 {
                let e = &v.events[k];
                let sh = &self.shapes[si][vi][k];
                let p = if above { e.heads.iter().map(|h| h.pos).max() } else { e.heads.iter().map(|h| h.pos).min() }.unwrap_or(0);
                let mut y = ypos(p) + sign * (0.5 * self.hs + clear);
                // Slurs go outside fingerings.
                if let Some(&(top, bottom)) = self.finger_edges.borrow().get(&(si, vi, k)) {
                    y = if above { y.min(top - clear) } else { y.max(bottom + clear) };
                }
                if let Some(dir) = sh.stem {
                    if (dir == Dir::Up) == above && e.log >= 2 && !e.heads.is_empty() {
                        let tipy = self.tip(lines, si, vi, k).unwrap_or_else(|| self.stem_geometry(si, x, e, dir).2);
                        let beamed = sh.beam.is_some();
                        // Beamed notes: clear the beam. Unbeamed: end near the stem tip.
                        let ty = if beamed { tipy + sign * clear } else { tipy - sign * 0.3 };
                        y = if above { y.min(ty) } else { y.max(ty) };
                    }
                }
                y + if sh.beam.is_none() { Self::moved(e).1 } else { 0.0 }
            };
            let starts_here = ea.measure >= m_first;
            let ends_here = eb.measure <= m_last;
            let (x1, y1) = if starts_here {
                let x = self.ex(plan, si, vi, a);
                (x + sa.head_w / 2.0 + 0.1, extent(a, x))
            } else {
                (plan.unit_x[0] - 0.5, sign * 3.0)
            };
            let (x2, y2) = if ends_here {
                let x = self.ex(plan, si, vi, b);
                (x + sb.head_w / 2.0 - 0.1, extent(b, x))
            } else {
                (x_end - 0.5, if starts_here { y1 } else { sign * 3.0 })
            };
            if x2 <= x1 + 0.5 {
                continue;
            }
            // Nested/overlapping slurs: lift this slur above the ones it encloses.
            let depth = v.slurs.iter().filter(|&&(c, d)| (c, d) != (a, b) && c >= a && d <= b && (d - c) < (b - a)).count() as f64;
            let (mut y1, mut y2) = (y1 + sign * ss.nested_gap * depth, y2 + sign * ss.nested_gap * depth);
            let len = x2 - x1;
            let mut h = (len * ss.height_ratio).clamp(ss.min_height, ss.max_height);
            // Clear intermediate notes, stems and beams.
            let mut lift: f64 = 0.0;
            for k in (a + 1)..b {
                let e = &v.events[k];
                if e.kind != EvKind::Note || e.measure < m_first || e.measure > m_last {
                    continue;
                }
                let x = self.ex(plan, si, vi, k);
                let xm = x + self.shapes[si][vi][k].head_w / 2.0;
                let t = ((xm - x1) / len).clamp(0.05, 0.95);
                let line_y = y1 + (y2 - y1) * t;
                let need = (extent(k, x) - line_y) * sign; // >0: obstacle beyond the chord line
                if need > 0.0 {
                    let curve_disp = 3.0 * t * (1.0 - t);
                    let hh = (need + 0.2) / curve_disp;
                    if hh <= ss.max_height * 1.6 {
                        h = h.max(hh);
                    } else {
                        // Very tall obstacle: raise the whole slur instead of arching it.
                        lift = lift.max(need - ss.max_height * curve_disp);
                        h = h.max(ss.max_height);
                    }
                }
            }
            y1 += sign * lift;
            y2 += sign * lift;
            h = (h + depth * 0.5).min(6.0);
            c.linked((si, vi, 0), Drawn::Slur(n), |c| {
                let x = techniques::Extent { m_first, m_last, x0: 0.0, x_end };
                c.tweaked(texts_follow(own).as_ref(), None, |c| self.draw_slur_texts(c, plan, (si, vi), (a, b), own, object_texts::Curve { a: (x1, y1), b: (x2, y2), h: sign * h }, x));
                draw_curve(c, own, x1, y1, x2, y2, sign * h, ss.midpoint_thickness, ss.endpoint_thickness)
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tuplets(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, m_first: usize, m_last: usize, lines: &[Option<(BeamLine, Vec<(usize, f64, f64)>)>]) {
        let ts = &self.st.tuplets;
        let st = &self.s.staves[si];
        let v = &st.voices[vi];
        for (n, t) in v.tuplets.iter().enumerate() {
            let ea = &v.events[t.first];
            let eb = &v.events[t.last];
            if ea.measure < m_first || eb.measure > m_last {
                continue;
            }
            // Stem direction of the majority decides the side.
            let ups = (t.first..=t.last).filter(|&i| self.shapes[si][vi][i].stem == Some(Dir::Up)).count();
            let notes = (t.first..=t.last).filter(|&i| v.events[i].kind == EvKind::Note).count();
            let own = t.tweak.as_deref();
            let above = own.and_then(Tweak::above).unwrap_or(ups * 2 >= notes);
            let sign = if above { -1.0 } else { 1.0 };
            // A tuplet exactly covered by one beam needs no bracket.
            let beam = self.shapes[si][vi][t.first].beam;
            let beamed = beam.is_some() && (t.first..=t.last).all(|i| self.shapes[si][vi][i].beam == beam || v.events[i].kind != EvKind::Note) && {
                let g = &self.beams[si][vi][beam.unwrap()];
                g.events.first() == Some(&t.first) && g.events.last() == Some(&t.last)
            };
            // The number belongs to the beam only on the beam's side.
            let beamed = beamed && beam.is_some_and(|b| (self.beams[si][vi][b].dir == Dir::Up) == above);
            let bracket = match own.and_then(|t| t.opt("bracket")).unwrap_or(&ts.bracket) {
                "always" => true,
                "never" => false,
                _ => !beamed,
            };
            let xa = self.ex(plan, si, vi, t.first) - 0.2;
            let xb = self.ex(plan, si, vi, t.last) + self.shapes[si][vi][t.last].head_w + 0.2;
            let mut ext: f64 = if above { -2.5 } else { 2.5 };
            for i in t.first..=t.last {
                let e = &v.events[i];
                let sh = &self.shapes[si][vi][i];
                for h in &e.heads {
                    let y = ypos(h.pos);
                    ext = if above { ext.min(y - 1.0) } else { ext.max(y + 1.0) };
                }
                if let Some(dir) = sh.stem {
                    if (dir == Dir::Up) == above {
                        let x = self.ex(plan, si, vi, i);
                        let y1 = self.tip(lines, si, vi, i).unwrap_or_else(|| self.stem_geometry(si, x, e, dir).2);
                        let extra = if beamed { 0.7 } else { 0.6 };
                        ext = if above { ext.min(y1 - extra) } else { ext.max(y1 + extra) };
                    }
                }
            }
            let label = match own.and_then(|t| t.opt("number")).unwrap_or(&ts.number) {
                "ratio" => format!("{}:{}", t.num, t.den),
                "none" => String::new(),
                _ => t.num.to_string(),
            };
            // The music font's numbers are drawn 1.5 spaces high, as text of
            // the default size is.
            let music_font = ts.number_font == "music";
            let scale = ts.size / 2.1;
            let lw = if music_font { digits_width_tuplet(&label) * scale } else { text_width(&label, ts.size, false) };
            let mut mid = (xa + xb) / 2.0;
            // Without a bracket the number belongs to the beam: centred
            // between its outer stems, and as far from it on a sloped beam as
            // on a flat one.
            let line = beam.filter(|_| beamed && !bracket).and_then(|g| lines.get(g)?.as_ref());
            if let Some((bl, stems)) = line {
                let (x0, x1) = stems.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), s| (a.min(s.1), b.max(s.1)));
                mid = (x0 + x1) / 2.0;
                let (l, r) = (bl.y((mid - lw / 2.0).max(x0)), bl.y((mid + lw / 2.0).min(x1)));
                ext = if above { (l.min(r) - 0.7).min(-2.5) } else { (l.max(r) + 0.7).max(2.5) };
            }
            let yb = ext;
            let from = c.boxes.len();
            let mark = c.mark();
            if bracket {
                let th = ts.bracket_thickness;
                let gap = if label.is_empty() { 0.0 } else { lw / 2.0 + 0.4 };
                c.line(xa, yb, mid - gap, yb, th);
                c.line(mid + gap, yb, xb, yb, th);
                c.line(xa, yb, xa, yb - sign * 0.7, th);
                c.line(xb, yb, xb, yb - sign * 0.7, th);
            }
            if !label.is_empty() {
                // Digits stand on the baseline, 1.5 spaces high at the default size.
                let ny = if bracket { yb + 0.75 * scale } else if above { yb } else { yb + 1.5 * scale };
                if music_font {
                    draw_tuplet_digits(c, &label, mid - lw / 2.0, ny, scale);
                } else {
                    c.with_fields(&tuplet_fields(t), |c| c.text_in(v.events[t.first].scope, mid, ny, label, ts.size, "middle", "italic", "tuplet"));
                }
            }
            c.adjust(&mark, own, None);
            c.link_to(from, (si, vi, 0), Drawn::Tuplet(n));
        }
    }

    // ── chord symbols ───────────────────────────────────────────────────

    /// Draw every chord symbol of the staves' chords lines once, before
    /// spacing, which needs their widths.
    fn compute_chords(&mut self) {
        let s = self.s;
        let mut map = BTreeMap::new();
        for (si, st) in s.staves.iter().enumerate() {
            for (vi, v) in st.voices.iter().enumerate() {
                if v.symbols != SymbolKind::Chords {
                    let symbols: Vec<(usize, &str)> = v.events.iter().enumerate().filter_map(|(ei, e)| Some((ei, e.chord_symbol.as_deref()?))).collect();
                    let above = v.chords.unwrap_or(false);
                    for (k, &(ei, text)) in symbols.iter().enumerate() {
                        map.insert((si, vi, ei), (self.analysis_symbol(v.symbols, text, symbols.get(k + 1).map(|n| n.1), above, v.events[ei].chord_scope), None));
                    }
                    continue;
                }
                let mut prev: Option<(Frac, &str)> = None;
                for (ei, e) in v.events.iter().enumerate() {
                    let Some(text) = &e.chord_symbol else { continue };
                    let bass_only = prev.is_some_and(|(pt, p)| self.repeated_bass(p, text, pt, e.time));
                    prev = Some((e.time, text));
                    let shown = if e.cue.is_some() { text.clone() } else { self.written_chord(si, text, e.time) };
                    map.insert((si, vi, ei), self.chord_pair(si, &shown, e.time, bass_only, self.event_chord_size(e), e.chord_scope));
                }
            }
        }
        self.chords = map;
        // The system-wide lines: the widest each symbol is on the staves that
        // show it.
        let all = vec![true; s.staves.len()];
        let staves = SymbolKind::ALL.map(|k| -> Vec<usize> { self.system_symbol_staves(k, &all).iter().enumerate().filter(|(_, v)| **v).map(|(si, _)| si).collect() });
        let mut prev: Option<(Frac, &str)> = None;
        let (mut widths, mut bass, mut analysis) = (vec![], vec![], vec![]);
        for (n, ((t, text), &kind)) in s.chords.iter().zip(&s.chord_kinds).enumerate() {
            let staves = &staves[kind as usize];
            if kind != SymbolKind::Chords {
                let next = s.chords.get(n + 1).filter(|_| s.chord_kinds.get(n + 1) == Some(&kind)).map(|c| c.1.as_str());
                let above = self.st.symbol_staves(kind, self.part_score()) == ChordStaves::Top;
                let d = self.analysis_symbol(kind, text, next, above, self.system_chord_scope(n));
                widths.push((!staves.is_empty()).then_some(d.width));
                bass.push(false);
                analysis.push(Some(d));
                continue;
            }
            let bass_only = prev.is_some_and(|(pt, p)| self.repeated_bass(p, text, pt, *t));
            prev = Some((*t, text));
            bass.push(bass_only);
            analysis.push(None);
            let width = |&si: &usize| {
                let (d, capo) = self.system_chord(si, n, bass_only);
                d.width.max(capo.map_or(0.0, |c| c.width))
            };
            widths.push((!staves.is_empty()).then(|| staves.iter().map(width).fold(0.0, f64::max)));
        }
        self.system_chord_widths = widths;
        self.system_chord_bass = bass;
        self.system_analysis = analysis;
    }

    /// A Roman numeral or a column of figures, `above` a staff or below it.
    /// `next`: the symbol after it in its line, which may hold its figures.
    fn analysis_symbol(&self, kind: SymbolKind, text: &str, next: Option<&str>, above: bool, scope: u32) -> ChordDrawn {
        let held = |row: usize| next.is_some_and(|n| crate::figured_bass::holds(n, row));
        match kind {
            SymbolKind::Figures => crate::figured_bass::render(text, &self.st.figured_bass, self.st.text.expression_size, above, &held),
            _ => fitted(crate::numerals::render(text, &self.st.numerals, self.st.text.numeral_size), self.st.text.numeral_size, scope),
        }
    }

    /// The size a symbol of `kind` is drawn at.
    fn symbol_size(&self, kind: SymbolKind) -> f64 {
        match kind {
            SymbolKind::Chords => self.st.text.chord_size,
            SymbolKind::Numerals => self.st.text.numeral_size,
            SymbolKind::Figures => crate::figured_bass::size(&self.st.figured_bass),
        }
    }

    /// Room a numeral or figures take left and right of their note.
    fn analysis_extent(&self, d: &ChordDrawn) -> (f64, f64) {
        let size = self.symbol_size(d.kind);
        let x0 = self.chord_x(0.0, self.head_w(2), d, size).2;
        ((-x0).max(0.0), x0 + d.width * size)
    }

    /// A sounding chord symbol at `t` as staff `si` writes it.
    fn written_chord(&self, si: usize, text: &str, t: Frac) -> String {
        let iv = self.s.staves[si].chord_transposition_at(t);
        if iv.is_unison() { text.to_string() } else { crate::chord_symbols::transpose(text, iv, &self.st.chords) }
    }

    /// The size of an event's chord symbol: a cue's is as small as its notes.
    fn event_chord_size(&self, e: &crate::model::Event) -> f64 {
        self.st.text.chord_size * e.cue.unwrap_or(1.0)
    }

    /// Is `cur` the chord before (`prev`, at `pt`) over a new bass, close
    /// enough to show only the bass?
    fn repeated_bass(&self, prev: &str, cur: &str, pt: Frac, t: Frac) -> bool {
        let cs = &self.st.chords;
        if cs.repeated_bass != "bass-only" || !crate::chord_symbols::same_but_bass(prev, cur) {
            return false;
        }
        // (The bar as it is written: a long one may be divided over systems.)
        let bar = self.s.staves.first().and_then(|st| st.bars.get(st.bar_at(pt)));
        let m = &self.s.measures[self.s.measure_at(pt)];
        let unit = if cs.repeated_bass_unit == "beats" { 1.0 / m.time.den.max(1) as f64 } else { bar.map_or(m.len, |b| b.len).f64() };
        t.f64() - pt.f64() <= cs.repeated_bass_within * unit + 1e-9
    }

    /// A chord symbol drawn for staff `si` at `t`, and the capo chord symbol
    /// above it when the part has a capo there. They are drawn at `drawn`
    /// staff spaces, under the rules of `scope`.
    fn chord_pair(&self, si: usize, text: &str, t: Frac, bass_only: bool, drawn: f64, scope: u32) -> (ChordDrawn, Option<ChordDrawn>) {
        use crate::chord_symbols::{transpose, Context};
        let render = |text: &str, cs, size, cx: &Context| fitted(crate::chord_symbols::render(text, cs, size, cx), drawn, scope);
        let cs = &self.st.chords;
        let size = self.st.text.chord_size;
        let st = self.s.staves.get(si);
        let cx = Context { key: st.map(|st| st.key_at(t)), bass_only, capo: false };
        let capo = st.and_then(|st| self.s.parts[st.part].frets.as_ref()).map(|fr| fr.capo_at(t)).filter(|f| *f > 0 && cs.capo_chords != "sounding");
        match capo {
            None => (render(text, cs, size, &cx), None),
            Some(f) => {
                let shape = transpose(text, crate::model::capo_interval(f).neg(), cs);
                if cs.capo_chords == "capo" {
                    (render(&shape, cs, size, &cx), None)
                } else {
                    (render(text, cs, size, &cx), Some(render(&shape, cs, size, &Context { capo: true, ..cx })))
                }
            }
        }
    }

    /// The `n`th symbol of the system-wide chords, as staff `si` shows it.
    fn system_chord(&self, si: usize, n: usize, bass_only: bool) -> (ChordDrawn, Option<ChordDrawn>) {
        let (t, text) = &self.s.chords[n];
        self.chord_pair(si, &self.written_chord(si, text, *t), *t, bass_only, self.st.text.chord_size, self.system_chord_scope(n))
    }

    fn system_chord_scope(&self, n: usize) -> u32 {
        self.s.chord_scopes.get(n).copied().unwrap_or(0)
    }

    /// Room a chord symbol of width `w` takes left and right of its note.
    fn chord_extent(&self, w: f64) -> (f64, f64) {
        let head = self.head_w(2);
        let cs = &self.st.chords;
        match cs.align.as_str() {
            "center" => (((w - head) / 2.0).max(0.0), (w + head) / 2.0),
            "right" => ((w - head).max(0.0), head),
            _ => ((-cs.offset).max(0.0), w + cs.offset),
        }
    }

    /// Room the chord symbol of an event takes left and right of its note.
    fn chord_room(&self, si: usize, vi: usize, ei: usize) -> (f64, f64) {
        match self.chords.get(&(si, vi, ei)) {
            Some((d, capo)) => self.chord_extent(d.width.max(capo.as_ref().map_or(0.0, |c| c.width)) * self.event_chord_size(&self.s.staves[si].voices[vi].events[ei])),
            None => (0.0, 0.0),
        }
    }

    /// Where a chord symbol at a note at `x` goes: the anchor's x, the
    /// anchor, and its left edge.
    fn chord_x(&self, x: f64, head: f64, d: &ChordDrawn, size: f64) -> (f64, &'static str, f64) {
        let cs = &self.st.chords;
        let w = d.width * size;
        // What stands at the note is aligned with it, and what leads to it (a
        // key, an accidental) hangs left.
        let align = match d.kind {
            SymbolKind::Chords => None,
            SymbolKind::Numerals => Some(&self.st.numerals.align),
            SymbolKind::Figures => Some(&self.st.figured_bass.align),
        };
        if let Some(align) = align {
            let core = d.root_width * size;
            let start = match align.as_str() {
                "center" => x + (head - core) / 2.0,
                "right" => x + head - core,
                _ => x,
            };
            let x0 = start - d.lead * size;
            return (x0, "start", x0);
        }
        match cs.align.as_str() {
            "center" => (x + head / 2.0, "middle", x + head / 2.0 - w / 2.0),
            "right" => (x + head, "end", x + head - w),
            _ => (x + cs.offset, "start", x + cs.offset),
        }
    }

    /// How the chord symbol that `link` is for is adjusted.
    fn chord_tweak(&self, link: &((usize, usize, usize), Drawn, u32)) -> Option<&Tweak> {
        match *link {
            (_, Drawn::SystemChord(n), _) => tweak::at(&self.s.tweaks, self.s.chords.get(n)?.0, Obj::Symbol(*self.s.chord_kinds.get(n)?)),
            ((si, vi, ei), _, _) => {
                let v = &self.s.staves[si].voices[vi];
                v.events[ei].tweak(Obj::Symbol(v.symbols))
            }
        }
    }

    /// Draw a row of chord symbols (and their capo symbols) above or below
    /// the staff edge `staff_edge`, clear of the music and of the row drawn
    /// before (`edge`, which is moved out past this row). Returns the top
    /// of the row.
    fn place_chord_row(&self, c: &mut Canvas, pieces: &[ChordPiece], staff_edge: f64, above: bool, edge: &mut Option<f64>, reach: (f64, f64)) -> f64 {
        let chords = &self.st.chords;
        let cs = self.st.symbol_row(pieces.first().map_or(SymbolKind::Chords, |p| p.3.kind));
        let sign = if above { -1.0 } else { 1.0 };
        let ideal = staff_edge + sign * cs.staff_distance;
        // The baseline of each symbol that keeps its inner edge clear.
        let fit = |c: &Canvas, x0: f64, w: f64, top: f64, bottom: f64, ideal: f64, gap: f64, edge: Option<f64>, size: f64| -> f64 {
            let x1 = x0 + w;
            if above {
                let mut lim = ideal;
                if cs.avoid_collisions {
                    lim = lim.min(c.top_over(x0, x1) - gap);
                }
                if let Some(e) = edge {
                    lim = lim.min(e - cs.line_gap);
                }
                lim + bottom.min(0.0) * size
            } else {
                let mut lim = ideal;
                if cs.avoid_collisions {
                    lim = lim.max(c.bottom_over(x0, x1) + gap);
                }
                if let Some(e) = edge {
                    lim = lim.max(e + cs.line_gap);
                }
                lim + top * size
            }
        };
        let mut ys: Vec<f64> = pieces.iter().map(|(_, _, x0, d, _, size, _)| fit(c, *x0, d.width * size, d.top, d.bottom, ideal, cs.protrusion_distance, *edge, *size)).collect();
        if cs.align_system && !ys.is_empty() {
            let y = if above { ys.iter().copied().fold(f64::INFINITY, f64::min) } else { ys.iter().copied().fold(f64::NEG_INFINITY, f64::max) };
            ys.iter_mut().for_each(|v| *v = y);
        }
        let mut outer = if above { f64::INFINITY } else { f64::NEG_INFINITY };
        let mut capos = vec![];
        for ((x, anchor, x0, d, capo, size, link), y) in pieces.iter().zip(&ys) {
            let size = *size;
            let own = self.chord_tweak(link);
            c.linked(link.0, link.1, |c| c.in_scope(link.2, |c| c.tweaked(own, Some((*x, *y)), |c| c.chord_symbol(*x, *y, anchor, d, size))));
            let grown = size * own.map_or(1.0, Tweak::size);
            let (t, b) = (y - d.top * grown, y - d.bottom * grown);
            outer = if above { outer.min(t) } else { outer.max(b) };
            if let Some(k) = capo {
                let w = k.width * size;
                let (kx, ka, kx0) = if chords.capo_align == "left" { (*x0, "start", *x0) } else {
                    let mid = x0 + d.width * size / 2.0;
                    (mid, "middle", mid - w / 2.0)
                };
                capos.push((kx, ka, kx0, k.clone(), if above { t } else { b }, size, *link));
            }
        }
        if !capos.is_empty() {
            let mut kys: Vec<f64> = capos.iter().map(|(_, _, _, k, inner, size, _)| if above { inner - chords.capo_distance + k.bottom.min(0.0) * size } else { inner + chords.capo_distance + k.top * size }).collect();
            if cs.align_system {
                let y = if above { kys.iter().copied().fold(f64::INFINITY, f64::min) } else { kys.iter().copied().fold(f64::NEG_INFINITY, f64::max) };
                kys.iter_mut().for_each(|v| *v = y);
            }
            for ((x, anchor, _, k, _, size, link), y) in capos.iter().zip(&kys) {
                let size = *size;
                c.linked(link.0, link.1, |c| c.in_scope(link.2, |c| c.tweaked(self.chord_tweak(link), Some((*x, *y)), |c| c.chord_symbol(*x, *y, anchor, k, size))));
                outer = if above { outer.min(y - k.top * size) } else { outer.max(y - k.bottom * size) };
            }
        }
        self.draw_holds(c, pieces, &ys, reach);
        if outer.is_finite() {
            *edge = Some(outer);
        }
        if above { outer.min(staff_edge) } else { outer.max(staff_edge) }
    }

    /// The lines that hold figures over the next notes (`<6 4>4 <- 3>`), in a
    /// row of figured bass drawn at `ys`. Each reaches from its figure to the
    /// end of the last note it is held for. Where the system breaks in
    /// between, it goes on to the end of the system and starts again in the
    /// next. `reach`: the first note and the end of the system.
    fn draw_holds(&self, c: &mut Canvas, pieces: &[ChordPiece], ys: &[f64], reach: (f64, f64)) {
        let fb = &self.st.figured_bass;
        let rows = pieces.iter().map(|p| p.3.rows.len()).max().unwrap_or(0);
        for r in 0..rows {
            // Where the line of the figure in force starts, and is drawn from.
            let mut from: Option<(f64, usize)> = None;
            for (i, ((_, _, x0, d, _, size, link), y)) in pieces.iter().zip(ys).enumerate() {
                let Some(row) = d.rows.get(r) else {
                    from = None;
                    continue;
                };
                let right = x0 + row.right * size + fb.line_padding;
                if !row.hold {
                    from = (!row.glyphs.is_empty()).then_some((right, i));
                } else if from.is_none() && i == 0 {
                    from = Some((reach.0, i));
                }
                let last = pieces.len() == i + 1;
                let to = match (row.hold, row.held) {
                    // Held on after the system's last column.
                    (_, true) if last => reach.1,
                    (true, false) => x0 + (d.lead + d.root_width) * size,
                    _ => continue,
                };
                let Some((x, start)) = from.take() else { continue };
                if to <= x {
                    continue;
                }
                let line = y - (row.y + crate::figured_bass::HEIGHT / 2.0) * size;
                let (link, own) = (if start == i { *link } else { pieces[start].6 }, self.chord_tweak(&pieces[start].6));
                c.linked(link.0, link.1, |c| c.in_scope(link.2, |c| c.tweaked(own, Some((x, line)), |c| c.line(x, line, to, line, fb.line_thickness))));
            }
        }
    }

    /// The dynamics and hairpins of voice `vi` of staff `si`, on a line at
    /// `above_y` or `below_y` (from the staff's middle line). Returns whether
    /// any of them went below, and how far down the texts outside hairpins reach.
    #[allow(clippy::too_many_arguments)]
    fn draw_dynamics(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, vi: usize, ex: techniques::Extent, (above_y, below_y): (f64, f64), staff_below: bool) -> (bool, f64) {
        let techniques::Extent { m_first, m_last, x0, x_end } = ex;
        let in_sys = |m: usize| m >= m_first && m <= m_last;
        let sty = self.st;
        let dy = &sty.dynamics;
        let dsc = dy.scale;
        let v = &self.s.staves[si].voices[vi];
        let line_below = dyn_line_below(v, staff_below);
        let below = |e: &Event| e.dyn_above.map_or(line_below, |above| !above);
        // The dynamics a hairpin meets at `e`: its own, or those of another
        // voice on the same line (condensing prints a shared one once).
        let row = |v: &crate::model::Voice, e: &Event| (v.dyn_line == Some(DynPlace::Between), e.dyn_above.map_or(dyn_line_below(v, staff_below), |above| !above));
        // How far they reach either side of the middle of the notehead at `x`.
        let dynamics_at = |e: &'_ Event, x: f64| -> Option<(f64, f64)> {
            let others = || self.s.staves[si].voices.iter().flat_map(|o| o.events.iter().map(move |x| (o, x)));
            let own = Some(e).filter(|e| !e.dynamics.is_empty());
            own.or_else(|| others().find(|(o, x)| x.time == e.time && !x.dynamics.is_empty() && row(o, x) == row(v, e)).map(|(_, x)| x)).map(|o| {
                let all: Vec<&String> = o.dynamics.iter().collect();
                let r = self.dynamic_row(o, &all, dsc, x, x_end);
                // (The space between several dynamics is not counted.)
                let core = (r.rooms.iter().sum::<f64>() - r.before - r.after) / 2.0;
                (core + r.before + r.shift, core + r.after - r.shift)
            })
        };
        let mut any_below = false;
        // Right edge of the previous dynamic, above and below: dense dynamics
        // never touch.
        let mut dyn_right = [f64::NEG_INFINITY; 2];
        // How far that moved the dynamics of an event to the right.
        let mut pushed = vec![0.0f64; v.events.len()];
        for (ei, e) in v.events.iter().enumerate() {
            if !in_sys(e.measure) || e.dynamics.is_empty() {
                continue;
            }
            let x = self.ex(plan, si, vi, ei);
            let w = self.shapes[si][vi][ei].head_w;
            let dsc = dsc * Self::k(e);
            let own = |d: &str| dynamic_tweak(e, d);
            for on_side in [true, false] {
                let here: Vec<(usize, &String)> = e.dynamics.iter().enumerate().filter(|(_, d)| own(d).and_then(Tweak::above).map_or(below(e), |up| !up) == on_side).collect();
                if here.is_empty() {
                    continue;
                }
                let dyn_y = if on_side { below_y } else { above_y };
                let names: Vec<&String> = here.iter().map(|(_, d)| *d).collect();
                let placed = self.dynamic_row(e, &names, dsc, x + w / 2.0, x_end);
                let total: f64 = placed.rooms.iter().sum::<f64>() + 0.4 * (placed.rooms.len() - 1) as f64;
                let right = &mut dyn_right[on_side as usize];
                // The dynamics are centred on the notehead, and the texts either
                // side go round them (Gould, p. 107).
                let mut dx = (x + w / 2.0 - (total - placed.before - placed.after) / 2.0 - placed.before - placed.shift).max(*right + 0.5);
                pushed[ei] = dx - (x + w / 2.0 - (total - placed.before - placed.after) / 2.0 - placed.before - placed.shift);
                *right = dx + total;
                c.in_color(Style::color(&dy.color), |c| {
                    for (n, d) in here {
                        let own = own(d);
                        let size = dsc * own.map_or(1.0, Tweak::size);
                        let (before, after) = self.dynamic_texts_room(e, d, dsc);
                        let room = dynamic_room(e, d) * dsc;
                        let left = dx;
                        dx += before;
                        // It grows from its middle.
                        let anchor = (dx + room / 2.0, dyn_y - DYNAMIC_MIDDLE);
                        let parens = own.is_some_and(|t| t.flag("parentheses") == Some(true));
                        let inset = if parens { DYNAMIC_PAREN * size } else { 0.0 };
                        let base = anchor.1 + DYNAMIC_MIDDLE * size / dsc;
                        c.linked((si, vi, ei), Drawn::Dynamic(n), |c| {
                            c.tweaked(own.map(Tweak::rest).as_ref(), Some(anchor), |c| {
                                draw_dynamic(c, d, dx + inset, base, size);
                                if parens {
                                    lines::parenthesis(c, dx + 0.3 * size, anchor.1, 2.4 * size, true);
                                    lines::parenthesis(c, dx + room - 0.3 * size, anchor.1, 2.4 * size, false);
                                }
                                if let Some(t) = own.map(|t| &t.texts) {
                                    let ts = self.dynamic_text_size(own, dsc);
                                    for (t, x, anchor) in [(&t.before, left, "start"), (&t.after, dx + room + after, "end")] {
                                        if let Some(t) = t {
                                            c.markup_in(e.scope, x, base, &t.text, t.markup, ts, anchor, "normal", "dynamics", "");
                                        }
                                    }
                                }
                            })
                        });
                        dx += room + after + 0.4;
                    }
                });
                any_below |= on_side;
            }
        }
        // Hairpins, each in its lane.
        let lanes = &self.whole[si][vi].hairpin_lanes;
        let gap = dy.hairpin_gap;
        let mut outside: Vec<lines::OutsideTexts> = vec![];
        for (hi, h) in v.hairpins.iter().enumerate() {
            let lane = lanes[hi] as f64;
            let ea = &v.events[h.start];
            let eb = &v.events[h.end];
            if eb.measure < m_first || ea.measure > m_last {
                continue;
            }
            let own = h.tweak.as_deref();
            let dyn_below = own.and_then(Tweak::above).map_or(below(ea), |up| !up);
            let dyn_y = if dyn_below { below_y } else { above_y };
            let middle = |ei: usize| self.ex(plan, si, vi, ei) + self.shapes[si][vi][ei].head_w / 2.0;
            let starts = in_sys(ea.measure);
            let ends = in_sys(eb.measure);
            // Does another hairpin in the same lane meet this one at its ends?
            let meets_end = v.hairpins.iter().enumerate().any(|(k, o)| k != hi && lanes[k] == lanes[hi] && o.start == h.end);
            let meets_start = v.hairpins.iter().enumerate().any(|(k, o)| k != hi && lanes[k] == lanes[hi] && o.end == h.start);
            let xa = if starts {
                let x = self.ex(plan, si, vi, h.start);
                let w = self.shapes[si][vi][h.start].head_w;
                if let Some((_, right)) = dynamics_at(ea, middle(h.start)) {
                    x + w / 2.0 + right + pushed[h.start] + gap * 0.6
                } else if meets_start {
                    x + w / 2.0 + gap / 2.0
                } else {
                    x
                }
            } else {
                x0 + plan.prefix
            };
            let xb = if ends {
                let x = self.ex(plan, si, vi, h.end);
                let w = self.shapes[si][vi][h.end].head_w;
                if let Some((left, _)) = dynamics_at(eb, middle(h.end)) {
                    x + w / 2.0 - left - gap * 0.6
                } else if meets_end {
                    x + w / 2.0 - gap / 2.0
                } else {
                    x + w + 0.3
                }
            } else {
                x_end - 0.5
            };
            // Between two staves barlines go through the line: a hairpin may
            // cross one, but not finish on it (Gould, p. 105).
            let bar_x = (v.dyn_line == Some(DynPlace::Between) && ends && eb.measure > m_first && self.s.measures[eb.measure].start == eb.time).then(|| self.barline_x_before(plan, eb.measure));
            let xb = bar_x.filter(|x| (xb - x).abs() < 1.2).map_or(xb, |x| x - 0.4);
            let yc = dyn_y - DYNAMIC_MIDDLE + lane * if dyn_below { dy.hairpin_lane_gap } else { -dy.hairpin_lane_gap };
            let text_form = lines::cresc_in_text(h, &sty.cresc);
            if text_form {
                // *cresc. - - -*: words and a line, which may be short.
                let span = lines::CrescPlace { si, vi, hi, xa, xb, yc, starts, ends, x_end, m_first, m_last };
                c.tweaked(own, None, |c| self.draw_cresc_text(c, plan, h, &span));
                any_below |= dyn_below;
                continue;
            }
            // Its texts: before and after it on its line where there is room,
            // those along it outside it, as "to place text inside a hairpin
            // obscures the text" (Gould, p. 106), or in gaps in it.
            let texts = lines::HairpinTexts::of(h, &sty.cresc);
            let (mut beside, mut cuts, mut out) = (vec![], vec![], vec![]);
            let (whole_a, whole_b) = (xa, xb.max(xa));
            let (mut xa, mut xb) = (xa, xb);
            let (role, scope) = self.hairpin_role((si, vi), h);
            let size = sty.text.expression_size;
            if texts.all().next().is_some() {
                let width = |t: &crate::ast::LineText| self.mark_text_width(role, scope, t, size);
                let piece = |t: crate::ast::LineText, x: f64, anchor: &'static str| lines::Piece { x, anchor, w: width(&t), text: t };
                let before = texts.before.filter(|_| starts).map(|t| piece(t, whole_a, "start"));
                let after = texts.after.filter(|_| ends).map(|t| piece(t, whole_b, "end"));
                let room = |p: &Option<lines::Piece>| p.as_ref().map_or(0.0, |p| p.w + dy.text_gap);
                let (a, b) = (xa + room(&before), xb - room(&after));
                let fits = b - a >= MIN_HAIRPIN;
                if fits {
                    (xa, xb) = (a, b);
                }
                let stretch = lines::Stretch { si, vi, start: h.start, end: h.end, until: eb.time, xa: whole_a, xb: whole_b, x_end, m_first, m_last };
                let along = self.pieces_along(plan, &stretch, &texts.along, &width);
                let in_gaps = own.and_then(|t| t.opt("text-position")).unwrap_or(&dy.hairpin_text) == "inline";
                // (A gap needs some hairpin either side of it.)
                let long = xb - xa >= along.iter().map(|p| p.w + 2.0 * dy.text_gap).sum::<f64>() + MIN_HAIRPIN;
                let ends = before.into_iter().chain(after);
                if fits { &mut beside } else { &mut out }.extend(ends);
                if in_gaps && long {
                    cuts = along;
                    lines::settle(&mut cuts, (xa + 0.8, xb - 0.8), 2.0 * dy.text_gap + 0.5);
                } else {
                    out.extend(along);
                }
            }
            if !out.is_empty() {
                let edge = yc + if dyn_below { 0.5 } else { -0.5 };
                outside.push(lines::OutsideTexts { hi, below: dyn_below, edge, bounds: (whole_a, whole_b), x_end, pieces: out });
            }
            if xb <= xa + 0.5 {
                continue;
            }
            let open = own.and_then(|t| t.number("opening")).unwrap_or(dy.hairpin_opening) / 2.0;
            let (open_l, open_r) = if h.cresc {
                (if starts { 0.0 } else { open * 0.5 }, if ends { open } else { open * 0.8 })
            } else {
                (if starts { open } else { open * 0.8 }, if ends { 0.0 } else { open * 0.5 })
            };
            let from = c.boxes.len();
            c.tweaked(own, None, |c| {
                let plain = crate::ast::CrescSpec::default();
                self.draw_styled_hairpin(c, h.look.as_deref().unwrap_or(&plain), (xa, xb, yc), (open_l, open_r), (starts, ends), &cuts);
                for p in beside.iter().chain(&cuts) {
                    c.markup_in(scope, p.x, yc + size * 0.35, &p.text.text, p.text.markup, size, p.anchor, "normal", role, "");
                }
            });
            c.link_to(from, (si, vi, 0), Drawn::Hairpin(hi));
            any_below |= dyn_below;
        }
        (any_below, self.draw_outside_texts(c, (si, vi), outside))
    }

    /// The dynamics `names` of `e` side by side, centred on the notehead at `x`,
    /// at the scale `dsc`.
    fn dynamic_row(&self, e: &Event, names: &[&String], dsc: f64, x: f64, x_end: f64) -> DynamicRow {
        let texts: Vec<(f64, f64)> = names.iter().map(|d| self.dynamic_texts_room(e, d, dsc)).collect();
        let rooms: Vec<f64> = names.iter().zip(&texts).map(|(d, t)| dynamic_room(e, d) * dsc + t.0 + t.1).collect();
        let (before, after) = (texts.first().map_or(0.0, |t| t.0), texts.last().map_or(0.0, |t| t.1));
        let core = rooms.iter().sum::<f64>() + 0.4 * rooms.len().saturating_sub(1) as f64 - before - after;
        // A text that would run past the end of the system moves the dynamic
        // to the left, "never to the right" (Gould, p. 103).
        let shift = if after > 0.0 { (x + core / 2.0 + after - x_end).max(0.0) } else { 0.0 };
        DynamicRow { rooms, before, after, shift }
    }

    /// The dynamics of an event as the spacing sees them, and the line they
    /// are on.
    fn dynamic_place(&self, si: usize, vi: usize, ei: usize) -> Option<((usize, usize, Option<bool>), DynamicPlace)> {
        let v = &self.s.staves[si].voices[vi];
        let e = v.events.get(ei)?;
        let first = e.dynamics.first()?;
        let r = self.dynamic_row(e, &e.dynamics.iter().collect::<Vec<_>>(), self.st.dynamics.scale * Self::k(e), 0.0, f64::INFINITY);
        let core = r.rooms.iter().sum::<f64>() + 0.4 * (r.rooms.len() - 1) as f64 - r.before - r.after;
        let half = self.shapes[si][vi][ei].head_w / 2.0;
        // A hairpin to the next dynamic is seen between them.
        let hairpin = v.hairpins.iter().any(|h| h.start == ei && v.events[h.start + 1..=h.end].iter().position(|e| !e.dynamics.is_empty()) == Some(h.end - h.start - 1));
        let gap = if hairpin { MIN_HAIRPIN + 1.2 * self.st.dynamics.hairpin_gap } else { 0.9 };
        let above = dynamic_tweak(e, first).and_then(Tweak::above).or(e.dyn_above);
        let line = if v.dyn_line == Some(DynPlace::Between) { vi + 1 } else { 0 };
        let texts = e.dynamics.iter().any(|d| tweak::texts(dynamic_tweak(e, d)).is_some());
        Some(((si, line, above), DynamicPlace { time: e.time, left: core / 2.0 + r.before - half, right: core / 2.0 + r.after + half, texts, gap, next_bar: None }))
    }

    /// The size of the texts beside a dynamic drawn at the scale `dsc`.
    fn dynamic_text_size(&self, own: Option<&Tweak>, dsc: f64) -> f64 {
        self.st.text.expression_size * own.map_or(1.0, Tweak::size) * dsc / self.st.dynamics.scale
    }

    /// The room for the texts before and after the dynamic `d` of `e`.
    fn dynamic_texts_room(&self, e: &Event, d: &str, dsc: f64) -> (f64, f64) {
        let own = dynamic_tweak(e, d);
        let Some(t) = tweak::texts(own) else { return (0.0, 0.0) };
        let size = self.dynamic_text_size(own, dsc);
        let room = |t: &Option<crate::ast::LineText>| t.as_ref().map_or(0.0, |t| self.mark_text_width("dynamics", e.scope, t, size) + self.st.dynamics.text_gap);
        (room(&t.before), room(&t.after))
    }

    /// The marks of a dynamics line that goes between two staves, on a line
    /// at y = 0. Its texts follow the dynamics (Gould, p. 495), below the
    /// line where a hairpin is in the way.
    fn draw_between(&self, plan: &SystemPlan, si: usize, vi: usize, ex: techniques::Extent) -> Canvas {
        let mut c = Canvas::new();
        c.scope = self.scope_at(si, self.s.measures[ex.m_first].start);
        self.draw_dynamics(&mut c, plan, si, vi, ex, (0.0, 0.0), true);
        for (ei, e) in self.s.staves[si].voices[vi].events.iter().enumerate() {
            if e.measure < ex.m_first || e.measure > ex.m_last {
                continue;
            }
            let x = self.ex(plan, si, vi, ei);
            let mut start = x;
            if !e.dynamics.is_empty() {
                let middle = x + self.shapes[si][vi][ei].head_w / 2.0;
                let r = self.dynamic_row(e, &e.dynamics.iter().collect::<Vec<_>>(), self.st.dynamics.scale, middle, ex.x_end);
                let total = r.rooms.iter().sum::<f64>() + 0.4 * (r.rooms.len() - 1) as f64;
                start = middle + (total - r.before + r.after) / 2.0 - r.shift + 0.6;
            }
            for (n, m) in e.texts.iter().enumerate().filter(|(_, m)| m.placement == Placement::Auto && m.bar.is_none()) {
                let size = self.markup_size(m, self.st.text.expression_size);
                let style = markup_style(m);
                let anchor = if m.anchor.is_empty() { "start" } else { m.anchor };
                let extent = staff_text(m, size).extent();
                let w = extent.width;
                let (x0, x1) = span_of(start, w, anchor);
                let blocked = c.bottom_over(x0 - 0.3, x1 + 0.3);
                let (tx, y) = if blocked.is_finite() { (x, c.bottom_over(x - 0.3, x + w + 0.3).max(0.0) + 0.3 + extent.above) } else { (start, 0.0) };
                c.linked((si, vi, ei), Drawn::Text(n), |c| c.tweaked(tweak::rest(&m.tweak).as_ref(), Some((tx, y)), |c| c.with_fields(placement_field(m), |c| c.markup_in(m.scope, tx, y, &m.text, m.markup, size, anchor, style, if m.role.is_empty() { "expression" } else { m.role }, &m.args))));
                if !blocked.is_finite() {
                    start = x1 + 0.6;
                }
            }
        }
        c
    }

    /// Draw the harp pedals at an event: a diagram for a whole setting, note
    /// names for a change. `at` gives the baseline of each line of it, from
    /// the staff outwards. Returns the height of its middle: the line of a
    /// diagram, or the middle of capital letters, so that marks side by side
    /// line up whatever their accidentals.
    fn draw_pedals(&self, c: &mut Canvas, (si, vi, ei): (usize, usize, usize), x: f64, below: bool, mut at: impl FnMut(&Canvas, PedalRoom) -> f64) -> f64 {
        let Some(p) = &self.s.staves[si].voices[vi].events[ei].harp_pedals else { return 0.0 };
        let ps = &self.st.pedals;
        let show = texts::pedals_shown(p, ps);
        let size = self.st.text.expression_size;
        let scope = p.scope;
        let from = c.boxes.len();
        let mark = c.mark();
        let mut middle = 0.0;
        if let Some(t) = &p.text {
            let e = Text { markup: true, ..Text::plain("harp-pedals", scope, t, size) }.extent();
            let y = at(c, PedalRoom { x: (x, x + e.width), extent: e, above: e.above, lower: e.lower(size), nudge: 0.0 });
            c.markup_in(scope, x, y, t, true, size, "start", "normal", "harp-pedals", "");
            middle = y + (e.below - e.above) / 2.0;
        } else if show == "diagram" && p.full() {
            let k = 1.2 * ps.scale;
            let h = 3.0 * k;
            let w = 8.0 * k;
            // A line of text of size `h` is between y - 0.75h and y + 0.25h.
            let e = Extent::line(w, h);
            let nudge = if below { 0.1 } else { 0.2 } - 0.25 * h;
            let y = at(c, PedalRoom { x: (x, x + w), extent: e, above: e.above, lower: 0.0, nudge });
            let base = y + 0.25 * h;
            let mut gx = x;
            for (i, step) in [1u8, 0, 6, 2, 3, 4, 5].into_iter().enumerate() {
                if i == 3 {
                    c.glyph_scaled("harpPedalDivider", gx, base, k, k);
                    gx += k;
                }
                let g = match p.pedals[step as usize] {
                    Some(-1) => "harpPedalRaised",
                    Some(1) => "harpPedalLowered",
                    _ => "harpPedalCentered",
                };
                c.glyph_scaled(g, gx, base, k, k);
                gx += k;
            }
            middle = base - h / 2.0;
        } else if show != "none" {
            let lines = texts::pedal_names(p, ps);
            let enc = p.enclosure.as_deref().unwrap_or(ps.enclosure.as_str());
            // Lines stack outwards from the staff: the inner one first.
            let order: Vec<&String> = if below { lines.iter().collect() } else { lines.iter().rev().collect() };
            let mut ys = vec![];
            for t in order {
                let e = Text::plain("harp-pedals", scope, t, size).enclosed(enc).extent();
                let pad = if enc == "none" { 0.0 } else { 0.5 };
                let (xa, xb) = (x - pad, x + e.width + pad);
                let framed = Extent { width: xb - xa, above: e.above + 0.75 * pad, below: e.below + 0.25 * pad };
                let y = at(c, PedalRoom { x: (xa, xb), extent: framed, above: e.above, lower: e.lower(size), nudge: pad });
                if enc == "none" {
                    c.text_in(scope, x, y, t.clone(), size, "start", "normal", "harp-pedals");
                } else {
                    c.enclosed_text(scope, x, y, t.clone(), size, "start", "normal", "harp-pedals", enc, 0.12, 0.35);
                }
                ys.push(y);
            }
            if let (Some(a), Some(b)) = (ys.first(), ys.last()) {
                middle = (a + b) / 2.0 - size * 0.33;
            }
        }
        c.adjust(&mark, p.tweak.as_deref(), None);
        c.link_to(from, (si, vi, ei), Drawn::HarpPedals);
        middle
    }

    /// `between`, `above` or `below`: where a pedal setting goes.
    fn pedal_placement<'p>(&'p self, p: &'p crate::model::HarpPedals) -> &'p str {
        p.placement.as_deref().unwrap_or(&self.st.pedals.placement)
    }

    /// The two staves that a pedal setting in staff `si` at `t` is centred
    /// between, if it goes between staves and the system shows both.
    fn pedal_gap(&self, plan: &SystemPlan, si: usize, t: Frac, p: &crate::model::HarpPedals) -> Option<(usize, usize)> {
        if matches!(self.pedal_placement(p), "above" | "below") { None } else { self.gap_beside(plan, si, t) }
    }

    // ── annotations ─────────────────────────────────────────────────────
    #[allow(clippy::too_many_arguments)]
    fn draw_annotations(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize, x0: f64, x_end: f64, is_top: bool, is_bottom: bool, system_symbols: [bool; 3]) {
        let s = self.s;
        let sty = self.st;
        let ts = &sty.text;
        let dy = &sty.dynamics;
        let st = &s.staves[si];
        let part = &s.parts[st.part];
        let half = staff_half_height(st).max(1.0);
        let vocal = part.family == Family::Voice || st.verses > 0;
        let in_sys = |m: usize| m >= m_first && m <= m_last;

        self.draw_cue_labels(c, plan, si, m_first, m_last);
        self.draw_diagrams(c, plan, si, m_first, m_last);
        self.draw_shifts(c, plan, si, m_first, m_last);

        // Current extents of notation (before annotations).
        let note_top = c.min_y.min(-half);
        let note_bot = c.max_y.max(half);

        // Dynamics line: below the staff (above for vocal staves).
        // A `#dynamics(place: …)` line chooses its own side.
        let staff_below = !(vocal && dy.vocal_above);
        let below_y = (half + dy.staff_distance).max(note_bot + dy.note_clearance);
        let above_y = (-half - 2.0).min(note_top - 1.2);
        let mut has_dyn_below = false;
        let mut dyn_reach = f64::NEG_INFINITY;
        let extent = techniques::Extent { m_first, m_last, x0, x_end };
        for (vi, v) in st.voices.iter().enumerate() {
            if v.dyn_line != Some(DynPlace::Between) {
                let (below, reach) = self.draw_dynamics(c, plan, si, vi, extent, (above_y, below_y), staff_below);
                has_dyn_below |= below;
                dyn_reach = dyn_reach.max(reach);
            }
        }

        // Pedal marks below dynamics.
        let under_texts = dyn_reach + 0.3 + glyph("keyboardPedalPed").bbox[3];
        let ped_y = if has_dyn_below { below_y + 2.6 } else { (half + 3.0).max(note_bot + 2.0) }.max(under_texts);
        for (vi, v) in st.voices.iter().enumerate() {
            let held = Self::pedals_held(v, m_first);
            for (ei, e) in v.events.iter().enumerate().filter(|(ei, e)| in_sys(e.measure) || Some(*ei) == held) {
                if let Some(down) = e.pedal {
                    c.linked((si, vi, ei), Drawn::Pedal, |c| self.draw_pedal_sign(c, plan, (si, vi, ei), down, ped_y, extent));
                }
            }
        }

        // Lyrics.
        let ls = ts.lyric_size;
        let ly = &sty.lyrics;
        let lyric_base = if vocal { (half + 3.6).max(c.max_y.max(half) + ly.distance) } else { c.max_y + ly.distance };
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if !in_sys(e.measure) {
                    continue;
                }
                for (verse, l) in e.lyrics.iter().enumerate() {
                    let Some(l) = l else { continue };
                    let from = c.boxes.len();
                    let y = lyric_base + verse as f64 * ls * ly.line_height;
                    let x = self.ex(plan, si, vi, ei);
                    let w = self.shapes[si][vi][ei].head_w;
                    let left = x + w / 2.0 + lyric_start(l, verse, ls, w, ly.melisma_left);
                    let base = ls;
                    let ls = ls * tweak::size(&l.tweak);
                    let right = left + lyric_width(l, verse, ls);
                    // The text, with an undertie for each elision (`~`). A
                    // single word is anchored where an estimated width
                    // matters least: its middle, or its start at a melisma.
                    let outer = (std::mem::replace(&mut c.scope, l.scope), std::mem::replace(&mut c.fields, lyric_fields(verse).to_vec()));
                    let mark = c.mark();
                    let mut px = left;
                    if !l.text.contains('~') {
                        if ly.melisma_left && l.extend_until.is_some() {
                            c.text(left, y, l.text.clone(), ls, "start", "normal", "lyric");
                        } else {
                            c.text((left + right) / 2.0, y, l.text.clone(), ls, "middle", "normal", "lyric");
                        }
                    }
                    for (k, piece) in l.text.split('~').enumerate().filter(|_| l.text.contains('~')) {
                        if k > 0 {
                            let sc = elision_scale(ls);
                            c.glyph_scaled("lyricsElision", px, y + 0.1, sc, sc);
                            px += glyph("lyricsElision").advance * sc;
                        }
                        if !piece.is_empty() {
                            c.text(px, y, piece.to_string(), ls, "start", "normal", "lyric");
                        }
                        px += lyric_text(l, verse, piece, ls);
                    }
                    c.adjust(&mark, tweak::rest(&l.tweak).as_ref(), Some(((left + right) / 2.0, y)));
                    let ls = base;
                    if let Some(label) = &l.label {
                        c.text(left - ly.verse_gap, y, label.clone(), ls, "end", "normal", "lyric");
                    }
                    (c.scope, c.fields) = outer;
                    if l.hyphen {
                        let next = v.events[ei + 1..].iter().enumerate().find_map(|(k, n)| n.lyrics.get(verse).and_then(|x| x.as_ref()).map(|nl| (k, n, nl)));
                        let nx = match next {
                            Some((k, n, nl)) if in_sys(n.measure) => {
                                let nw = self.shapes[si][vi][ei + 1 + k].head_w;
                                self.ex(plan, si, vi, ei + 1 + k) + nw / 2.0 + lyric_start(nl, verse, ls, nw, ly.melisma_left)
                            }
                            _ => x_end,
                        };
                        let gap = nx - right;
                        if let Some(hw) = hyphen_length(gap, ly) {
                            let hx = right + gap / 2.0 - hw / 2.0;
                            c.line(hx, y - ls * 0.25, hx + hw, y - ls * 0.25, ly.extender_thickness * 1.2);
                        }
                    }
                    if let Some(until) = l.extend_until {
                        let eu = &v.events[until];
                        let ex = if in_sys(eu.measure) { self.ex(plan, si, vi, until) + self.shapes[si][vi][until].head_w } else { x_end };
                        if ex > right + 0.6 {
                            c.line(right + 0.25, y + 0.15, ex, y + 0.15, ly.extender_thickness);
                        }
                    }
                    c.link_to(from, (si, vi, ei), Drawn::Lyric(verse));
                }
            }
        }

        // Chord symbols, condensing labels and expression texts above / below.
        let mut above_y = c.min_y.min(-half) - 0.8;
        // Chord symbols: the staff's `#chords` lines, above or below, and
        // the system-wide line on the staves `chords.system` chooses, each
        // a row of its own, with capo chord symbols in a row above theirs.
        let head = self.head_w(2);
        let mut own_above: [Vec<ChordItem>; 3] = Default::default();
        let mut own_below: [Vec<ChordItem>; 3] = Default::default();
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                if let (true, Some((d, capo))) = (in_sys(e.measure), self.chords.get(&(si, vi, ei))) {
                    let size = if v.symbols == SymbolKind::Chords { self.event_chord_size(e) } else { self.symbol_size(v.symbols) };
                    let item = (self.ex(plan, si, vi, ei), d.clone(), capo.clone(), size, ((si, vi, ei), Drawn::ChordSymbol, e.chord_scope));
                    let side = if v.chords.unwrap_or(true) { &mut own_above } else { &mut own_below };
                    side[v.symbols as usize].push(item);
                }
            }
        }
        // Figures of one line at a note written in two voices are in order.
        for row in own_above.iter_mut().chain(&mut own_below) {
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let mut system_rows: [Vec<ChordItem>; 3] = Default::default();
        for (n, ((t, _), &kind)) in s.chords.iter().zip(&s.chord_kinds).enumerate().filter(|(_, (_, k))| system_symbols[**k as usize]) {
            let mi = s.measure_at(*t);
            if in_sys(mi) {
                let (d, capo) = match &self.system_analysis[n] {
                    Some(d) => (d.clone(), None),
                    None => self.system_chord(si, n, self.system_chord_bass[n]),
                };
                system_rows[kind as usize].push((self.x_of(plan, *t, mi), d, capo, self.symbol_size(kind), ((si, 0, 0), Drawn::SystemChord(n), self.system_chord_scope(n))));
            }
        }
        // From the staff outwards: figures, which are read with the notes;
        // chord symbols; and numerals, which comment on them.
        let mut rows: Vec<(bool, Vec<ChordItem>)> = vec![];
        for kind in [SymbolKind::Figures, SymbolKind::Chords, SymbolKind::Numerals] {
            let k = kind as usize;
            let above = kind == SymbolKind::Chords || sty.symbol_staves(kind, self.part_score()) == ChordStaves::Top;
            rows.push((true, std::mem::take(&mut own_above[k])));
            rows.push((false, std::mem::take(&mut own_below[k])));
            rows.push((above, std::mem::take(&mut system_rows[k])));
        }
        // The edge the next row must clear, above and below.
        let reach = (self.x_of(plan, s.measures[m_first].start, m_first), x_end);
        let (mut edge_above, mut edge_below): (Option<f64>, Option<f64>) = (None, None);
        for (above, row) in rows.into_iter().filter(|r| !r.1.is_empty()) {
            let pieces: Vec<_> = row
                .iter()
                .map(|(x, d, capo, size, link)| {
                    let (x, anchor, x0) = self.chord_x(*x, head, d, *size);
                    (x, anchor, x0, d.clone(), capo.clone(), *size, *link)
                })
                .collect();
            if above {
                let top = self.place_chord_row(c, &pieces, -half, true, &mut edge_above, reach);
                above_y = above_y.min(top - 0.2);
            } else {
                self.place_chord_row(c, &pieces, half, false, &mut edge_below, reach);
            }
        }
        // Lines from note to note and beside chords: part of the music,
        // which the texts keep clear of.
        self.draw_note_lines(c, plan, si, m_first, m_last, x0, x_end);
        // Staff text clears only the music drawn under it (notes, beams,
        // chord symbols), not the highest point of the whole system, so a
        // text sits close to the staff where the music is low. A text that
        // would run into an earlier one moves out past it.
        let _ = above_y;
        const TEXT_GAP: f64 = 0.3;
        let music = c.boxes.len();
        let over = |c: &Canvas, x0: f64, x1: f64| {
            c.boxes[..music].iter().filter(|b| b[2] >= x0 - TEXT_GAP && b[0] <= x1 + TEXT_GAP).fold((f64::INFINITY, f64::NEG_INFINITY), |(t, b), x| (t.min(x[1]), b.max(x[3])))
        };
        // The baseline of what reaches `lower` further down than a line of
        // text does (see `Extent::lower`), or `above` its baseline.
        let above_at = |c: &Canvas, x0: f64, x1: f64, lower: f64| over(c, x0, x1).0.min(-half) - 0.8 - lower;
        let below_at = |c: &Canvas, x0: f64, x1: f64, above: f64| over(c, x0, x1).1.max(half) + 0.8 + above;
        // The baseline of a text that belongs to a cue (its own texts, the
        // label where it ends), as far out as the cue's label.
        let cue_at = |c: &Canvas, x0: f64, x1: f64, t: Extent, below: bool| {
            let (top, bot) = over(c, x0, x1);
            let cs = &sty.cues;
            if below { (half + cs.label_staff_gap).max(bot + cs.label_gap) + t.above } else { (-half - cs.label_staff_gap).min(top - cs.label_gap) - t.below }
        };
        // Placed texts: x0, x1, top, bottom.
        let mut placed: Vec<[f64; 4]> = vec![];
        let mut clear = |x0: f64, x1: f64, t: Extent, mut y: f64, up: bool| -> f64 {
            loop {
                let (top, bottom) = (y - t.above, y + t.below);
                let hit = placed.iter().find(|p| x0 < p[1] + 2.0 * TEXT_GAP && x1 > p[0] - 2.0 * TEXT_GAP && top < p[3] && bottom > p[2]);
                match hit {
                    Some(p) if up => y = p[2] - t.below - 0.15,
                    Some(p) => y = p[3] + t.above + 0.15,
                    None => break,
                }
            }
            placed.push([x0, x1, y - t.above, y + t.below]);
            y
        };
        let music_voices: Vec<usize> = (0..st.voices.len()).filter(|&vi| !st.voices[vi].cue).collect();
        let mut items: Vec<(f64, usize, usize)> = vec![];
        // The first note of a passage whose players are named again.
        let restated = plan.around.restated[si].as_ref().and_then(|(m, l)| {
            let ei = st.voices.first()?.events.iter().position(|e| e.measure == *m && e.kind == EvKind::Note)?;
            let labelled = st.voices[0].events.iter().any(|e| e.measure == *m && !e.labels.is_empty());
            (!labelled).then(|| (ei, l.clone()))
        });
        for (vi, v) in st.voices.iter().enumerate() {
            for (ei, e) in v.events.iter().enumerate() {
                let again = vi == 0 && restated.as_ref().is_some_and(|r| r.0 == ei);
                if in_sys(e.measure) && (again || !e.labels.is_empty() || !e.texts.is_empty()) {
                    items.push((self.ex(plan, si, vi, ei), vi, ei));
                }
            }
        }
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (x, vi, ei) in items {
            let e = &st.voices[vi].events[ei];
            // Labels and texts of one note stack outwards in order: each
            // clears the ones before it, which are on the canvas.
            // The lower voice of a staff with several voices puts its text below.
            let lower_voice = music_voices.len() > 1 && music_voices.iter().position(|&v| v == vi).is_some_and(|k| k > 0);
            let again = restated.iter().filter(|r| vi == 0 && r.0 == ei).map(|r| &r.1);
            for (n, l) in again.chain(&e.labels).enumerate() {
                let t = Text::plain("label", e.scope, l, ts.label_size).extent();
                let x1 = x + t.width;
                let y = if n == 0 && e.cue_end {
                    clear(x, x1, t, cue_at(c, x, x1, t, lower_voice), !lower_voice)
                } else if lower_voice { clear(x, x1, t, below_at(c, x, x1, t.above), false) } else { clear(x, x1, t, above_at(c, x, x1, t.lower(ts.label_size)), true) };
                c.linked((si, vi, ei), Drawn::Event, |c| c.text_in(e.scope, x, y, l.clone(), ts.label_size, "start", "normal", "label"));
            }
            // A line between two staves draws its own texts, except those placed.
            let between = st.voices[vi].dyn_line == Some(DynPlace::Between);
            for (n, m) in e.texts.iter().enumerate().filter(|(_, m)| !between || m.placement != Placement::Auto || m.bar.is_some()) {
                let size = self.markup_size(m, ts.expression_size);
                if m.role == "registration" {
                    if !self.above_system(plan, (si, vi, ei), m.place.as_deref(), &sty.registration.placement) {
                        let (frame, up, down) = self.registration_frame(m, size);
                        let (xa, xb) = (x - frame.0, x + frame.1);
                        let t = Extent { width: xb - xa, above: up, below: down };
                        let y = clear(xa, xb, t, above_at(c, xa, xb, t.lower(size)), true);
                        self.draw_registration(c, (si, vi, ei), n, x, y);
                    }
                    continue;
                }
                let style = markup_style(m);
                let goes_below = match m.placement {
                    Placement::Above => false,
                    Placement::Below => true,
                    Placement::Auto => lower_voice,
                };
                // Whether barlines go on from the staff on the text's side.
                let through = m.bar.is_some() && self.barline_spans(&plan.around.vis).iter().any(|&(a, b)| if goes_below { a <= si && si < b } else { a < si && si <= b });
                let (x, anchor) = self.text_x(plan, m, e.time, x0, x, through);
                // A note in a circle (`#extension`), and the circle's reach
                // round it.
                let circle = m.enclosure.as_deref().filter(|_| m.role == crate::extension::ROLE);
                let mut t = match circle {
                    Some(shape) => staff_text(m, size).enclosed(shape).extent(),
                    None => staff_text(m, size).extent(),
                };
                let (mut x0, mut x1) = span_of(x, t.width, anchor);
                if let Some((e, up, down)) = circle.and_then(|shape| crate::render::Enclosure::around(shape, t, size, 0.12, 0.35)) {
                    (x0, x1) = (x0 - e.pad[0], x1 + e.pad[2]);
                    t = Extent { width: x1 - x0, above: up, below: down };
                }
                let y = if st.voices[vi].cue {
                    clear(x0, x1, t, cue_at(c, x0, x1, t, goes_below), !goes_below)
                } else if goes_below { clear(x0, x1, t, below_at(c, x0, x1, t.above), false) } else { clear(x0, x1, t, above_at(c, x0, x1, t.lower(size)), true) };
                c.linked((si, vi, ei), Drawn::Text(n), |c| c.tweaked(tweak::rest(&m.tweak).as_ref(), Some((x, y)), |c| c.with_fields(placement_field(m), |c| match circle {
                    Some(shape) => c.enclosed_text(m.scope, x, y, m.text.as_str(), size, anchor, style, m.role, shape, 0.12, 0.35),
                    None => c.markup_in(m.scope, x, y, &m.text, m.markup, size, anchor, style, if m.role.is_empty() { "expression" } else { m.role }, &m.args),
                })));
            }
        }

        // Lines over the music (`#line`): outside the staff and its texts,
        // stacked in lanes as hairpins are, the earliest nearest the staff.
        let lst = &sty.lines;
        // Placed lines: x range, top, bottom, lane, below.
        let mut drawn: Vec<(f64, f64, f64, f64, usize, bool)> = vec![];
        for (vi, v) in st.voices.iter().enumerate() {
            drawn.retain(|_| false);
            let shown: Vec<usize> = (0..v.lines.len()).filter(|&i| v.lines[i].spec.notes != Some(true)).collect();
            let lanes: Vec<usize> = shown.iter().map(|&i| self.whole[si][vi].line_lanes[i]).collect();
            let mut order: Vec<usize> = (0..shown.len()).collect();
            order.sort_by_key(|&k| (lanes[k], v.lines[shown[k]].start));
            // A dynamics line's lines go on its side of the staff; the lower
            // of several voices puts its lines below.
            let spacers = |vi: usize| self.whole[si][vi].spacers;
            let auto_below = if spacers(vi) {
                dyn_line_below(v, staff_below)
            } else {
                let voices: Vec<usize> = music_voices.iter().copied().filter(|&m| !spacers(m)).collect();
                (voices.len() > 1 && voices.iter().position(|&m| m == vi).is_some_and(|k| k > 0)) || lst.placement == "below"
            };
            for k in order {
                let l = &v.lines[shown[k]];
                let (ea, eb) = (&v.events[l.start], &v.events[l.end]);
                if eb.measure < m_first || ea.measure > m_last {
                    continue;
                }
                let look = lines::Look::of(&l.spec, lst);
                let (starts, ends) = (in_sys(ea.measure), in_sys(eb.measure));
                let below = match l.spec.placement {
                    Placement::Above => false,
                    Placement::Below => true,
                    Placement::Auto => auto_below,
                };
                let xa = if starts { self.ex(plan, si, vi, l.start) } else { x0 + plan.prefix };
                let xb = if ends { self.line_end_x(plan, si, vi, l.end) } else { x_end - 0.5 };
                // Its texts: the start text (in parentheses after a break), the middle and the end.
                let size = ts.expression_size;
                let line_texts = lines::LineTexts::of(l);
                let inner: Vec<_> = line_texts.inner().cloned().collect();
                let lines::LineTexts { start, end, along, repeat } = line_texts;
                let start_text = if starts { start } else { l.spec.text.as_ref().filter(|_| lst.continuation_text).map(lines::continued) };
                let end_text = end.filter(|_| ends);
                let width = |t: &crate::ast::LineText| Text::line("line", l.spec.scope, t, size).width();
                let gap = lst.text_gap;
                let bx0 = start_text.as_ref().map_or(xa, |t| xa + width(t) + gap);
                let bx1 = end_text.as_ref().map_or(xb, |t| xb - width(t) - gap);
                let xb = xb.max(bx0 + 0.5).max(xa + start_text.as_ref().map_or(0.0, |t| width(t)));
                let bx1 = bx1.max(bx0);
                // The texts along it, in gaps in the line.
                let stretch = lines::Stretch { si, vi, start: l.start, end: l.end, until: eb.end(), xa, xb, x_end, m_first, m_last };
                let mut pieces = self.pieces_along(plan, &stretch, &along, &width);
                if let Some(r) = &repeat {
                    pieces.extend(lines::repeated(r, width(&r.0), (bx0, bx1)));
                }
                if let Some(t) = l.spec.middle.as_ref().filter(|_| !pieces.is_empty()) {
                    pieces.push(lines::Piece { x: (bx0 + bx1) / 2.0, anchor: "middle", w: width(t), text: t.clone() });
                }
                let margin = if pieces.iter().map(|p| p.w + 2.0 * gap).sum::<f64>() + 2.0 < bx1 - bx0 { 1.0 + gap } else { 0.0 };
                let first = if l.spec.spread.is_some() && start_text.is_none() && starts { 0.0 } else { margin };
                lines::settle(&mut pieces, (bx0 + first, bx1 - margin), 2.0 * gap + 0.5);
                // How far it reaches above (a) and below (b) the line: the
                // body, the caps and the texts, whose middle sits on the line.
                let toward = if below { -1.0 } else { 1.0 };
                let (cap_up, cap_down) = look.cap_reach(toward, starts, ends);
                let hw = look.half_width();
                let (mut a, mut b) = (hw.max(cap_up), hw.max(cap_down));
                for t in [&start_text, &end_text, &l.spec.middle].into_iter().flatten().chain(&inner) {
                    let e = Text::line("line", l.spec.scope, t, size).extent();
                    a = a.max(e.above - size * 0.35);
                    b = b.max(e.below + size * 0.35);
                }
                let h = a + b;
                let shape = Extent::line(xb - xa, h);
                let dist = lst.staff_distance;
                // Outside the lines of lower lanes that it overlaps.
                let lane = lanes[k];
                let under = drawn.iter().filter(|d| d.4 < lane && d.5 == below && d.0 < xb && xa < d.1);
                let y = if below {
                    let bound = under.map(|d| d.3).fold(f64::NEG_INFINITY, f64::max) + dist + 0.75 * h;
                    clear(xa, xb, shape, (below_at(c, xa, xb, shape.above) - 0.8 + dist).max(bound), false)
                } else {
                    let bound = under.map(|d| d.2).fold(f64::INFINITY, f64::min) - dist - 0.25 * h;
                    clear(xa, xb, shape, (above_at(c, xa, xb, 0.0) + 0.8 - dist - 0.25 * h).min(bound), true)
                };
                let ly = y + 0.25 * h - b;
                drawn.push((xa, xb, ly - a, ly + b, lane, below));
                let ty = ly + size * 0.35;
                let from = c.boxes.len();
                let mark = c.mark();
                if let Some(t) = &start_text {
                    c.markup_in(l.spec.scope, xa, ty, &t.text, t.markup, size, "start", "normal", "line", "");
                }
                if let Some(t) = &end_text {
                    c.markup_in(l.spec.scope, xb, ty, &t.text, t.markup, size, "end", "normal", "line", "");
                }
                let hook = (0.0, toward);
                match &l.spec.middle {
                    _ if !pieces.is_empty() => {
                        for p in &pieces {
                            c.markup_in(l.spec.scope, p.x, ty, &p.text.text, p.text.markup, size, p.anchor, "normal", "line", "");
                        }
                        let parts = lines::line_parts(&pieces, bx0, bx1, gap);
                        let n = parts.len() - 1;
                        for (k, (a, b)) in parts.into_iter().enumerate().filter(|(_, (a, b))| b > &(a + 0.3)) {
                            look.draw(c, (a, ly), (b, ly), starts && k == 0, ends && k == n, hook);
                        }
                    }
                    Some(t) if bx1 - bx0 > width(t) + 2.0 * gap + 1.0 => {
                        // The line breaks round its middle text.
                        let mid = (bx0 + bx1) / 2.0;
                        let half = width(t) / 2.0 + gap;
                        c.markup_in(l.spec.scope, mid, ty, &t.text, t.markup, size, "middle", "normal", "line", "");
                        look.draw(c, (bx0, ly), (mid - half, ly), starts, false, hook);
                        look.draw(c, (mid + half, ly), (bx1, ly), false, ends, hook);
                    }
                    Some(t) => {
                        c.markup_in(l.spec.scope, (bx0 + bx1) / 2.0, ty, &t.text, t.markup, size, "middle", "normal", "line", "");
                    }
                    None if bx1 > bx0 + 0.3 => look.draw(c, (bx0, ly), (bx1, ly), starts, ends, hook),
                    None => {}
                }
                c.adjust(&mark, l.tweak.as_deref(), None);
                c.link_to(from, (si, vi, 0), Drawn::Line(shown[k]));
            }
        }

        // `#sul` and `#barre` lines: the label, then a line to the last note.
        for (vi, v) in st.voices.iter().enumerate() {
            for (n, l) in v.text_lines.iter().enumerate() {
                let Some((xa, xb, label, ends_here)) = self.text_line_extent(plan, si, vi, l, techniques::Extent { m_first, m_last, x0, x_end }) else { continue };
                let size = self.text_line_size(l);
                let x = techniques::Extent { m_first, m_last, x0, x_end };
                let (t, xb) = self.text_line_room(l, &label, (xa, xb), x.has(st.voices[vi].events[l.start].measure), ends_here, x_end);
                let right = xa + t.width;
                let y = clear(xa, right, t, above_at(c, xa, right, t.lower(size)), true);
                let from = c.boxes.len();
                let mark = c.mark();
                self.draw_text_line(c, plan, (si, vi), l, label, (xa, xb, y), x, ends_here);
                c.adjust(&mark, l.tweak.as_deref(), None);
                c.link_to(from, (si, vi, 0), Drawn::TextLine(n));
            }
        }

        // Harp pedals above or below the staff (those between two staves are
        // drawn with the system); and drawbar settings above the staff.
        for (vi, v) in st.voices.iter().enumerate() {
            if v.cue {
                continue;
            }
            for (ei, e) in v.events.iter().enumerate() {
                if !in_sys(e.measure) {
                    continue;
                }
                let x = self.ex(plan, si, vi, ei);
                if let Some(p) = e.harp_pedals.as_ref().filter(|p| self.pedal_gap(plan, si, e.time, p).is_none()) {
                    let below = match self.pedal_placement(p) {
                        "above" => false,
                        "below" => true,
                        // Between, with no other staff shown.
                        _ => st.place.as_ref().map_or(st.index_in_part, |p| p.row) == 0,
                    };
                    self.draw_pedals(c, (si, vi, ei), x, below, |c, r| {
                        let (xa, xb) = r.x;
                        let y = if below { below_at(c, xa, xb, r.above) + r.nudge } else { above_at(c, xa, xb, r.lower) - r.nudge };
                        clear(xa, xb, r.extent, y, !below)
                    });
                }
                // The levers of a lever harp, as names.
                if let Some(l) = &e.levers {
                    let t = l.names(sty);
                    if !t.is_empty() {
                        let below = match l.placement.as_deref().unwrap_or(sty.levers.placement.as_str()) {
                            "above" => false,
                            "below" => true,
                            _ => st.place.as_ref().map_or(st.index_in_part, |p| p.row) == 0,
                        };
                        let size = ts.expression_size * tweak::size(&l.tweak);
                        let from = c.boxes.len();
                        let mark = c.mark();
                        let e = Text::plain("levers", l.scope, &t, size).extent();
                        let x1 = x + e.width;
                        let y = if below { clear(x, x1, e, below_at(c, x, x1, e.above), false) } else { clear(x, x1, e, above_at(c, x, x1, e.lower(size)), true) };
                        c.text_in(l.scope, x, y, t, size, "start", "normal", "levers");
                        c.adjust(&mark, tweak::rest(&l.tweak).as_ref(), Some((x, y)));
                        c.link_to(from, (si, vi, ei), Drawn::HarpLevers);
                    }
                }
                for (di, d) in e.drawbars.iter().enumerate() {
                    let from = c.boxes.len();
                    let mark = c.mark();
                    let ds = &sty.drawbars;
                    let show = d.show.as_deref().unwrap_or(ds.show.as_str());
                    let k = ds.scale;
                    let size = ts.expression_size;
                    let (text, label) = texts::drawbar_texts(d, show);
                    let (bw, gap, unit) = (0.7 * k, 0.25 * k, 0.45 * k);
                    let dw = d.digits.len() as f64 * (bw + gap) - gap;
                    let dh = 8.0 * unit + 0.15 * k;
                    let draw_diagram = show != "numbers";
                    // From the staff outwards: the numbers, the diagram, its label.
                    if !text.is_empty() {
                        let t = Text::plain("drawbars", d.scope, &text, size).extent();
                        let y = clear(x, x + t.width, t, above_at(c, x, x + t.width, t.lower(size)), true);
                        c.text_in(d.scope, x, y, text, size, "start", "normal", "drawbars");
                    }
                    if draw_diagram {
                        let y = clear(x, x + dw, Extent::line(dw, dh), above_at(c, x, x + dw, 0.0) + 0.25 * dh - 0.2, true);
                        let top = y - 0.75 * dh;
                        let line = 0.12 * k;
                        c.line(x - 0.1 * k, top, x + dw + 0.1 * k, top, line);
                        for (i, n) in d.digits.iter().enumerate() {
                            let bx = x + i as f64 * (bw + gap);
                            // A bar pushed all the way in still shows its knob.
                            let len = (*n as f64 * unit).max(0.3 * k);
                            // Hammond colours: brown sub-harmonics, black upper
                            // harmonics, white octaves.
                            let kind = if d.digits.len() == 2 { "brown" } else { ["brown", "brown", "white", "white", "black", "white", "black", "black", "white"][i] };
                            let thin = 0.08 * k;
                            if ds.shading && kind == "black" {
                                c.rect(bx, top, bw, len);
                            } else {
                                c.stroke_rect(bx, top, bw, len, thin);
                                if ds.shading && kind == "brown" {
                                    let mut hy = top + 0.25 * k;
                                    while hy < top + len - 0.05 {
                                        c.line(bx, hy, bx + bw, hy, thin);
                                        hy += 0.25 * k;
                                    }
                                }
                            }
                        }
                        if !label.is_empty() {
                            let t = Text::plain("drawbars", d.scope, label, size).extent();
                            let y = clear(x, x + t.width, t, above_at(c, x, x + t.width, t.lower(size)).min(top - 0.3 - t.lower(size)), true);
                            c.text_in(d.scope, x, y, label, size, "start", "normal", "drawbars");
                        }
                    }
                    c.adjust(&mark, d.tweak.as_deref(), None);
                    c.link_to(from, (si, vi, ei), Drawn::Drawbars(di));
                }
                for (ji, (j, _)) in e.stop_jambs.iter().enumerate() {
                    if !self.above_system(plan, (si, vi, ei), j.placement.as_deref(), &sty.stop_jamb.placement) {
                        let l = jamb::JambLayout::of(j, sty);
                        let y = clear(x, x + l.width, Extent { width: l.width, above: l.height, below: 0.0 }, above_at(c, x, x + l.width, 0.0), true);
                        c.linked((si, vi, ei), Drawn::StopJamb(ji), |c| l.draw(c, j, x, y - l.height));
                    }
                }
            }
        }

        // Ottava brackets: those written, on their voice, then those added to
        // fit the music, which go for every voice on the staff.
        // Octaves, first and last event, and whether the line comes from the
        // system before and goes on in the next.
        type Bracket<'a> = (i8, (usize, usize), (usize, usize), (bool, bool), Option<&'a Tweak>, (usize, usize));
        let mut brackets: Vec<Bracket> = vec![];
        for (vi, v) in st.voices.iter().enumerate() {
            let written = |e: &crate::model::Event| e.ottava != 0 && e.ottava_by_hand == Some(true);
            let shown = |e: &crate::model::Event| written(e) && in_sys(e.measure);
            let mut k = 0;
            while k < v.events.len() {
                let o = v.events[k].ottava;
                if !shown(&v.events[k]) {
                    k += 1;
                    continue;
                }
                let start = k;
                while k + 1 < v.events.len() && v.events[k + 1].ottava == o && shown(&v.events[k + 1]) {
                    k += 1;
                }
                let on = |i: Option<usize>| i.and_then(|i| v.events.get(i)).is_some_and(|e| written(e) && e.ottava == o);
                // It may have started in a system before.
                let first = (0..start).rev().take_while(|&i| on(Some(i))).last().unwrap_or(start);
                let last = (k..v.events.len()).take_while(|&i| on(Some(i))).last().unwrap_or(k);
                brackets.push((o, (vi, start), (vi, k), (on(start.checked_sub(1)), on(Some(k + 1))), v.events[first].tweak(Obj::Ottava), (first, last)));
                k += 1;
            }
        }
        for (line, reach) in st.octave_lines.iter().zip(&self.octave_reach[si]) {
            let here = || notes_under(st, *line).filter(|n| in_sys(n.3));
            if let (Some(a), Some(b), Some((first, last))) = (here().min(), here().max(), reach) {
                brackets.push((line.2, (a.1, a.2), (b.1, b.2), (*first < m_first, *last > m_last), None, (a.2, a.2)));
            }
        }
        for (o, (va, a), (vb, b), (goes_on, continues), own, (first, last)) in brackets {
            let grown = own.map_or(1.0, Tweak::size);
            let xa = self.ex(plan, si, va, a);
            let mut texts = tweak::texts(own).cloned().unwrap_or_default();
            texts.before = texts.before.filter(|_| !goes_on);
            texts.after = texts.after.filter(|_| !continues);
            let scope = st.voices[va].events[first].ottava_scope;
            let tsize = ts.expression_size * grown;
            let twidth = |t: &crate::ast::LineText| self.mark_text_width("ottava", scope, t, tsize);
            let sign_x = xa + texts.before.as_ref().map_or(0.0, |t| twidth(t) + 0.4);
            // Across a system break the line runs to the last barline, and
            // starts again with its label in brackets (Gould, p. 30).
            let xb = if continues { x_end } else { self.ex(plan, si, vb, b) + self.shapes[si][vb][b].head_w };
            let (label, sign) = match o {
                -1 => ("8vb", "ottavaBassaVb"),
                2 => ("15ma", "quindicesimaAlta"),
                -2 => ("15mb", "quindicesimaBassaMb"),
                _ => ("8va", "ottavaAlta"),
            };
            let from = c.boxes.len();
            let mark = c.mark();
            let (lx, ly) = if sty.clefs.octave_label_font == "text" {
                let label = &if goes_on { format!("({label})") } else { label.to_string() };
                let es = ts.expression_size * grown;
                let y = if o > 0 { c.min_y.min(-half) - 0.6 } else { c.max_y.max(half) + 1.8 };
                let first = &st.voices[va].events[a];
                let scope = if first.ottava_by_hand == Some(true) { first.ottava_scope } else { first.scope };
                c.with_fields(&[("octaves", FieldValue::Int(o as i64))], |c| c.text_in(scope, sign_x, y, label.as_str(), es, "start", "italic", "ottava"));
                (sign_x + text_width(label, es, false) + 0.3, y - es * 0.35)
            } else {
                let g = glyph(sign);
                let k = OCTAVE_SIGN * grown / (g.bbox[3] - g.bbox[1]);
                let y = if o > 0 { c.min_y.min(-half) - 0.6 + g.bbox[1] * k } else { c.max_y.max(half) + 0.6 + g.bbox[3] * k };
                let mut x = sign_x;
                let signs = if goes_on { vec!["octaveParensLeft", sign, "octaveParensRight"] } else { vec![sign] };
                for s in signs {
                    c.glyph_scaled(s, x, y, k, k);
                    x += glyph(s).advance * k;
                }
                // The line leaves from the top edge of an 8 above the staff,
                // the base of one below it (Gould, p. 28).
                let edge = if o > 0 { -g.bbox[3] * k + self.ed.octave_line_thickness / 2.0 } else { -g.bbox[1] * k - self.ed.octave_line_thickness / 2.0 };
                (x + 0.3, y + edge)
            };
            // One short note still gets a corner, to show that it is alone
            // under the line (Gould, p. 31).
            let after = texts.after.as_ref().map_or(0.0, |t| twidth(t) + 0.4);
            // The line covers all of its notes, and the text goes behind it,
            // as long as that fits in the system.
            let end = if xb.max(lx + 0.6) + after <= x_end { xb } else { xb - after }.max(lx + 0.6);
            let stretch = lines::Stretch { si, vi: va, start: first, end: last, until: st.voices[va].events[last].end(), xa, xb: end + after, x_end, m_first, m_last };
            let along: Vec<_> = texts.places().map(|(f, t)| (f, t.clone())).collect();
            let mut pieces = self.pieces_along(plan, &stretch, &along, &twidth);
            lines::settle(&mut pieces, (lx + 0.4, end - 0.4), 1.3);
            let text = |c: &mut Canvas, t: &crate::ast::LineText, x: f64, anchor: &'static str| c.markup_in(scope, x, ly + tsize * 0.35, &t.text, t.markup, tsize, anchor, "italic", "ottava", "");
            if let Some(t) = &texts.before {
                text(c, t, xa, "start");
            }
            if let Some(t) = &texts.after {
                text(c, t, end + after, "end");
            }
            for p in &pieces {
                text(c, &p.text, p.x, p.anchor);
            }
            let xb = end;
            for (a, b) in lines::line_parts(&pieces, lx, xb, 0.4) {
                if pieces.is_empty() || b > a + 0.3 {
                    c.dashed(a, ly, b, ly, self.ed.octave_line_thickness, 0.6, 0.4);
                }
            }
            if !continues {
                let hook = if o > 0 { 0.8 } else { -0.8 };
                c.line(xb, ly, xb, ly + hook, self.ed.octave_line_thickness);
            }
            c.adjust(&mark, own.map(Tweak::rest).as_ref(), None);
            c.link_to(from, (si, va, a), Drawn::Ottava);
        }

        // System-level marks on the top visible staff only.
        if is_top {
            self.draw_system_marks(c, plan, m_first, m_last, x0, half);
            self.draw_organ_marks(c, plan, m_first, m_last, x0, half);
        }
        // System text below the system, on the bottom visible staff.
        if is_bottom {
            self.draw_system_text_below(c, plan, m_first, m_last, x0, half);
        }
    }

    /// The size of a text in staff spaces: its `size:` option, or `default`.
    /// Where a line over the music ends at event `ei`: at the end of the
    /// event's duration, just before the next note or barline, and at least
    /// just past its notehead.
    fn line_end_x(&self, plan: &SystemPlan, si: usize, vi: usize, ei: usize) -> f64 {
        let e = &self.s.staves[si].voices[vi].events[ei];
        let x = self.ex(plan, si, vi, ei);
        let past_head = x + self.shapes[si][vi][ei].head_w + 0.3;
        let ui = self.unit_of_measure[e.measure];
        let k = ui - plan.units.start;
        let end = e.end();
        let next = if plan.cols[k].iter().any(|c| c.0 >= end) { self.x_of(plan, end, e.measure) } else { self.unit_end_x(plan, ui) };
        (next - 0.6).max(past_head)
    }

    fn markup_size(&self, m: &Markup, default: f64) -> f64 {
        let sp = self.page.staff_space_mm.max(0.1);
        let size = match m.size {
            None => default,
            Some(TextSize::Em(e)) => default * e,
            Some(TextSize::Pt(p)) => p * 25.4 / 72.0 / sp,
            Some(TextSize::Mm(mm)) => mm / sp,
        };
        size * tweak::size(&m.tweak)
    }

    /// System text placed below: under the bottom staff of each system.
    fn draw_system_text_below(&self, c: &mut Canvas, plan: &SystemPlan, m_first: usize, m_last: usize, x0: f64, half: f64) {
        let s = self.s;
        let ts = &self.st.text;
        let in_sys = |m: usize| m >= m_first && m <= m_last;
        let mut rows = TextRows::new(c.max_y.max(half) + 1.2 + ts.tempo_size * 0.75);
        let mut marks: Vec<(usize, Frac, &Markup)> = s
            .marks
            .iter()
            .enumerate()
            .filter_map(|(n, (t, m))| match m {
                Mark::Text(m) if m.placement == Placement::Below => Some((n, *t, m)),
                _ => None,
            })
            .collect();
        marks.sort_by_key(|(_, t, _)| *t);
        for (n, t, m) in marks {
            let mi = m.bar.map_or_else(|| s.measure_at(t), |b| s.bar_text_measure(t, b.start));
            if !in_sys(mi) {
                continue;
            }
            let x = if t == s.measures[mi].start && mi == m_first { x0 } else { self.x_of(plan, t, mi) };
            let size = self.markup_size(m, ts.tempo_size);
            let style = markup_style(m);
            let (x, anchor) = self.text_x(plan, m, t, x0, x, false);
            let e = system_text(m, size).extent();
            let (xa, xb) = span_of(x, e.width, anchor);
            let y = rows.place(xa, xb, size, e);
            c.linked((0, 0, 0), Drawn::Mark(n), |c| c.tweaked(tweak::rest(&m.tweak).as_ref(), Some((x, y)), |c| c.with_fields(placement_field(m), |c| c.markup_in(m.scope, x, y, &m.text, m.markup, size, anchor, style, "system-text", &m.args))));
        }
    }

    /// Cue labels: above or below the cue's first notes, clear of the staff by
    /// `cues.label-staff-gap` and of the cue's notes, stems, articulations
    /// and slurs by `cues.label-gap`.
    fn draw_cue_labels(&self, c: &mut Canvas, plan: &SystemPlan, si: usize, m_first: usize, m_last: usize) {
        let st = &self.s.staves[si];
        let half = staff_half_height(st).max(1.0);
        let cs = &self.st.cues;
        let size = self.st.text.label_size;
        let in_sys = |m: usize| m >= m_first && m <= m_last;
        for (vi, v) in st.voices.iter().enumerate() {
            if !v.cue || !v.events.iter().any(|e| e.cue_label.is_some() && in_sys(e.measure)) {
                continue;
            }
            let lines = self.beam_lines(plan, si, vi, m_first, m_last);
            for (ei, e) in v.events.iter().enumerate() {
                let Some((label, above)) = &e.cue_label else { continue };
                if !in_sys(e.measure) {
                    continue;
                }
                let own = e.tweak(Obj::CueLabel);
                let size = size * own.map_or(1.0, Tweak::size);
                let x = self.ex(plan, si, vi, ei);
                let t = Text::plain("cue-label", e.scope, label, size).extent();
                let w = t.width;
                // The extent of the cue's own notation under the label.
                let (mut top, mut bot) = (f64::INFINITY, f64::NEG_INFINITY);
                if st.tab.is_some() {
                    // Everything a tab staff has here is drawn already.
                    top = c.top_over(x, x + w);
                    bot = c.bottom_over(x, x + w);
                }
                for (ej, f) in v.events.iter().enumerate().skip(ei) {
                    if !in_sys(f.measure) || st.tab.is_some() {
                        break;
                    }
                    let fx = self.ex(plan, si, vi, ej);
                    if fx > x + w + 0.3 {
                        break;
                    }
                    if f.kind != EvKind::Note || f.heads.is_empty() {
                        continue;
                    }
                    let k = Self::k(f);
                    let hi = f.heads.iter().map(|h| h.pos).max().unwrap_or(0);
                    let lo = f.heads.iter().map(|h| h.pos).min().unwrap_or(0);
                    top = top.min(ypos(hi) - 0.5 * k);
                    bot = bot.max(ypos(lo) + 0.5 * k);
                    let sh = &self.shapes[si][vi][ej];
                    if let Some(dir) = sh.stem.filter(|_| f.log >= 1) {
                        let y1 = self.tip(&lines, si, vi, ej).unwrap_or_else(|| self.stem_geometry(si, fx, f, dir).2);
                        top = top.min(y1);
                        bot = bot.max(y1);
                    }
                    if !f.arts.is_empty() {
                        if *above {
                            top -= 1.0 * k;
                        } else {
                            bot += 1.0 * k;
                        }
                    }
                    if v.slurs.iter().any(|&(a, b)| a <= ej && ej <= b && b > a) {
                        if *above {
                            top -= 1.2 * k;
                        } else {
                            bot += 1.2 * k;
                        }
                    }
                }
                let y = if *above {
                    (-half - cs.label_staff_gap).min(top - cs.label_gap) - t.below
                } else {
                    (half + cs.label_staff_gap).max(bot + cs.label_gap) + t.above
                };
                c.linked((si, vi, ei), Drawn::CueLabel, |c| c.tweaked(own.map(Tweak::rest).as_ref(), Some((x, y)), |c| c.text_in(e.scope, x, y, label.clone(), size, "start", "normal", "cue-label")));
            }
        }
    }

    fn draw_system_marks(&self, c: &mut Canvas, plan: &SystemPlan, m_first: usize, m_last: usize, x0: f64, half: f64) {
        let s = self.s;
        let ts = &self.st.text;
        let ms = &self.st.marks;
        let in_sys = |m: usize| m >= m_first && m <= m_last;
        let top = c.min_y.min(-half) - 1.0;
        // Volta brackets.
        let mut mi = m_first;
        while mi <= m_last {
            let m = &s.measures[mi];
            if m.volta.is_some() {
                let mut end = mi;
                while end < m_last && !matches!(s.measures[end].bar_end, BarType::RepeatEnd | BarType::Final | BarType::Double) && s.measures[end + 1].volta.is_none() {
                    end += 1;
                }
                let xa = plan.unit_x[self.unit_of_measure[mi] - plan.units.start] - 0.2;
                let xb = self.unit_end_x(plan, self.unit_of_measure[end]) - 0.4;
                let y = top - 1.0;
                let t = self.ed.repeat_ending_line_thickness;
                let from = c.boxes.len();
                let mark = c.mark();
                c.line(xa, y, xb, y, t);
                c.line(xa, y, xa, y + 2.0, t);
                if matches!(s.measures[end].bar_end, BarType::RepeatEnd) {
                    c.line(xb, y, xb, y + 2.0, t);
                }
                self.draw_volta_texts(c, mi, (xa, xb, y + 1.6));
                c.adjust(&mark, tweak::at(&s.tweaks, m.start, Obj::Volta), None);
                c.link_to(from, (0, 0, 0), Drawn::Volta(mi));
                mi = end + 1;
                continue;
            }
            mi += 1;
        }
        let mut marks: Vec<(usize, &(Frac, Mark))> = s.marks.iter().enumerate().collect();
        // Rehearsal marks first so tempo text follows them.
        marks.sort_by_key(|(_, (t, m))| (*t, !matches!(m, Mark::Rehearsal(..))));
        let mut cursor: Option<(Frac, f64)> = None;
        // Each mark sits as close to the staff as the music, chord symbols,
        // voltas and the marks already placed under it allow: on the
        // skyline of what is drawn between its left and right edges.
        let pad = ms.padding;
        let floor = -half - ms.staff_distance;
        // The baseline of a mark spanning `xa..xb`, `desc` below its baseline.
        let baseline = |c: &Canvas, xa: f64, xb: f64, desc: f64| c.top_over(xa - pad, xb + pad).min(floor) - pad - desc;
        for (n, both) in marks {
            let (t, mark) = both;
            let mi = mark_measure(s, both);
            if !in_sys(mi) || matches!(mark, Mark::Text(m) if m.placement == Placement::Below) {
                continue;
            }
            let at_start = *t == s.measures[mi].start;
            let mut x = if at_start && mi == m_first { x0 } else { self.x_of(plan, *t, mi) };
            if let Some((ct, cx)) = cursor {
                if ct == *t {
                    x = x.max(cx);
                }
            }
            let width = self.mark_width(mark);
            let own = match mark {
                Mark::Tempo(_) => Some(Obj::Tempo),
                Mark::Rehearsal(..) => Some(Obj::Rehearsal),
                Mark::Segno => Some(Obj::Segno),
                Mark::Coda => Some(Obj::Coda),
                Mark::Text(_) => None,
            }
            .and_then(|obj| tweak::at(&s.tweaks, *t, obj));
            let from = c.boxes.len();
            let start = c.mark();
            // The point each is placed by.
            let at;
            match mark {
                Mark::Tempo(tp) => {
                    let fields = tempo_fields(tp);
                    let outer = (std::mem::replace(&mut c.scope, tp.scope), std::mem::replace(&mut c.fields, fields.clone()));
                    let size = ts.tempo_size;
                    let y = baseline(c, x, x + width, self.tempo_below(tp));
                    at = (x, y);
                    let mut tx = x;
                    if let Some(text) = &tp.text {
                        c.text(tx, y, text.clone(), size, "start", "bold", "tempo");
                        tx += Text::plain("tempo", tp.scope, text, size).with(&fields).styled("bold").width() + 0.7;
                    }
                    if let (Some(beat), Some(bpm)) = (&tp.beat, &tp.bpm) {
                        // Parentheses only when written: `tempo "Allegro" (4=120)`.
                        let paren = tp.paren;
                        if paren {
                            c.text(tx, y, "(", size * 0.9, "start", "normal", "metronome");
                            tx += Text::plain("metronome", tp.scope, "(", size * 0.9).with(&fields).width() + 0.08;
                        }
                        let g = metronome_glyph(beat.log);
                        let sc = ms.metronome_scale;
                        c.glyph_scaled(g, tx, y - 0.1, sc, sc);
                        tx += glyph(g).advance.max(glyph(g).width()) * sc + 0.12;
                        for _ in 0..beat.dots {
                            c.glyph_scaled("metAugmentationDot", tx, y - 0.1, sc, sc);
                            tx += 0.6 * sc;
                        }
                        let s = texts::metronome_number(bpm, paren);
                        c.text(tx + 0.1, y, s, size * 0.9, "start", "normal", "metronome");
                    }
                    (c.scope, c.fields) = outer;
                    cursor = Some((*t, x + width + 0.8));
                }
                Mark::Rehearsal(label, enclosure, scope) => {
                    let size = ts.rehearsal_size;
                    let shape = enclosure.as_deref().unwrap_or(ms.rehearsal_enclosure.as_str());
                    let extent = Text::plain("rehearsal", *scope, label, size).styled("bold").enclosed(shape).extent();
                    let w = extent.width;
                    // At a barline inside the system the mark is centred on it.
                    let on_bar = at_start && mi > m_first && ms.rehearsal_align != "note" && cursor.map_or(true, |(ct, _)| ct != *t);
                    let bar = if on_bar { self.barline_centre(plan, mi) } else { None };
                    let (x, anchor) = match bar {
                        Some(bx) => (bx, "middle"),
                        None => (x, "start"),
                    };
                    let (stroke, pad_x) = (self.ed.text_enclosure_thickness, 0.4);
                    let (left, right) = span_of(x, w, anchor);
                    // The enclosure's reach around the text.
                    let (xa, xb, desc) = match Enclosure::around(shape, extent, size, stroke, pad_x) {
                        Some((e, _, down)) => (left - e.pad[0] - stroke, right + e.pad[2] + stroke, down + stroke),
                        None => (left, right, extent.below),
                    };
                    let y = baseline(c, xa, xb, desc);
                    at = ((xa + xb) / 2.0, y + desc);
                    // The enclosure is part of the text, drawn by Typst, so
                    // that `#show mark: …` reaches it.
                    c.enclosed_text(*scope, x, y, label.clone(), size, anchor, "bold", "rehearsal", shape, stroke, pad_x);
                    cursor = Some((*t, xb + 0.8));
                }
                Mark::Segno | Mark::Coda => {
                    let name = if matches!(mark, Mark::Segno) { "segno" } else { "coda" };
                    let g = glyph(name);
                    let y = baseline(c, x + g.bbox[0], x + g.bbox[2], g.bottom().max(0.0));
                    c.glyph(name, x, y);
                    at = (x + (g.bbox[0] + g.bbox[2]) / 2.0, y + g.bottom().max(0.0));
                    cursor = Some((*t, x + g.width() + 0.8));
                }
                Mark::Text(m) => {
                    let size = self.markup_size(m, ts.tempo_size);
                    let style = markup_style(m);
                    let (x, anchor) = self.text_x(plan, m, *t, x0, x, false);
                    let (xa, xb) = span_of(x, width, anchor);
                    let y = baseline(c, xa, xb, system_text(m, size).extent().below);
                    at = (x, y);
                    c.tweaked(tweak::rest(&m.tweak).as_ref(), Some((x, y)), |c| c.with_fields(placement_field(m), |c| c.markup_in(m.scope, x, y, &m.text, m.markup, size, anchor, style, "system-text", &m.args)));
                    if m.bar.is_none() {
                        cursor = Some((*t, x + width + 0.8));
                    }
                }
            }
            c.adjust(&start, own, Some(at));
            c.link_to(from, (0, 0, 0), Drawn::Mark(n));
        }
    }

    /// Whether a registration or stop jamb at an event goes above the whole
    /// system, not above its staff: `own`, its `placement:`, else the style's.
    fn above_system(&self, plan: &SystemPlan, (si, vi, ei): (usize, usize, usize), own: Option<&str>, style: &str) -> bool {
        let (s, st) = (self.s, &self.s.staves[si]);
        if st.voices[vi].cue || st.ossia.is_some() {
            return false;
        }
        match own.unwrap_or(style) {
            "staff" => false,
            "system" => true,
            // The opening one, at the top left of the first page (Gould,
            // p. 347), unless other players stand above the organ.
            _ => {
                let top = (0..s.staves.len()).find(|&i| plan.around.vis[i] && s.staves[i].ossia.is_none());
                plan.first && st.voices[vi].events[ei].time == s.measures[self.units[plan.units.start].first].start && top.is_some_and(|i| s.staves[i].part == st.part)
            }
        }
    }

    /// A registration's enclosure.
    fn registration_shape<'m>(&'m self, m: &'m Markup) -> &'m str {
        m.enclosure.as_deref().unwrap_or(&self.st.registration.enclosure)
    }

    /// How far a registration reaches with its frame: left and right of its
    /// start, above and below its first baseline.
    fn registration_frame(&self, m: &Markup, size: f64) -> ((f64, f64), f64, f64) {
        let shape = self.registration_shape(m);
        let t = staff_text(m, size).enclosed(shape).extent();
        match Enclosure::around_block(shape, t, size, REGISTRATION_STROKE, REGISTRATION_PAD) {
            Some((e, up, down)) => ((e.pad[0] + REGISTRATION_STROKE, t.width + e.pad[2] + REGISTRATION_STROKE), up + REGISTRATION_STROKE, down + REGISTRATION_STROKE),
            None => ((0.0, t.width), t.above, t.below),
        }
    }

    /// Draw the registration that is text `n` of an event, its text starting
    /// at `x` and its first baseline at `y`.
    fn draw_registration(&self, c: &mut Canvas, at: (usize, usize, usize), n: usize, x: f64, y: f64) {
        let m = &self.s.staves[at.0].voices[at.1].events[at.2].texts[n];
        let size = self.markup_size(m, self.st.text.expression_size);
        let shape = self.registration_shape(m);
        c.linked(at, Drawn::Text(n), |c| c.tweaked(tweak::rest(&m.tweak).as_ref(), Some((x, y)), |c| c.with_fields(placement_field(m), |c| c.block_in(m.scope, x, y, &m.text, size, m.role, shape, REGISTRATION_STROKE, REGISTRATION_PAD))));
    }

    /// Registrations and stop jambs above the whole system, outside its
    /// tempo and other marks.
    fn draw_organ_marks(&self, c: &mut Canvas, plan: &SystemPlan, m_first: usize, m_last: usize, x0: f64, half: f64) {
        let sty = self.st;
        let pad = sty.marks.padding;
        let floor = -half - sty.marks.staff_distance;
        for (si, st) in self.s.staves.iter().enumerate().filter(|(si, _)| plan.around.vis[*si]) {
            for (vi, v) in st.voices.iter().enumerate() {
                for (ei, e) in v.events.iter().enumerate().filter(|(_, e)| e.measure >= m_first && e.measure <= m_last) {
                    let at = (si, vi, ei);
                    let left = if e.time == self.s.measures[m_first].start { x0 } else { self.ex(plan, si, vi, ei) };
                    // The lowest a thing `xa..xb` wide can reach.
                    let bottom = |c: &Canvas, xb: f64| c.top_over(left - pad, xb + pad).min(floor) - pad;
                    for (n, m) in e.texts.iter().enumerate().filter(|(_, m)| m.role == "registration") {
                        if self.above_system(plan, at, m.place.as_deref(), &sty.registration.placement) {
                            let ((l, r), _, down) = self.registration_frame(m, self.markup_size(m, sty.text.expression_size));
                            let y = bottom(c, left + l + r) - down;
                            self.draw_registration(c, at, n, left + l, y);
                        }
                    }
                    for (n, (j, _)) in e.stop_jambs.iter().enumerate() {
                        if self.above_system(plan, at, j.placement.as_deref(), &sty.stop_jamb.placement) {
                            let l = jamb::JambLayout::of(j, sty);
                            let y = bottom(c, left + l.width) - l.height;
                            c.linked(at, Drawn::StopJamb(n), |c| l.draw(c, j, left, y));
                        }
                    }
                }
            }
        }
    }

    /// The middle of the barline at the start of measure `mi`, when that
    /// barline is inside the system (not at its start).
    fn barline_centre(&self, plan: &SystemPlan, mi: usize) -> Option<f64> {
        let s = self.s;
        let ui = self.unit_of_measure[mi];
        if self.units[ui].first != mi || ui <= plan.units.start {
            return None;
        }
        let mut kind = self.bar_end_kind(mi - 1);
        if s.measures[mi].repeat_start {
            kind = if kind == BarType::RepeatEnd { BarType::RepeatBoth } else { BarType::RepeatStart };
        }
        Some(self.barline_edges(self.unit_end_x(plan, ui - 1), kind)[1])
    }

    /// The left edge, the middle and the right edge of the lines of a barline
    /// that [`Self::barline`] draws at `x`: without the dots of a repeat, and
    /// the middle of a thick line if there is one.
    fn barline_edges(&self, x: f64, kind: BarType) -> [f64; 3] {
        let bs = &self.st.barlines;
        let (thin, thick) = (bs.thin_thickness, bs.thick_thickness);
        let pair = thick + self.ed.thin_thick_barline_separation + thin;
        match kind {
            BarType::Double => [x - 2.0 * thin - bs.separation, x - thin - bs.separation / 2.0, x],
            BarType::Final | BarType::RepeatEnd => [x - pair, x - thick / 2.0, x],
            BarType::RepeatStart => [x + 0.2, x + 0.2 + thick / 2.0, x + 0.2 + pair],
            BarType::RepeatBoth => [x - pair + thick / 2.0, x, x + pair - thick / 2.0],
            BarType::Dashed => [x - thin / 2.0, x, x + thin / 2.0],
            _ => [x - thin, x - thin / 2.0, x],
        }
    }

    /// Where a staff or system text goes and how it is anchored there: `x`,
    /// at its note, or at its barline, held by an event (or mark) at `t`. A
    /// text at a barline ends at it, as *Fine* and *D.C.* do (Gould,
    /// p. 238), and at a start repeat starts there. `x0`: where the system starts;
    /// `through`: the barline is beside the text, which keeps clear of it.
    fn text_x(&self, plan: &SystemPlan, m: &Markup, t: Frac, x0: f64, x: f64, through: bool) -> (f64, &'static str) {
        let or = |default| if m.anchor.is_empty() { default } else { m.anchor };
        let Some(bar) = m.bar else { return (x, or("start")) };
        let s = self.s;
        let t = t + bar.after;
        let mi = s.bar_text_measure(t, bar.start);
        let ms = &s.measures[mi];
        // The measure that the barline ends, if it is not inside one.
        let ends = if t >= ms.start + ms.len { Some(mi) } else if t <= ms.start { mi.checked_sub(1) } else { None };
        let inside = t > ms.start && ends.is_none();
        let (edges, default) = if inside {
            let kind = s.staves.iter().flat_map(|st| &st.inner_bars).find(|b| b.0 == t).map_or(BarType::Single, |b| b.1);
            (self.barline_edges(self.inner_bar_x(plan, t, mi), kind), "end")
        } else if let Some(b) = ends.filter(|&b| self.unit_of_measure[b] >= plan.units.start && self.units[self.unit_of_measure[b]].last == b) {
            let ui = self.unit_of_measure[b];
            let mut kind = self.bar_end_kind_on(b, &plan.around.vis);
            if ui + 1 < plan.units.end && s.measures.get(b + 1).is_some_and(|m| m.repeat_start) {
                kind = if kind == BarType::RepeatEnd { BarType::RepeatBoth } else { BarType::RepeatStart };
            }
            (self.barline_edges(self.unit_end_x(plan, ui), kind), if bar.start { "start" } else { "end" })
        } else {
            // At the start of the system.
            let repeat = self.prefix(plan.units.start, plan.first).repeat_x;
            (repeat.map_or([x0; 3], |rx| self.barline_edges(x0 + rx, BarType::RepeatStart)), "start")
        };
        let anchor = or(default);
        let x = match (anchor, through) {
            ("middle", _) => edges[1],
            ("end", false) => edges[2],
            ("end", true) => edges[0] - 0.4,
            (_, false) => edges[0],
            (_, true) => edges[2] + 0.4,
        };
        (x, anchor)
    }

    /// How far a tempo mark's texts reach below their baseline.
    fn tempo_below(&self, tp: &crate::ast::TempoSpec) -> f64 {
        let size = self.st.text.tempo_size;
        let fields = tempo_fields(tp);
        let word = tp.text.as_ref().map(|t| Text::plain("tempo", tp.scope, t, size).with(&fields).styled("bold").extent().below);
        let number = tp.beat.as_ref().and(tp.bpm.as_ref()).map(|bpm| {
            let s = texts::metronome_number(bpm, tp.paren);
            Text::plain("metronome", tp.scope, &s, size * 0.9).with(&fields).extent().below
        });
        word.into_iter().chain(number).reduce(f64::max).map_or(size * 0.25, |b| if word.is_none() { b + size * 0.025 } else { b })
    }

    /// Width of a system mark, for stacking.
    fn mark_width(&self, mark: &Mark) -> f64 {
        let ts = &self.st.text;
        let ms = &self.st.marks;
        match mark {
            Mark::Tempo(tp) => {
                let fields = tempo_fields(tp);
                let mut w = tp.text.as_ref().map_or(0.0, |t| Text::plain("tempo", tp.scope, t, ts.tempo_size).with(&fields).styled("bold").width() + 0.7);
                if let (Some(beat), Some(bpm)) = (&tp.beat, &tp.bpm) {
                    let g = glyph(metronome_glyph(beat.log));
                    w += g.advance.max(g.width()) * ms.metronome_scale + 0.6 * beat.dots as f64;
                    let number = |t: &str| Text::plain("metronome", tp.scope, t, ts.tempo_size * 0.9).with(&fields).width();
                    w += if tp.paren { number("(") } else { 0.0 } + number(&texts::metronome_number(bpm, tp.paren)) + 0.3;
                }
                w
            }
            Mark::Rehearsal(l, enc, scope) => Text::plain("rehearsal", *scope, l, ts.rehearsal_size).styled("bold").enclosed(enc.as_deref().unwrap_or(&ms.rehearsal_enclosure)).width() + 1.0,
            Mark::Segno => glyph("segno").width(),
            Mark::Coda => glyph("coda").width(),
            Mark::Text(m) => {
                let size = self.markup_size(m, ts.tempo_size);
                system_text(m, size).width()
            }
        }
    }
}

/// The numbers of a voice's events in a measure. Events are in time order.
fn events_in(v: &crate::model::Voice, measure: usize) -> std::ops::Range<usize> {
    v.events.partition_point(|e| e.measure < measure)..v.events.partition_point(|e| e.measure <= measure)
}

/// The notes under an octave line of a staff that was added to fit the
/// music: time, voice, event and measure.
fn notes_under(st: &Staff, (from, to, o): (Frac, Frac, i8)) -> impl Iterator<Item = (Frac, usize, usize, usize)> + '_ {
    let under = move |e: &Event| e.is_note() && e.cue.is_none() && e.ottava == o && e.time >= from && e.time < to;
    st.voices.iter().enumerate().flat_map(move |(vi, v)| v.events.iter().enumerate().filter(move |(_, e)| under(e)).map(move |(ei, e)| (e.time, vi, ei, e.measure)))
}

/// The text style of a staff or system text: upright and regular unless
/// its `style:` / `weight:` say otherwise.
/// How far the middle of dynamics and hairpins is above their baseline.
const DYNAMIC_MIDDLE: f64 = 0.55;

/// The least distance between marks centred between two staves, and of
/// dynamics there from the staves' music.
const MARK_GAP: f64 = 0.5;

/// The least distance of harp pedals between two staves from the staves'
/// music, as for a text beside a staff.
const PEDAL_GAP: f64 = 0.8;

/// The least distance of marks `l` between two staves from the
/// middle of the upper one, and the most (negative) from the middle of the
/// lower one, clear of what each staff draws (`upper`, `lower`) where the
/// marks are and of its outer line (`upper_half`, `lower_half`) by `gap`.
fn between_bounds(l: &Canvas, upper: &Canvas, upper_half: f64, lower: &Canvas, lower_half: f64, gap: f64) -> (f64, f64) {
    l.boxes.iter().fold((f64::NEG_INFINITY, f64::INFINITY), |(lo, hi), b| {
        let (x0, x1) = (b[0] - MARK_GAP, b[2] + MARK_GAP);
        let bottom = upper.bottom_over(x0, x1).max(upper_half);
        let top = lower.top_over(x0, x1).min(-lower_half);
        (lo.max(bottom + gap - b[1]), hi.min(top - gap - b[3]))
    })
}

/// What is centred between two staves.
struct Centred {
    canvas: Canvas,
    /// How far down from the middle of the gap its own zero goes.
    middle: f64,
    /// The least distance from the staves and what they draw.
    gap: f64,
    /// How far its adjustment moved it (`dy`): from its place, not into it.
    dy: f64,
}

/// The room for what is centred between two staves.
struct CentredRoom {
    /// How near the staves each can go: its zero from the middle of the staff
    /// above (least) and of the staff below (most), with room for the others.
    bounds: Vec<(f64, f64)>,
    /// The least distance between the middles of the staves.
    least: f64,
}

impl CentredRoom {
    fn new(marks: &[Centred], upper: &Canvas, upper_half: f64, lower: &Canvas, lower_half: f64) -> CentredRoom {
        let mut bounds: Vec<(f64, f64)> = marks
            .iter()
            .map(|m| between_bounds(&m.canvas, upper, upper_half, lower, lower_half, m.gap))
            .zip(marks)
            .map(|((lo, hi), m)| (lo + m.dy, hi + m.dy))
            .collect();
        for j in 0..marks.len() {
            for i in 0..j {
                bounds[j].0 = bounds[j].0.max(bounds[i].0 + below_mark(&marks[i], &marks[j]));
            }
        }
        for i in (0..marks.len()).rev() {
            for j in i + 1..marks.len() {
                bounds[i].1 = bounds[i].1.min(bounds[j].1 - below_mark(&marks[i], &marks[j]));
            }
        }
        let least = bounds.iter().map(|(lo, hi)| lo - hi).fold(f64::NEG_INFINITY, f64::max);
        CentredRoom { bounds, least }
    }

    /// Where the zero of each goes, from the middle of the staff above, with
    /// the middle of the gap at `middle` and the staves `dist` apart.
    fn places(&self, marks: &[Centred], middle: f64, dist: f64) -> Vec<f64> {
        let mut ys: Vec<f64> = vec![];
        for (j, (m, (lo, hi))) in marks.iter().zip(&self.bounds).enumerate() {
            let lo = (0..j).map(|i| ys[i] + below_mark(&marks[i], m)).fold(*lo, f64::max);
            ys.push((middle + m.middle).clamp(lo, (dist + hi).max(lo)));
        }
        ys
    }
}

/// How far the zero of `b` must be below that of `a` to clear it (`-inf` where
/// they are not over one another).
fn below_mark(a: &Centred, b: &Centred) -> f64 {
    between_bounds(&b.canvas, &a.canvas, f64::NEG_INFINITY, &Canvas::new(), 0.0, MARK_GAP).0 + b.dy - a.dy
}

/// The room a line of harp pedals asks for, to be given a baseline.
struct PedalRoom {
    /// Its left and right edge.
    x: (f64, f64),
    extent: Extent,
    /// How far it reaches above its baseline, without a frame.
    above: f64,
    /// See [`Extent::lower`].
    lower: f64,
    /// How much further from the staff than a text it goes.
    nudge: f64,
}

/// Whether the marks of voice `v` go below its staff, where the staff's own
/// dynamics go below it or not (`staff_below`).
fn dyn_line_below(v: &crate::model::Voice, staff_below: bool) -> bool {
    match v.dyn_line {
        Some(DynPlace::Above) => false,
        Some(DynPlace::Below | DynPlace::Between) => true,
        Some(DynPlace::Auto) | None => staff_below,
    }
}

/// The dynamics that markup texts name (`#p`), by name.
fn named_dynamics(texts: &[TextItem], scale: f64) -> BTreeMap<String, InlineGlyphs> {
    let named = texts.iter().filter(|t| t.markup && !SymbolKind::is_role(t.role)).flat_map(|t| markup_dynamics(&t.text));
    let names: std::collections::BTreeSet<&str> = named.collect();
    names.into_iter().map(|d| (d.to_string(), inline_dynamic(d, scale))).collect()
}

/// The dynamics named in a block of Typst (`#mf`).
pub(crate) fn dynamics_in(code: &str, scale: f64) -> BTreeMap<String, InlineGlyphs> {
    markup_dynamics(code).into_iter().map(|d| (d.to_string(), inline_dynamic(d, scale))).collect()
}

fn markup_style(m: &Markup) -> &'static str {
    match (m.italic.unwrap_or(false), m.bold.unwrap_or(false)) {
        (true, true) => "bold-italic",
        (true, false) => "italic",
        (false, true) => "bold",
        (false, false) => "normal",
    }
}

/// Punctuation that hangs outside a syllable: lyrics centre on the word alone.
fn lyric_punct(c: char) -> bool {
    matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | '"' | '\'' | '(' | ')' | '\u{2018}' | '\u{2019}' | '\u{201C}' | '\u{201D}' | '\u{00BF}' | '\u{00A1}')
}

/// Scale of the elision undertie (`lyricsElision`) at lyric size `size`.
fn elision_scale(size: f64) -> f64 {
    size / 4.0 * 1.2
}

/// The field of a syllable's text: its verse, from 1.
fn lyric_fields(verse: usize) -> [(&'static str, FieldValue); 1] {
    [("verse", FieldValue::Int(verse as i64 + 1))]
}

/// Width of a syllable's text, or of the part `text` of it between elisions.
fn lyric_text(l: &crate::model::Lyric, verse: usize, text: &str, size: f64) -> f64 {
    Text::plain("lyric", l.scope, text, size).with(&lyric_fields(verse)).width()
}

/// Width of a syllable, where `width` gives that of a text: each `~` (an
/// elision) is an undertie.
fn with_elisions(text: &str, size: f64, width: impl Fn(&str) -> f64) -> f64 {
    let ties = text.matches('~').count() as f64;
    text.split('~').map(width).sum::<f64>() + ties * glyph("lyricsElision").advance * elision_scale(size)
}

/// Width of a syllable as drawn.
fn lyric_width(l: &crate::model::Lyric, verse: usize, size: f64) -> f64 {
    with_elisions(&l.text, size, |t| lyric_text(l, verse, t, size))
}

/// Where a syllable's text starts, relative to the centre of its notehead
/// (`head_w` wide): centred on the word without its punctuation, or, when
/// it starts a melisma and `melisma_left` is set, at the left of the note.
fn lyric_start(l: &crate::model::Lyric, verse: usize, size: f64, head_w: f64, melisma_left: bool) -> f64 {
    let size = size * tweak::size(&l.tweak);
    if melisma_left && l.extend_until.is_some() {
        return -head_w / 2.0;
    }
    let whole = lyric_width(l, verse, size);
    let lead = l.text.len() - l.text.trim_start_matches(lyric_punct).len();
    let core = l.text[lead..].trim_end_matches(lyric_punct);
    if core.is_empty() || core.len() == l.text.len() {
        return -whole / 2.0;
    }
    // The punctuation's share of the width is about the same in every font.
    let estimate = |t: &str| with_elisions(t, size, |t| text_width(t, size, false));
    -(estimate(&l.text[..lead]) + estimate(core) / 2.0) * whole / estimate(&l.text)
}

/// Room a syllable takes left and right of its notehead's centre, with its
/// verse label and the space its hyphen needs: left, right when the next
/// syllable is in the same bar, and right when it is after the barline.
fn lyric_extent(l: &crate::model::Lyric, verse: usize, size: f64, head_w: f64, st: &crate::style::LyricStyle) -> (f64, f64, f64) {
    let start = lyric_start(l, verse, size, head_w, st.melisma_left);
    let label = l.label.as_ref().map_or(0.0, |t| lyric_text(l, verse, t, size) + st.verse_gap);
    let end = start + lyric_width(l, verse, size * tweak::size(&l.tweak));
    if !l.hyphen {
        return (-start + label + LYRIC_PAD, end + LYRIC_PAD, end + LYRIC_PAD);
    }
    // The hyphen's room, less what is left before the next syllable anyway.
    let hyphen = st.hyphen_width + 2.0 * st.hyphen_gap;
    let after = end + (hyphen - LYRIC_PAD - LYRIC_GAP).max(0.0);
    let at_barline = end + (hyphen - LYRIC_PAD - LYRIC_GAP + LYRIC_LEAD).max(0.0);
    (-start + label + LYRIC_PAD, after, at_barline)
}

/// Room beside a syllable, the further distance between two of them, and how
/// far the first syllable of a bar may reach back over the barline.
const LYRIC_PAD: f64 = 0.35;
const LYRIC_GAP: f64 = 0.3;
const LYRIC_LEAD: f64 = 0.6;

/// Least room between a hyphen and the syllables around it, in a system too
/// full for `lyrics.hyphen-gap`.
const MIN_HYPHEN_GAP: f64 = 0.2;

/// Length of the hyphen drawn in a gap between two syllables: shortened to
/// as little as half where there is no room for all of it, and left out
/// where even that would touch the syllables (Gould, p. 448).
fn hyphen_length(gap: f64, st: &crate::style::LyricStyle) -> Option<f64> {
    let room = gap - 2.0 * MIN_HYPHEN_GAP.min(st.hyphen_gap);
    (room > 0.0 && room >= st.hyphen_width / 2.0).then(|| st.hyphen_width.min(room))
}

/// The fields of a staff or system text: the side it is written on.
fn placement_field(m: &Markup) -> &'static [(&'static str, FieldValue)] {
    const fn on(side: &'static str) -> [(&'static str, FieldValue); 1] {
        [("placement", FieldValue::Text(std::borrow::Cow::Borrowed(side)))]
    }
    static ABOVE: [(&str, FieldValue); 1] = on("above");
    static BELOW: [(&str, FieldValue); 1] = on("below");
    static AUTO: [(&str, FieldValue); 1] = on("auto");
    match m.placement {
        Placement::Above => &ABOVE,
        Placement::Below => &BELOW,
        _ => &AUTO,
    }
}

/// The fields of a tempo mark's texts.
fn tempo_fields(tp: &crate::ast::TempoSpec) -> Vec<(&'static str, FieldValue)> {
    tp.bpm.iter().map(|b| ("bpm", b.clone().into())).collect()
}

/// The fields of a tuplet's number.
fn tuplet_fields(t: &crate::model::Tuplet) -> [(&'static str, FieldValue); 2] {
    [("actual", FieldValue::Int(t.num as i64)), ("normal", FieldValue::Int(t.den as i64))]
}

/// Whether a mark is a text at the barline that ends its measure.
fn ends_bar(mark: &Mark) -> bool {
    matches!(mark, Mark::Text(Markup { bar: Some(b), .. }) if !b.start)
}

/// The measure a mark belongs to.
fn mark_measure(s: &Score, (t, mark): &(Frac, Mark)) -> usize {
    match mark {
        Mark::Text(Markup { bar: Some(b), .. }) => s.bar_text_measure(*t, b.start),
        _ => s.measure_at(*t),
    }
}

/// A text beside the staff, as it is typeset at `size`.
fn staff_text(m: &Markup, size: f64) -> Text<'_> {
    let role = if m.role.is_empty() { "expression" } else { m.role };
    Text { role, style: markup_style(m), scope: m.scope, text: &m.text, markup: m.markup, args: &m.args, size, framed: false, fields: placement_field(m) }
}

/// A system text, as it is typeset at `size`.
fn system_text(m: &Markup, size: f64) -> Text<'_> {
    Text { role: "system-text", ..staff_text(m, size) }
}

/// Horizontal extent of a text of width `w` anchored at `x`.
fn span_of(x: f64, w: f64, anchor: &str) -> (f64, f64) {
    match anchor {
        "middle" => (x - w / 2.0, x + w / 2.0),
        "end" => (x - w, x),
        _ => (x, x + w),
    }
}

/// Rows of text stacked down from the staff, each remembering how far right
/// it is filled.
struct TextRows {
    base: f64,
    rows: Vec<TextRow>,
}

struct TextRow {
    /// The baseline of its texts.
    y: f64,
    right: f64,
    /// How much further its texts may reach up, and do reach down, than
    /// lines of plain text.
    higher: f64,
    lower: f64,
}

impl TextRows {
    fn new(base: f64) -> Self {
        TextRows { base, rows: vec![] }
    }

    /// The baseline of a text of extent `t` at `size`: that of the first row
    /// with room for it from `x0` to `x1`.
    fn place(&mut self, x0: f64, x1: f64, size: f64, t: Extent) -> f64 {
        const GAP: f64 = 0.6;
        let higher = (t.above - size * 0.75).max(0.0);
        let lower = t.lower(size).max(0.0);
        let r = self.rows.iter().position(|r| x0 >= r.right + GAP && higher <= r.higher + 0.05).unwrap_or(self.rows.len());
        if r == self.rows.len() {
            let y = higher + self.rows.last().map_or(self.base, |p| p.y + p.lower + size * 1.1);
            self.rows.push(TextRow { y, right: f64::NEG_INFINITY, higher, lower });
        }
        let row = &mut self.rows[r];
        row.right = row.right.max(x1);
        row.lower = row.lower.max(lower);
        row.y
    }
}

fn metronome_glyph(log: u8) -> &'static str {
    match log {
        0 => "metNoteDoubleWhole",
        1 => "metNoteWhole",
        2 => "metNoteHalfUp",
        3 => "metNoteQuarterUp",
        4 => "metNote8thUp",
        _ => "metNote16thUp",
    }
}

/// The frame of a registration and its padding left and right.
const REGISTRATION_STROKE: f64 = 0.12;
const REGISTRATION_PAD: f64 = 0.6;
/// The height of an octave line's 8 (Gould, p. 28).
const OCTAVE_SIGN: f64 = 1.5;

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
    if let Some(t) = &st.tab {
        return (t.strings.max(1) as f64 - 1.0) / 2.0 * t.line_spacing;
    }
    let ps = staff_line_positions(st.lines);
    ps.iter().map(|p| p.abs()).max().unwrap_or(0) as f64 / 2.0
}

/// The glyph of a time signature that is a symbol; none for a free meter
/// that shows nothing.
fn time_symbol_glyph(sym: TimeSymbol) -> Option<&'static str> {
    match sym {
        TimeSymbol::Common => Some("timeSigCommon"),
        TimeSymbol::Cut => Some("timeSigCutCommon"),
        TimeSymbol::X => Some("timeSigX"),
        TimeSymbol::Free => None,
    }
}

fn time_sig_width(t: &TimeSig) -> f64 {
    if let Some(sym) = t.symbol {
        return time_symbol_glyph(sym).map_or(0.0, |g| glyph(g).width());
    }
    let num = if t.groups.is_empty() { t.num.to_string() } else { t.groups.iter().map(|g| g.to_string()).collect::<Vec<_>>().join("+") };
    digits_width(&num).max(digits_width(&t.den.to_string()))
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
    s.chars().map(|d| if d == ':' { glyph("tupletColon").width() } else { glyph(&format!("tuplet{d}")).width() }).sum()
}

fn draw_tuplet_digits(c: &mut Canvas, s: &str, mut x: f64, y: f64, scale: f64) {
    for ch in s.chars() {
        let g = if ch == ':' { glyph("tupletColon") } else { glyph(&format!("tuplet{ch}")) };
        c.glyph_scaled(g.name, x, y, scale, scale);
        x += g.width() * scale;
    }
}

/// The glyph of a rhythm slash.
const SLASH_GLYPH: &str = "noteheadSlashHorizontalEnds";

/// Width of a number set in one family of digit glyphs (`tuplet`, `timeSig`).
fn digits_width_family(s: &str, family: &str) -> f64 {
    s.chars().map(|ch| glyph(&format!("{family}{ch}")).width()).sum()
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

fn dynamic_letter(ch: char) -> Option<&'static str> {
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
}

/// SMuFL's precomposed dynamics: their letters are designed to join (the
/// crossbars of `ff` meet), which separate letters set by their advances
/// do not.
const PRECOMPOSED_DYNAMICS: &[(&str, &str)] = &[
    ("pp", "dynamicPP"), ("ppp", "dynamicPPP"), ("pppp", "dynamicPPPP"), ("ppppp", "dynamicPPPPP"),
    ("pppppp", "dynamicPPPPPP"), ("mp", "dynamicMP"), ("mf", "dynamicMF"), ("pf", "dynamicPF"),
    ("ff", "dynamicFF"), ("fff", "dynamicFFF"), ("ffff", "dynamicFFFF"), ("fffff", "dynamicFFFFF"),
    ("ffffff", "dynamicFFFFFF"), ("fp", "dynamicFortePiano"), ("fz", "dynamicForzando"),
    ("sf", "dynamicSforzando1"), ("sfp", "dynamicSforzandoPiano"), ("sfpp", "dynamicSforzandoPianissimo"),
    ("sfz", "dynamicSforzato"), ("sfzp", "dynamicSforzatoPiano"), ("sffz", "dynamicSforzatoFF"),
    ("rf", "dynamicRinforzando1"), ("rfz", "dynamicRinforzando2"),
];

/// The glyphs of a dynamic and their x offsets, and its width. Runs of
/// letters are set with the music font's precomposed glyphs where it has
/// them (never Bravura's in another font), splitting the dynamic into as
/// few glyphs as it can and never between two `f`s when a split elsewhere
/// does as well. Letters that stay separate are set by their advances and
/// the font's kerning.
fn dynamic_layout(d: &str) -> (Vec<(&'static str, f64)>, f64) {
    let letters: Vec<char> = d.chars().filter(|c| dynamic_letter(*c).is_some()).collect();
    let n = letters.len();
    // best[i]: (cost, glyph, length) of the cheapest setting of letters[i..].
    let mut best: Vec<(u32, &'static str, usize)> = vec![(0, "", 0); n + 1];
    for i in (0..n).rev() {
        let mut options: Vec<(&'static str, usize)> = vec![(dynamic_letter(letters[i]).unwrap(), 1)];
        for (text, name) in PRECOMPOSED_DYNAMICS {
            let len = text.len();
            if i + len <= n && letters[i..i + len].iter().copied().eq(text.chars()) && crate::glyphs::has_own_glyph(name) {
                options.push((name, len));
            }
        }
        best[i] = options
            .into_iter()
            .map(|(name, len)| {
                // A split between two `f`s leaves a gap in their crossbars.
                let ff_split = i + len < n && letters[i + len - 1] == 'f' && letters[i + len] == 'f';
                (1 + 10 * u32::from(ff_split) + best[i + len].0, name, len)
            })
            .min_by_key(|o| o.0)
            .unwrap();
    }
    let (mut out, mut x, mut i) = (vec![], 0.0, 0);
    let mut prev: Option<char> = None;
    while i < n {
        let (_, name, len) = best[i];
        if let Some(p) = prev {
            x += crate::glyphs::dynamic_kerning(dynamic_letter(p).unwrap(), dynamic_letter(letters[i]).unwrap());
        }
        out.push((name, x));
        x += glyph(name).advance;
        prev = Some(letters[i + len - 1]);
        i += len;
    }
    (out, x)
}

fn dynamic_width(d: &str) -> f64 {
    dynamic_layout(d).1
}

/// A chord symbol or numeral with the width the host measured, drawn at `size`
/// staff spaces under the rules of `scope`. Its parts keep their shares of it.
fn fitted(mut d: ChordDrawn, size: f64, scope: u32) -> ChordDrawn {
    // (Readings under a numeral are not in its measured width.)
    let measured = Text::symbol(&d, size, scope).measured().filter(|_| d.width > 0.0 && !d.markup.starts_with("#cs-under"));
    if let Some(e) = measured {
        let k = e.width / (d.width * size);
        d.width *= k;
        d.root_width *= k;
        d.lead *= k;
    }
    d
}

/// The music font's glyphs that the chord symbols and numerals among `texts`
/// draw, and those that markup names (`#glyph("…")`), by name.
fn symbol_glyphs(texts: &[TextItem]) -> BTreeMap<String, InlineGlyphs> {
    let mut glyphs = BTreeMap::new();
    for t in texts.iter().filter(|t| t.markup && SymbolKind::is_role(t.role)) {
        for g in t.text.split("#cs-glyph(\"").skip(1).filter_map(|r| r.split('"').next()) {
            glyphs.entry(g.to_string()).or_insert_with(|| inline_glyph(g));
        }
    }
    for t in texts.iter().filter(|t| t.markup && !SymbolKind::is_role(t.role)) {
        for (_, g) in crate::render::markup_glyphs(&t.text) {
            if let Some(g) = crate::glyphs::GLYPH_NAMES.iter().find(|n| **n == g) {
                glyphs.entry(g.to_string()).or_insert_with(|| inline_glyph(g));
            }
        }
    }
    glyphs
}

/// A music font glyph as a small standalone SVG in staff spaces, for chord
/// symbols (`#cs-glyph("csymAccidentalFlat")`), which scale it to their size.
fn inline_glyph(name: &str) -> crate::render::InlineGlyphs {
    const PAD: f64 = 0.1;
    let g = glyph(name);
    let (left, right) = (g.bbox[0] - PAD, g.bbox[2] + PAD);
    let mut c = Canvas::new();
    c.glyph(name, -left, 0.0);
    let ascent = g.bbox[3].max(0.0) + PAD;
    let descent = (-g.bbox[1]).max(0.0) + PAD;
    let svg = c.to_svg(right - left, -ascent, ascent + descent, false, "");
    crate::render::InlineGlyphs { svg, width: g.advance, left, ink: right - left, ascent, descent }
}

/// A dynamic as a small standalone SVG, for `#p` in staff and system text.
fn inline_dynamic(d: &str, scale: f64) -> crate::render::InlineGlyphs {
    // Measure first: glyphs reach past their origin and advance (the tail
    // of a `p` hangs left), and the SVG must hold all of the ink.
    let mut probe = Canvas::new();
    let width = draw_dynamic(&mut probe, d, 0.0, 0.0, scale);
    // SMuFL bounding boxes are rounded, and the outline can reach a little
    // past them: pad the SVG so no edge of the ink is cut off.
    const PAD: f64 = 0.25;
    let (left, right) = (probe.min_x - PAD, probe.max_x + PAD);
    let mut c = Canvas::new();
    draw_dynamic(&mut c, d, -left, 0.0, scale);
    let ascent = (-probe.min_y).max(0.0) + PAD;
    let descent = probe.max_y.max(0.0) + PAD;
    let svg = c.to_svg(right - left, -ascent, ascent + descent, false, "");
    crate::render::InlineGlyphs { svg, width, left, ink: right - left, ascent, descent }
}

/// How the dynamic `d` of `e` is adjusted.
fn dynamic_tweak<'e>(e: &'e Event, d: &str) -> Option<&'e Tweak> {
    e.tweaks.iter().find(|t| matches!(t.0, Obj::Dynamic(n) if n == d)).map(|t| &t.1)
}

/// Dynamics side by side: the room of each with its texts, that of the texts
/// at either end, and how far to the left they all move.
struct DynamicRow {
    rooms: Vec<f64>,
    before: f64,
    after: f64,
    shift: f64,
}

/// The dynamics of an event as the spacing sees them: the room either side of
/// where the event is, whether texts are beside them, the least gap to the
/// next ones, and the room those need left of them if they start the next bar.
struct DynamicPlace {
    time: Frac,
    left: f64,
    right: f64,
    texts: bool,
    gap: f64,
    next_bar: Option<f64>,
}

/// The shortest a hairpin is beside texts on its line; where the texts leave
/// less, they go outside it.
const MIN_HAIRPIN: f64 = 2.5;

/// Room for a parenthesis beside a dynamic.
const DYNAMIC_PAREN: f64 = 0.6;

/// The width of the dynamic `d` of `e` as it is adjusted.
fn dynamic_room(e: &Event, d: &str) -> f64 {
    let own = dynamic_tweak(e, d);
    let parens = if own.is_some_and(|t| t.flag("parentheses") == Some(true)) { 2.0 * DYNAMIC_PAREN } else { 0.0 };
    (dynamic_width(d) + parens) * own.map_or(1.0, Tweak::size)
}

fn draw_dynamic(c: &mut Canvas, d: &str, x: f64, y: f64, scale: f64) -> f64 {
    let (glyphs, width) = dynamic_layout(d);
    for (g, gx) in glyphs {
        c.glyph_scaled(g, x + gx * scale, y, scale, scale);
    }
    x + width * scale
}

/// Prettify chord symbol text that Rastrum does not read as a chord
/// symbol: accidentals after roots become ♭ / ♯.
pub fn chord_text(s: &str) -> String {
    crate::chord_symbols::written(s)
}

/// When `e` is, for automatic beams: a tuplet's notes go by its start.
fn beam_time(v: &Voice, e: &Event) -> Frac {
    e.tuplet.map_or(e.time, |ti| v.events[v.tuplets[ti].first].time)
}

/// Split a beam under `#beamgroups(8: 6, 16: 4)` where it has notes of the
/// duration `log` or shorter: each of their groups gets a beam of its own,
/// and the longer notes between them stay together. So "a beam combines
/// similar notes on adjacent beats" (Ross, p. 92), and a beat divided into
/// more is beamed alone.
fn split_by_value(v: &Voice, bar: &Bar, bs: &crate::style::BeamStyle, g: Vec<usize>, log: u8, out: &mut Vec<Vec<usize>>) {
    let short = |i: &usize| v.events[*i].log >= log;
    if !g.iter().any(short) {
        out.push(trim_rests(v, &g));
        return;
    }
    let groups = &v.events[g[0]].beat_groups;
    let key = |i: usize| bar.beam_group_at(beam_time(v, &v.events[i]), bar.groups_of(groups, log, bs.sixteenths_by_beat));
    let mut longer: Vec<usize> = vec![];
    for cell in g.chunk_by(|&a, &b| key(a) == key(b)) {
        if cell.iter().any(short) {
            out.push(trim_rests(v, &std::mem::take(&mut longer)));
            split_by_value(v, bar, bs, cell.to_vec(), log + 1, out);
        } else {
            longer.extend(cell);
        }
    }
    out.push(trim_rests(v, &longer));
}

/// A beam neither starts nor ends with a rest.
fn trim_rests(v: &Voice, g: &[usize]) -> Vec<usize> {
    let note = |i: &usize| v.events[*i].kind == EvKind::Note;
    let first = g.iter().position(note).unwrap_or(g.len());
    let end = g.iter().rposition(note).map_or(first, |i| i + 1);
    g[first..end].to_vec()
}

/// Events of voice `vi` grouped under automatic and manual beams (each group
/// holds at least two notes). Shared with the accidental rules, which treat
/// beamed groups specially.
pub(crate) fn beam_event_groups(st: &Staff, vi: usize, bs: &crate::style::BeamStyle) -> Vec<Vec<usize>> {
    let v = &st.voices[vi];
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut cur: Vec<usize> = vec![];
    let mut manual = false;
    let mut cur_bar = usize::MAX;
    let mut cur_measure = usize::MAX;
    let mut prev_bar = usize::MAX;
    let mut cur_start = Frac::ZERO;
    let flush = |cur: &mut Vec<usize>, groups: &mut Vec<Vec<usize>>| {
        // Trailing rests never end a beam.
        while cur.last().map_or(false, |&i| v.events[i].kind != EvKind::Note) {
            cur.pop();
        }
        if cur.len() > 1 {
            groups.push(std::mem::take(cur));
        }
        cur.clear();
    };
    for (ei, e) in v.events.iter().enumerate() {
        // No beam crosses a system break inside a bar: a manual beam goes on
        // as a new one after it.
        let new_measure = e.measure != cur_measure && cur_measure != usize::MAX && e.bar == prev_bar;
        cur_measure = e.measure;
        // Nor any barline inside the bar.
        let start = st.stretch_start(e.bar, e.time);
        let new_measure = new_measure || start != cur_start && e.bar == prev_bar;
        cur_start = start;
        prev_bar = e.bar;
        if manual && new_measure {
            groups.push(std::mem::take(&mut cur));
        }
        if manual {
            cur.push(ei);
            if e.beam_end {
                manual = false;
                groups.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if e.bar != cur_bar || new_measure {
            flush(&mut cur, &mut groups);
            cur_bar = e.bar;
        }
        if e.beam_start {
            flush(&mut cur, &mut groups);
            cur = vec![ei];
            manual = !e.beam_end;
            continue;
        }
        let beamable = e.kind == EvKind::Note && e.log >= 4 && !e.no_beam && e.auto_beam && bs.auto;
        let rest_inside = bs.beam_over_rests && e.kind == EvKind::Rest && e.log >= 4 && !cur.is_empty();
        if !beamable && !rest_inside {
            flush(&mut cur, &mut groups);
            continue;
        }
        // Each tuplet gets its own beam unless asked otherwise.
        if let Some(&last) = cur.last() {
            let lt = v.events[last].tuplet;
            if lt != e.tuplet && (lt.is_some() || e.tuplet.is_some()) && !bs.join_tuplets {
                flush(&mut cur, &mut groups);
            }
        }
        if let Some(&last) = cur.last() {
            let p = &v.events[last];
            let bar = &st.bars[e.bar];
            // Between notes of different values, the groups of the longer.
            let log = p.log.min(e.log);
            let beat = |e: &Event| bar.beam_group_at(beam_time(v, e), bar.groups_of(&e.beat_groups, log, bs.sixteenths_by_beat));
            let same_tuplet = e.tuplet.is_some() && e.tuplet == p.tuplet;
            if !same_tuplet && beat(p) != beat(e) {
                flush(&mut cur, &mut groups);
            }
        }
        cur.push(ei);
    }
    flush(&mut cur, &mut groups);
    // In 4/4 & 2/2, sixteenths beam by quarter-beat: split half-bar groups.
    let mut out = vec![];
    for g in groups {
        let e0 = &v.events[g[0]];
        let bar = &st.bars[e0.bar];
        let has16 = g.iter().any(|&i| v.events[i].log >= 5);
        let is_manual = e0.beam_start;
        if !is_manual && !e0.beat_groups.by_value.is_empty() {
            split_by_value(v, bar, bs, g, 5, &mut out);
        } else if bs.sixteenths_by_beat && has16 && !is_manual && bar.time.groups.is_empty() && e0.beat_groups.base.is_empty() && bar.time.den <= 4 && e0.tuplet.is_none() {
            let q = Frac::new(1, 4);
            let mut sub: Vec<usize> = vec![];
            let mut last_beat = -1;
            for &i in &g {
                let beat = bar.offset(v.events[i].time).floor_div(q);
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
    out.into_iter().filter(|g| g.iter().filter(|&&i| v.events[i].kind == EvKind::Note).count() > 1).collect()
}

#[cfg(test)]
mod tests {
    use crate::{engrave, Options};

    /// Music with each object in its long form: `@` is where its options go.
    const OBJECTS: &[(&str, &str)] = &[
        ("dynamic", "c4 #dynamic(@)[p] d e f"),
        ("cresc", "c4 #cresc(@) d e f | g1-f"),
        ("dim", "c4 #dim(@) d e f | g1-p"),
        ("staccato", "c4 #staccato(@) d2."),
        ("tenuto", "c4 #tenuto(@) d2."),
        ("accent", "c4 #accent(@) d2."),
        ("marcato", "c4 #marcato(@) d2."),
        ("staccatissimo", "c4 #staccatissimo(@) d2."),
        ("fermata", "c4 #fermata(long, @) d2."),
        ("trill", "c4 #trill(flat, @) d2."),
        ("turn", "c4 #turn(@) d2."),
        ("mordent", "c4 #mordent(@) d2."),
        ("prall", "c4 #prall(@) d2."),
        ("upbow", "c4 #upbow(@) d2."),
        ("downbow", "c4 #downbow(@) d2."),
        ("bellows-open", "c4 #bellows-open(@) d2."),
        ("bellows-close", "c4 #bellows-close(@) d2."),
        ("retake", "c4 #retake(@) d2."),
        ("harmonic", "g4 #harmonic(@) d2."),
        ("open", "c4 #open(@) d2."),
        ("stopped", "c4 #stopped(@) d2."),
        ("snap", "c4 #snap(@) d2."),
        ("breath", "c4 #breath(@) d2."),
        ("caesura", "c4 #caesura(@) d2."),
        ("slide", "c4 #slide(@) g'2."),
        ("bend", "c4 #bend(1/2, @) g'2."),
        ("prebend", "c4 #prebend(1, @) g'2."),
        ("vibrato", "#vibrato(@)[ c4 d e f ]"),
        ("palm-mute", "#palm-mute(@)[ c4 d e f ]"),
        ("let-ring", "c4 #let-ring(@) r2."),
        ("markup", "c4 #text(@)[dolce] d2."),
        ("ped", "c4 #ped(@) d2 #pedup e4"),
        ("pedup", "c4 #ped d2 #pedup(@) e4"),
        ("line", "#line(@)[ c4 d e f ]"),
        ("vline", "<c e g>4 #vline(@) d2."),
        ("key", "#key(D, @) c1"),
        ("meter", "#meter(3/4, @) c2."),
        ("clef", "#clef(bass, @) c''1"),
        ("tempo", "#tempo(4=96, @)[Allegro] c1"),
        ("barline", "c1 #barline(double, @) c1"),
        ("bar-number", "c1 | #bar-number(show: true, @) c1"),
        ("mark", "#mark(@)[A] c1"),
        ("segno", "#segno(@) c1"),
        ("coda", "#coda(@) c1"),
        ("volta", "#volta(1, @) c1 :|"),
        ("bar-repeat", "c1 | #bar-repeat(@) | c1"),
        ("cue", "#cue(@oboe, @)[ R ]"),
        ("count", "#count(1, @)[ c1 | c1 ]"),
        ("slashes", "#slashes(@) | c1"),
        ("ottava", "#ottava(1, @) c''1 #ottava(0)"),
        ("8va", "#8va(@) c''1 #loco"),
        ("8vb", "#8vb(@) c1 #loco"),
        ("15ma", "#15ma(@) c''1 #loco"),
        ("stem", "#stem(@)[c4] d2."),
        ("note", "#note(@)[c4] d2."),
        ("rest", "#rest(@)[r4] d2."),
        ("accidental", "#accidental(@)[cs4] d2."),
        ("dots", "#dots(@)[c4.] d8 e2"),
        ("flag", "#flag(@)[c8] r r4 r2"),
        ("tie", "c2 #tie(@) c"),
        ("slur", "#slur(@)[ c4 d e f ]"),
        ("beam", "#beam(@)[ c8 d e f ] g2"),
        ("notehead", "#notehead(@)[c4] d2."),
        ("divisi", "#divisi(@)[ e1 ][ c1 ]"),
        ("grace", "#grace(@)[d16 e] c1"),
        ("acciaccatura", "#acciaccatura(@)[d8] c1"),
        ("appoggiatura", "#appoggiatura(@)[d8] c1"),
        ("tuplet", "#tuplet(3:2, @)[ c4 d e ] f2"),
        ("tuning", "#tuning(preset: drop-d, @) c1"),
        ("capo", "#capo(fret: 2, @) c1"),
        ("position", "#position(5, @) c1"),
        ("extension", "#extension(d, @) c1"),
        ("fingering", "c4 #finger(@)[1] d2."),
        ("fingering-diagram", "c4 #fingering-diagram(\"123 G# | 1\", @) d2."),
        ("rh", "c4 #rh(@) d2."),
        ("lh", "c4 #lh(@) d2."),
        ("hand", "c4 #hand(left, @) d2."),
        ("sul", "#sul(g, @)[ c1 ]"),
        ("barre", "#barre(5, @)[ c1 ]"),
        ("pedals", "#pedals(\"d cs bf | ef f g a\", @) d1"),
        ("levers", "#levers(\"fs5\", @) c1"),
        ("salzedo", "c4 #salzedo(thunder, @) d2."),
        ("registration", "#registration(sw: \"Oboe 8'\", @) c1"),
        ("manual", "#manual(sw, @) c1"),
        ("stops", "c4 #stops(add: \"Trumpet 8'\", @) d2."),
        ("stop-jamb", "#stop-jamb(sw: \"+Oboe 8'\", @) c1"),
        ("drawbars", "#drawbars(\"88 8000 000\", @) c1"),
        ("instrument-change", "r1 | #instrument-change(piccolo, @) c1"),
        ("chords", "#chords(@)[ C7 s2. ] c1"),
        ("chord-symbol", "#chords[ #chord-symbol(@)[C7] s2. ] c1"),
        ("numerals", "#numerals(@)[ bVI6 s2. ] c1"),
        ("numeral", "c1 #numeral(@)[bVI6]"),
        ("figured-bass", "#figured-bass(@)[ <b6 4+>4 <->2. ] c1"),
        ("figures", "c1 #figures(@)[b6 4+]"),
        ("lyrics", "c1 #lyrics(@)[ la ]"),
        ("lyric", "c1 #lyrics[ #lyric(@)[la] ]"),
        ("attacca", "c1 |. #attacca(@)"),
    ];

    /// `music` with `opts` for its object, engraved on an instrument that has
    /// it: the notation and its texts as one SVG.
    fn object_svg(music: &str, opts: &str) -> String {
        let part = ["bend(", "tuning", "capo", "position", "barre", "palm-mute"].iter().any(|c| music.contains(c));
        let id = match () {
            _ if part => "guitar",
            _ if music.contains("#pedals") || music.contains("#salzedo") => "harp",
            _ if music.contains("#levers") => "lever-harp",
            _ if music.contains("#drawbars") => "drawbar-organ",
            _ if ["registration", "manual", "stop"].iter().any(|c| music.contains(c)) => "organ",
            _ if music.contains("instrument-change") || music.contains("diagram") => "flute",
            _ if music.contains("lyric") => "soprano",
            _ if music.contains("extension") => "double-bass",
            _ => "violin",
        };
        let music = if opts.is_empty() {
            // These need an option: one that changes nothing.
            let idle = ["note", "rest", "accidental", "dots", "flag", "stem", "notehead"].map(|n| format!("#{n}(@)"));
            idle.iter().fold(music.to_string(), |m, i| m.replace(i, &i.replace('@', "dx: 0"))).replace(", @)", ")").replace("(@)", "()")
        } else {
            music.replace("@)", &format!("{opts})"))
        };
        let src = match () {
            _ if music.contains("#attacca") => format!("#movement[ #part(violin)[ {music} ] ] #movement[ #part(violin)[ c1 ] ]"),
            _ if music.contains("#cue") => format!("#set cues(in-score: true) #part(oboe)[ c1 ] #part(violin)[ {music} ]"),
            _ => format!("#part({id})[ {music} ]"),
        };
        let out = engrave(&src, &Options::default()).unwrap_or_else(|d| panic!("{music}: {d:?}"));
        assert!(out.diagnostics.is_empty(), "{music}: {:?}", out.diagnostics);
        out.to_combined_svg(4.0, 10.0)
    }

    /// The stem directions of a score's first staff, voice by voice: `u`, `d`.
    fn stem_dirs(src: &str) -> String {
        use crate::{layout::spacing_tests, model::Dir};
        let out = engrave(src, &Options::default()).unwrap_or_else(|d| panic!("{src}: {d:?}"));
        assert!(out.diagnostics.is_empty(), "{src}: {:?}", out.diagnostics);
        let word = |d: &Option<Dir>| match d {
            Some(Dir::Up) => 'u',
            Some(Dir::Down) => 'd',
            None => '-',
        };
        spacing_tests::STEMS.with(|x| x.borrow()[0].iter().map(|v| v.iter().map(word).collect::<String>()).collect::<Vec<_>>().join(" "))
    }

    /// The texts of a role, with their left and right ends and their height,
    /// by system.
    fn beside(src: &str, role: &str) -> Vec<Vec<(String, f64, f64, f64)>> {
        let out = engrave(src, &Options { width: Some(160.0), ..Default::default() }).unwrap_or_else(|d| panic!("{src}: {d:?}"));
        let ends = |t: &crate::render::TextItem| {
            let w = crate::render::text_width(&crate::render::markup_plain(&t.text), t.size, false);
            let x = match t.anchor {
                "start" => t.x,
                "end" => t.x - w,
                _ => t.x - w / 2.0,
            };
            (t.text.clone(), x, x + w, t.y)
        };
        out.systems.iter().map(|s| s.texts.iter().filter(|t| t.role == role).map(ends).collect()).collect()
    }

    #[test]
    fn texts_go_round_a_dynamic() {
        use crate::render::Drawn;
        let boxes = |src: &str| -> Vec<[f64; 4]> {
            let out = engrave(src, &Options::default()).unwrap();
            out.systems[0].links.iter().filter(|l| matches!(l.what, Drawn::Dynamic(_) | Drawn::Hairpin(_))).map(|l| l.bbox).collect()
        };
        let src = "#part(violin)[ c4 d #dynamic(before: \"più\", after: [_dolce_])[p] e f ]";
        let t = &beside(src, "dynamics")[0];
        assert_eq!(t.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["più", "_dolce_"]);
        assert!(t[0].2 < t[1].1 && t[0].3 == t[1].3, "{t:?}");
        // The dynamic stays centred on its note, and a hairpin starts after the text.
        let plain = boxes("#part(violin)[ c4 #p #< d e f-! ]");
        let after = boxes("#part(violin)[ c4 #dynamic(after: \"dolce\")[p] #< d e f-! ]");
        assert_eq!(plain[0][0], after[0][0]);
        assert!(after[1][0] > after[0][2] && after[1][0] > plain[1][0] + 2.0, "{plain:?} {after:?}");
        // At the end of a system it moves to the left.
        let out = engrave("#part(violin)[ c4 d e f #dynamic(after: \"possibile sempre\")[pp] ]", &Options::default()).unwrap();
        let end = out.systems[0].links.iter().find(|l| matches!(l.what, Drawn::Dynamic(_))).unwrap().bbox[2];
        assert!(end <= out.systems[0].width + 0.1, "{end} {}", out.systems[0].width);
    }

    #[test]
    fn texts_along_spanners() {
        let long = |m: &str| format!("#part(violin)[ {m} d e f | c1 | c | c | c-! ]");
        // Outside a hairpin, below it below the staff; or in gaps in it.
        let along = "along: (25%: \"poco\", 75%: [*molto*])";
        let lines = |o: &str| {
            let out = engrave(&long(&format!("c4 #dynamic({o})[<]")), &Options::default()).unwrap();
            out.systems[0].svg.matches("<line").count() + out.systems[0].svg.matches("<path").count()
        };
        let out = &beside(&long(&format!("c4 #dynamic({along})[<]")), "dynamics")[0];
        let gaps = &beside(&long(&format!("c4 #dynamic({along}, text-position: inline)[<]")), "dynamics")[0];
        assert_eq!(out.len(), 2);
        assert!(out[0].1 < out[1].1 && out[0].3 > gaps[0].3 + 0.5, "{out:?} {gaps:?}");
        assert!(lines("text-position: inline, along: \"x\"") > lines("along: \"x\""));
        // Before and after it on its line, or outside where it is too short.
        let y = |o: &str| beside(&format!("#part(violin)[ c4 #dynamic({o})[<] d-! e f ]"), "dynamics")[0][0].3;
        assert!(y("before: \"poco a poco\"") > beside(&long("c4 #dynamic(before: \"poco\")[<]"), "dynamics")[0][0].3 + 0.5);
        // The same options everywhere.
        for (m, role) in [
            ("#cresc(@)[ c4 d e f | g a b c ]".replace("[ c4", " c4").replace(" ]", ""), "cresc"),
            ("#line(@)[ c4 d e f | g a b c ]".into(), "line"),
            ("#line(attach: notes, @)[ c4 d e f | g a b c ]".into(), "line"),
            ("#sul(g, @)[ c4 d e f | g a b c ]".into(), "sul"),
            ("#vibrato(@)[ c4 d e f | g a b c ]".into(), "line"),
            ("#ottava(1, @) c'4 d e f | g a b c #ottava(0)".into(), "ottava"),
        ] {
            let m = m.replace("#cresc(@) c4", "c4 #cresc(@)").replace('@', "before: \"b\", after: \"a\", along: (40%: \"m\", 60%: \"n\")");
            let t = &beside(&format!("#part(violin)[ {m} | c,1-! ]"), role)[0];
            let x = |s: &str| t.iter().find(|t| t.0 == s || s == "b" && t.0.starts_with("b ")).unwrap_or_else(|| panic!("{m}: {s} {t:?}")).1;
            assert!(x("b") < x("m") && x("m") < x("n") && x("n") < x("a"), "{m}: {t:?}");
        }
        // Across a system break a text stays with its music.
        let t = beside("#part(violin)[ c4 #dynamic(along: (10%: \"one\", 90%: \"two\"), before: \"b\", after: \"a\")[<] d e f | #break g a b c | c1-! ]", "dynamics");
        let names = |k: usize| t[k].iter().map(|t| t.0.as_str()).collect::<Vec<_>>();
        assert!(names(0).contains(&"one") && names(0).contains(&"b") && names(1).contains(&"two") && names(1).contains(&"a"), "{t:?}");
        assert_eq!(names(0).len() + names(1).len(), 4);
    }

    #[test]
    fn texts_beside_other_objects() {
        let all = "before: \"b\", after: \"a\", along: (40%: \"m\", 60%: \"n\")";
        let of = |music: &str, role: &str| beside(&format!("#part(violin)[ {} ]", music.replace('@', all)), role);
        // In order from left to right.
        for (m, role) in [
            ("#slur(@)[ c'4 d e f | g a b c ] | c1", "expression"),
            ("#slur(placement: below, @)[ c'4 d e f | g a b c ] | c1", "expression"),
            ("c4 #slide(@) g'2. | c,1", "slide"),
            ("#count(1, parentheses: false, @)[ c1 | c | c | c ]", "count"),
            ("|: #volta(1, @) c1 | c :| c", "volta"),
        ] {
            let t = &of(m, role)[0];
            let at = |s: &str| t.iter().find(|t| t.0 == s).unwrap_or_else(|| panic!("{m}: {s} {t:?}"));
            for w in ["b", "m", "n", "a"].windows(2) {
                assert!(at(w[0]).2 <= at(w[1]).1, "{m}: {t:?}");
            }
        }
        // Outside the slur, whose middle is the furthest from the staff.
        let t = &of("#slur(@)[ c'4 c c c | c c c c ]", "expression")[0];
        let y = |s: &str| t.iter().find(|t| t.0 == s).unwrap().3;
        assert!(y("m") < y("b") && y("n") < y("a"), "{t:?}");
        // A vertical line has them above, below and at its side.
        let t = &of("<c g' e'>1 #vline(@)", "line")[0];
        let at = |s: &str| t.iter().find(|t| t.0 == s).unwrap();
        assert!(at("b").3 < at("m").3 && at("m").3 < at("n").3 && at("n").3 < at("a").3, "{t:?}");
        assert!(at("m").2 < at("b").2, "{t:?}");
        // Beside the sign of a pedal, and on the way to where it comes up.
        let t = &of("c4 #ped(@) d e f | g a b c #pedup", "expression")[0];
        let at = |s: &str| t.iter().find(|t| t.0 == s).unwrap();
        assert!(at("b").2 < at("a").1 && at("a").2 < at("m").1 && at("m").2 < at("n").1, "{t:?}");
        // What is along a pedal stays with its music at a system break.
        let t = of("c4 #ped(@) d e f | #break g a b c #pedup", "expression");
        assert!(t[0].iter().any(|t| t.0 == "m") && t[1].iter().any(|t| t.0 == "n"), "{t:?}");
        // A slide from or to nowhere has one text.
        assert_eq!(of("c4 #slide(out: down, after: \"fall\") d2.", "slide")[0].len(), 1);
        let d = engrave("#part(violin)[ c4 #slide(in: below, after: \"x\") ]", &Options::default()).unwrap_err();
        assert!(d[0].message.contains("takes no `after:`"), "{d:?}");
    }

    #[test]
    fn notes_make_room_for_texts_beside_dynamics() {
        use crate::render::Drawn;
        let dynamics = |src: &str| -> Vec<[f64; 4]> {
            let out = engrave(src, &Options::default()).unwrap();
            out.systems[0].links.iter().filter(|l| matches!(l.what, Drawn::Dynamic(_))).map(|l| l.bbox).collect()
        };
        let t = dynamics("#part(violin)[ c'8-p\"dolce\" d-f e-\"più\"p f g a b c-p\"semplice\" | c-\"molto\"f c c c c2 ]");
        for w in t.windows(2) {
            assert!(w[1][0] >= w[0][2] + 0.2, "{t:?}");
        }
        // A hairpin between the texts stays, also over a barline.
        let out = engrave("#part(violin)[ d'2-mf\"espr.\"< e | f1-\"molto\"f |. ]", &Options::default()).unwrap();
        let hairpin = out.systems[0].links.iter().find(|l| matches!(l.what, Drawn::Hairpin(_))).expect("the hairpin is drawn");
        assert!(hairpin.bbox[2] - hairpin.bbox[0] >= 2.0, "{:?}", hairpin.bbox);
        // None is pushed from its note.
        let out = engrave("#part(violin)[ c'8-p\"dolce\" d-f e f g2 ]", &Options::default()).unwrap();
        let links = &out.systems[0].links;
        let mid = |w: fn(&Drawn) -> bool, k: usize| links.iter().filter(|l| w(&l.what)).nth(k).map(|l| (l.bbox[0] + l.bbox[2]) / 2.0).unwrap();
        let (note, f) = (mid(|d| matches!(d, Drawn::Event), 1), mid(|d| matches!(d, Drawn::Dynamic(_)), 1));
        assert!((note - f).abs() < 1.0, "{note} {f}");
    }

    #[test]
    fn line_types_of_ones_own() {
        let own = |def: &str, music: &str| engrave(&format!("#let own = {def}\n#part(violin)[ {music} ]"), &Options::default()).unwrap().systems[0].svg.clone();
        let plain = |music: &str| engrave(&format!("#part(violin)[ {music} ]"), &Options::default()).unwrap().systems[0].svg.clone();
        for (def, with, without) in [
            ("line.with(zigzag, text: \"press.\")", "#own[ c4 d e f ]", "#line(zigzag, text: \"press.\")[ c4 d e f ]"),
            ("line.with(zigzag, text: \"press.\")", "#own(text: \"more\")[ c4 d e f ]", "#line(zigzag, text: \"more\")[ c4 d e f ]"),
            ("line.with(dashed)", "c4 #own d e #endline f", "c4 #line(dashed) d e #endline f"),
            ("line.with(glyph: \"wiggleSawtooth\")", "#own(dotted)[ c4 d e f ]", "#line(dotted)[ c4 d e f ]"),
            ("vline.with(end: hook)", "<c e>1 #own", "<c e>1 #vline(end: hook)"),
            ("cresc.with(hairpin, dashed)", "c4 #own d e-! f", "c4 #cresc(hairpin, dashed) d e-! f"),
        ] {
            let strip = |s: String| s.lines().filter(|l| !l.contains("data-")).collect::<String>();
            assert_eq!(strip(own(def, with)), strip(plain(without)), "{def} {with}");
        }
        for bad in ["#let own = slur.with(dashed)\n", "#part(violin)[ #line(glyph: \"nonsense\")[ c4 d ] ]", "#part(violin)[ c4^#markup[#glyph(\"nonsense\")] ]"] {
            assert!(engrave(bad, &Options::default()).is_err(), "{bad}");
        }
    }

    #[test]
    fn lines_repeat_and_spread_their_texts() {
        let music = "[ c4 d e f | g a b c | c1 | c ]";
        let t = &beside(&format!("#part(violin)[ #line(repeat: \"x\", repeat-gap: 4){music} ]"), "line")[0];
        assert!(t.iter().filter(|t| t.0 == "x").count() > 3, "{t:?}");
        let t = &beside(&format!("#part(violin)[ #line(none, spread: \"poco a poco\"){music} ]"), "line")[0];
        assert_eq!(t.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["poco", "a", "poco"]);
    }

    /// `#note(stem: …)[…]` and `#set note(stem: …)`, in music and for the
    /// whole score.
    #[test]
    fn stem_directions_are_set_on_notes() {
        for (src, want) in [
            ("#part(flute)[ c,4 d' #note(stem: down)[ c, ] c ]", "uddu"),
            ("#part(flute)[ c,4 #set note(stem: down) c c #set note(stem: auto) c ]", "uddu"),
            // (The group's own name too.)
            ("#part(flute)[ c,4 #set notes(stem: down) c c c ]", "uddd"),
            ("#set note(stem: down)\n#part(flute)[ c,4 c #note(stem: auto)[c] #set note(stem: auto) c ]", "dduu"),
            ("#set engraving(note: (stem: down))\n#part(flute)[ c,4 c c c ]", "dddd"),
            // The innermost says.
            ("#part(flute)[ #note(stem: down)[ c,4 #note(stem: up, color: red)[c] #note(color: red)[c] ] c ]", "dudu"),
            // To the end of the block; a beam goes one way.
            ("#part(flute)[ #tuplet(3:2)[ #set note(stem: down) c,8 d e ] c8 d c2 ]", "ddduuu"),
            // Voices go their own way, unless the rule is in one of them.
            ("#set note(stem: down)\n#part(flute)[ #voices[ e,4 f ][ c4 d ] c2 ]", "uud dd"),
            ("#part(flute)[ #set note(stem: down) #voices[ e,4 f ][ c4 d ] c2 ]", "uud dd"),
            ("#part(flute)[ #set note(stem: down) #voices[ #set noteheads(color: red) e,4 f ][ c4 d ] c2 ]", "uud dd"),
            ("#part(flute)[ #voices[ e,4 f ][ #set note(stem: up) c4 d ] c2 ]", "uuu uu"),
            // One voice alone follows it.
            ("#part(flute)[ #set note(stem: down) #voices[ c,4 d ][ s2 ] c2 ]", "ddd"),
            // Tab staves have their own setting for the score.
            ("#set note(stem: down)\n#part(guitar)[ #tab(show: tab) c4 #set note(stem: down) c c2 ]", "udd"),
        ] {
            let got = stem_dirs(src);
            assert_eq!(got.split(' ').filter(|v| v.contains(['u', 'd'])).collect::<Vec<_>>().join(" "), want, "{src}");
        }
    }

    /// Voices keep their stems to the end of a bar in which both have
    /// something, as far as their `#voices` block goes.
    #[test]
    fn voices_keep_their_stems_for_the_whole_bar() {
        for (music, want) in [
            // The lower voice stops, pauses, starts late.
            ("#voices[ d'4 e f g ][ g4 s2. ]", "uuuu d"),
            ("#voices[ d'4 e f g ][ g4 s a s ]", "uuuu dd"),
            ("#voices[ d'4 e f g ][ s2. g4 ]", "uuuu d"),
            // The lower voice alone keeps its own.
            ("#voices[ d'4 s2. ][ c4 d e f ]", "u dddd"),
            // Bars with one voice have normal stems.
            ("#voices[ d'4 e f g | d e f g ][ g4 s2. | s1 ]", "uuuudddd d"),
            // The end of the block ends its voices, in the middle of the bar too.
            ("d'4 #voices[ e f ][ g4 s ] d", "duud d"),
            ("#voices[ d'4 e ][ g4 s ] #voices[ d e ][ s2 ]", "uudd d"),
            // So does a repeat in the bar, but not a system break.
            ("#voices[ d'4 e f :|: g ][ s2. g4 ]", "dddu d"),
            ("#voices[ d'4 e f #break g ][ s2. g4 ]", "uuuu d"),
            // A beam goes one way, and a rule in the voice wins.
            ("#voices[ d'8 e f g d e f g ][ g4 s2. ]", "uuuuuuuu d"),
            ("#voices[ d'4 e #set note(stem: down) f g ][ g4 s2. ]", "uudd d"),
            ("#divisi(mode: voices)[ d'4 e f g ][ g4 s2. ]", "uuuu d"),
        ] {
            let got = stem_dirs(&format!("#part(flute)[ {music} ]"));
            assert_eq!(got.replace('-', "").split_whitespace().collect::<Vec<_>>().join(" "), want, "{music}");
        }
        // A rest that nothing sounds with stands for both.
        assert_eq!(voice_rests("#voices[ d'4 r e f ][ g4 s2. ]"), [("restQuarter", 0)]);
    }

    /// Every object takes the options they share, and they show.
    #[test]
    fn every_object_can_be_adjusted() {
        let mut wrong = vec![];
        // (A hairpin, written with the command of a dynamic.)
        let hairpin = "c4 #dynamic(@)[<] d e f-f";
        assert!(object_svg(hairpin, "color: rgb(\"#12ab34\"), opacity: 37%").contains(r#"opacity="0.37""#));
        for c in crate::commands::COMMANDS.iter().filter(|c| c.object) {
            let Some((name, music)) = OBJECTS.iter().find(|o| c.names.contains(&o.0)) else {
                wrong.push(format!("`#{}` takes options but is not in the test's list", c.name()));
                continue;
            };
            let plain = object_svg(music, "");
            let svg = object_svg(music, "color: rgb(\"#12ab34\"), opacity: 37%");
            for shown in ["#12ab34", r#"opacity="0.37""#] {
                if plain.contains(shown) || !svg.contains(shown) {
                    wrong.push(format!("{name}: {shown}"));
                }
            }
            for opts in ["scale: 1.5", "scale: (x: 0.5)", "dx: 1", "dy: -1", "rotate: 20deg", "skew: 10deg", "origin: left + bottom, rotate: 20deg", "hide: true"] {
                // A beam always reaches its first and last stem.
                if object_svg(music, opts) == plain && (*name, opts) != ("beam", "scale: (x: 0.5)") {
                    wrong.push(format!("{name}: {opts} changes nothing"));
                }
            }
            if object_svg(music, "scale: 1, dx: 0, rotate: 0deg, opacity: 100%, hide: false") != plain {
                wrong.push(format!("{name}: options that change nothing"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn registrations_stand_above_the_system_or_their_staff() {
        let organ = |cmd: &str| format!("#part(organ)[ #staff[ {cmd} b'4 b b b ] #staff[ r1 ] #staff[ r1 ] ]");
        let reg = "#registration(sw: \"Oboe 8'\", ped: \"Subbass 16'\", @)";
        // Its place, and that of the tempo mark.
        let at = |src: &str| {
            let t = texts(&format!("#tempo[Lento] {src}"), &Options::default());
            let of = |role: &str| t.iter().find(|t| t.role == role).map(|t| (t.x, t.y)).unwrap();
            (of("registration"), of("tempo"))
        };
        let (r, t) = at(&organ(&reg.replace(", @", "")));
        assert!((r.0 - t.0).abs() < 1e-6 && r.1 < t.1 - 2.0, "the opening one is over the tempo: {r:?} {t:?}");
        let (r, t) = at(&organ(&reg.replace('@', "placement: staff")));
        assert!(r.0 > t.0 + 1.0, "at its note: {r:?} {t:?}");
        // In an ensemble it is the organ's own, unless it is said to go above.
        let flute = "#part(flute)[ c''1 ] ";
        let (r, t) = at(&format!("{flute}{}", organ(&reg.replace(", @", ""))));
        assert!(r.1 > t.1, "above the organ, under the flute: {r:?} {t:?}");
        let (r, t) = at(&format!("{flute}{}", organ(&reg.replace('@', "placement: system"))));
        assert!(r.1 < t.1, "above the flute: {r:?} {t:?}");
    }

    #[test]
    fn a_registration_is_framed_as_one_block() {
        let src = "#set registration(enclosure: box) #part(organ)[ #staff[ #registration(sw: \"Oboe 8'\", ped: \"Subbass 16'\") b'1 ] #staff[ r1 ] #staff[ r1 ] ]";
        let t = texts(src, &Options::default());
        let r: Vec<_> = t.iter().filter(|t| t.role == "registration").collect();
        assert_eq!(r.len(), 1);
        let [_, top, _, bottom] = r[0].enclosure.as_ref().unwrap().rect;
        assert!(bottom - top > 2.0 * crate::render::LINE_PITCH * r[0].size, "it holds both lines");
    }

    #[test]
    fn fingering_diagrams_stand_clear_of_the_notes() {
        // `@` has no shape, so its name shows where the diagram is.
        let keys = |src: &str| -> Vec<(String, f64, f64)> { texts(src, &Options::default()).into_iter().filter(|t| t.role == "fingering-diagram").map(|t| (t.text, t.x, t.y)).collect() };
        // Above the staff and in one line, whatever the height of the notes.
        let two = "#part(oboe)[ g'2-#fingering-diagram(\"1 @\") c''-#fingering-diagram(\"1 @\") ]";
        let k = keys(two);
        assert_eq!(k.len(), 2);
        assert!(k[0].2 < -2.0 && k[0].2 == k[1].2, "{k:?}");
        assert!(keys(&two.replace("-#", "_#"))[0].2 > 2.0);
        // The lower of two voices has its own below.
        let k = keys("#part(oboe)[ #voices[ c''1-#fingering-diagram(\"1 @\") ][ g'1-#fingering-diagram(\"1 %\") ] ]");
        assert!(k.iter().all(|t| (t.0 == "%") == (t.2 > 0.0)), "{k:?}");
        // Along the staff they need more room, which the notes make.
        let gap = |direction: &str| {
            let k = keys(&format!("#set fingering-diagram(direction: {direction}) #part(flute)[ c''8-#fingering-diagram(\"1 | @\") c''-#fingering-diagram(\"1 | @\") r4 r2 ]"));
            k[1].1 - k[0].1
        };
        assert!(gap("horizontal") > gap("vertical") + 3.0);
        assert!(gap("horizontal") > 9.0);
        assert!(keys(&format!("#show fingering-diagram: none\n{two}")).is_empty());
    }

    #[test]
    fn keys_of_fingering_diagrams_are_drawn() {
        let ink = |src: &str| {
            let s = &engrave(src, &Options::default()).unwrap().systems[0].svg;
            (s.matches("<polygon").count(), s.matches("<ellipse").count())
        };
        let none = ink("#part(oboe)[ d'1 ]");
        // The holes, and the group of the key that is pressed.
        let d = ink("#part(oboe)[ d'1-#fingering-diagram(\"123 | 123\") ]");
        assert_eq!((d.0 - none.0, d.1 - none.1), (0, 6));
        let d = ink("#part(oboe)[ d'1-#fingering-diagram(\"123 | 123 C\") ]");
        assert_eq!((d.0 - none.0, d.1 - none.1), (3, 6));
        // Without a text it is the basic fingering of the note as the player
        // reads it, whatever the score is written at.
        assert_eq!(ink("#part(clarinet)[ g'1-#fingering-diagram ]"), ink("#part(clarinet)[ g'1-#fingering-diagram(\"RT 12- | ---\") ]"));
        // A note out of the usual range has none.
        assert!(engrave("#part(flute)[ c'''1-#fingering-diagram ]", &Options::default()).is_err());
    }

    #[test]
    fn wide_fingerings_clear_the_accidental() {
        // The heights of the two fingerings `t` of the bar.
        let y = |src: &str, t: &str| {
            let e = engrave(src, &Options::default()).unwrap();
            let ys: Vec<f64> = e.systems[0].texts.iter().filter(|x| x.text == t).map(|x| x.y).collect();
            assert_eq!(ys.len(), 2);
            (ys[0], ys[1])
        };
        // `x2` goes over the sharp; a narrow digit stays close to the note.
        let (plain, sharp) = y("#part(cello)[ f4^x2 fs^x2 r2 ]", "x2");
        assert!(sharp < plain - 0.3, "{plain} {sharp}");
        let (plain, sharp) = y("#part(cello)[ f4^2 fs^2 r2 ]", "2");
        assert_eq!(plain, sharp);
    }

    /// The slanted lines of `src` with its digits, as (x1, y1, x2, y2).
    fn shift_lines(src: &str) -> Vec<[f64; 4]> {
        let svg = engrave(src, &Options::default()).unwrap().systems.iter().map(|s| s.svg.clone()).collect::<String>();
        let num = |t: &str, k: &str| t.split(&format!(" {k}=\"")).nth(1).and_then(|v| v.split('"').next()?.parse::<f64>().ok());
        let lines = svg.split("<line").skip(1).filter_map(|t| Some([num(t, "x1")?, num(t, "y1")?, num(t, "x2")?, num(t, "y2")?]));
        lines.filter(|l| l[0] != l[2] && l[1] != l[3]).collect()
    }

    #[test]
    fn shift_lines_lean_the_way_the_pitch_goes() {
        let len = |l: &[f64; 4]| l[2] - l[0];
        // Far apart, a short line before the finger; `line` makes it reach.
        let up = "#part(violin)[ d1-1 g-/1 ]";
        let l = shift_lines(up);
        assert_eq!(l.len(), 1);
        assert!(l[0][1] > l[0][3] && (len(&l[0]) - 1.1).abs() < 0.01, "{l:?}");
        assert!(len(&shift_lines(&format!("#set fingering(shift: line) {up}"))[0]) > 4.0);
        let down = shift_lines("#part(violin)[ g'4-1 d-/1 r2 ]");
        assert!(down[0][1] < down[0][3], "{down:?}");
        // Near, it joins the two fingerings.
        let near = "#part(violin)[ d16-1 e-/1 f g r4 r2 ]";
        let joined = shift_lines(near);
        assert_eq!(joined.len(), 1);
        assert!((len(&joined[0]) - 1.1).abs() > 0.01 && len(&joined[0]) <= 4.5, "{joined:?}");
        assert!((len(&shift_lines(&format!("#set fingering(shift: short) {near}"))[0]) - 1.1).abs() < 0.01);
        // One for each finger of a chord that has it, and a guide finger of a
        // guitar goes by the last note that it played.
        assert_eq!(shift_lines("#part(guitar)[ <e c'>4-12 <g ef'>-/1/2 <a f'>-1/2 r ]").len(), 3);
        let guide = shift_lines("#part(guitar)[ a'4-1 c,-3 d-/1 r ]");
        assert!(guide[0][1] < guide[0][3], "{guide:?}");
        assert!(shift_lines(&format!("#show fingering: none\n{up}")).is_empty());
        assert!(engrave("#part(violin)[ c4-1/3 r r2 ]", &Options::default()).is_err(), "not inside a substitution");
    }

    #[test]
    fn stop_jamb_knobs() {
        let discs = |opts: &str| {
            let src = format!("{opts} #part(organ)[ #staff[ #stop-jamb(sw: \"+Oboe 8', Flute 8', Mixture\", gt: \"+Trumpet 8'\") b'1 ] #staff[ r1 ] #staff[ r1 ] ]");
            let out = engrave(&src, &Options::default()).unwrap();
            let names: Vec<(String, f64)> = out.systems[0].texts.iter().filter(|t| t.role == "stop-jamb").map(|t| (t.text.clone(), t.x)).collect();
            (out.systems[0].svg.matches("<ellipse").count(), names)
        };
        let x = |n: &[(String, f64)], s: &str| n.iter().find(|t| t.0 == s).unwrap().1;
        let (knobs, n) = discs("");
        assert_eq!(knobs, 4);
        assert!(x(&n, "Sw.") < x(&n, "Gt."));
        assert!((x(&n, "Oboe 8′") - x(&n, "Mixture")).abs() < 1e-6);
        let (_, n) = discs("#set stop-jamb(left: \"gt\", right: \"\", rows: 2)");
        assert!(x(&n, "Gt.") < x(&n, "Sw."), "a division on neither side goes last");
        assert!(x(&n, "Mixture") > x(&n, "Oboe 8′") + 1.0, "a second column");
    }

    /// The y (up is negative) of the first `glyph` drawn, from the middle line.
    fn glyph_y(src: &str, glyph: &str) -> f64 {
        let out = engrave(src, &Options::default()).unwrap_or_else(|d| panic!("{d:?}"));
        let sys = &out.systems[0];
        let tag = sys.svg.split("<use").find(|t| t.contains(&format!("#g-{glyph}\""))).unwrap_or_else(|| panic!("{glyph}: {}", sys.svg));
        let y = match tag.split_once("translate(") {
            Some((_, at)) => at.split([' ', ')']).nth(1),
            None => tag.split_once(" y=\"").unwrap().1.split('"').next(),
        };
        y.unwrap().parse::<f64>().unwrap() - sys.staves[0]
    }

    #[test]
    fn options_of_one_mark() {
        let bar = |m: &str| format!("#part(violin)[ {m} ]");
        // The side of the staff.
        assert!(glyph_y(&bar("c'4 #accent(placement: above) d2."), "articAccentAbove") < -2.0);
        assert!(glyph_y(&bar("c'4 #prall(placement: below) d2."), "ornamentShortTrill") > 2.0);
        assert!(glyph_y(&bar("c'4 #dynamic(placement: above)[p] d2."), "dynamicPiano") < -2.0);
        // Signs and accidentals.
        glyph_y(&bar("c4 #fermata(long) d2."), "fermataLongAbove");
        glyph_y(&bar("c4 #mordent(lower: sharp) d2."), "accidentalSharp");
        glyph_y(&bar("#accidental(brackets: true)[cs4] d2."), "accidentalBracketLeft");
        // A bar number of its own.
        let numbers = |m: &str| texts(&bar(m), &Options::default()).iter().filter(|t| t.role == "measure-number").map(|t| t.text.clone()).collect::<Vec<_>>();
        assert_eq!(numbers("c1 | #bar-number(show: true) d1 | e1"), ["2"]);
        assert!(numbers("c1 | d1 | e1").is_empty());
        // The long form without options is the short one.
        for (long, short) in [("c4 #dynamic(@)[p] d2.", "c4-p d2."), ("c4 #dynamic(@)[<] d2.-f", "c4-< d2.-f"), ("c4 #accent(@) d2.", "c4> d2."), ("c2 #tie(@) c", "c2~ c"), ("#slur(@)[ c4 d e2 ]", "c4( d e2)"), ("#beam(@)[ c8 d e f ] g2", "[c8 d e f] g2"), ("c1 #barline(double, @) c1", "c1 || c1"), ("c1 #barline(double, @) | c1", "c1 || c1")] {
            assert_eq!(object_svg(long, "dx: 0"), object_svg(short, ""), "{long}");
        }
        // In a chord too, where its options are for one note's tie.
        assert_eq!(object_svg("<c e #tie(@) g>2 <c e g>", "dx: 0"), object_svg("<c e~ g>2 <c e g>", ""));
        for (m, n) in [("<c e #tie(@) g~>2 <c e g>", 1), ("<c e g>2 #tie(@) <c e g>", 3)] {
            assert_eq!(object_svg(m, "color: rgb(\"#12ab34\")").matches("<g fill=\"#12ab34\"").count(), n, "{m}");
        }
        // A plain barline after one with options adds nothing.
        let red = "color: rgb(\"#12ab34\")";
        assert_eq!(object_svg("c1 #barline(double, @) | c1", red), object_svg("c1 #barline(double, @) c1", red));
        // Options with content reach every note in it.
        let svg = object_svg("#accent(@)[ c4 d e f ]", "color: rgb(\"#12ab34\")");
        assert_eq!(svg.matches("<g fill=\"#12ab34\"").count(), 4, "{svg}");
    }

    fn attacca_is_markup(t: &[crate::render::TextItem]) -> bool {
        t.iter().any(|i| i.text == "attacca" && i.markup)
    }

    /// The texts of the first system, with y relative to its first staff's middle line.
    fn texts(src: &str, opts: &Options) -> Vec<crate::render::TextItem> {
        let out = engrave(src, opts).unwrap_or_else(|d| panic!("{d:?}"));
        let sys = &out.systems[0];
        sys.texts.iter().cloned().map(|mut t| { t.y -= sys.staves[0]; t }).collect()
    }

    /// The rests drawn for `#voices` on a violin staff: how they are written
    /// and where (half-spaces above the middle line), left to right.
    fn voice_rests(music: &str) -> Vec<(&'static str, i32)> {
        voice_rests_with("", music)
    }

    /// The same, with settings at the top of the file.
    fn voice_rests_with(set: &str, music: &str) -> Vec<(&'static str, i32)> {
        let src = format!("{set}\n#part(violin)[ {music} ]");
        let out = engrave(&src, &Options::default()).unwrap_or_else(|d| panic!("{d:?}"));
        let sys = &out.systems[0];
        let attr = |tag: &str, name: &str| tag.split_once(&format!(" {name}=\""))?.1.split('"').next()?.parse::<f64>().ok();
        let mut rests: Vec<(f64, &'static str, i32)> = sys
            .svg
            .split("<use")
            .skip(1)
            .filter_map(|tag| {
                let name = ["restWhole", "restHalf", "restQuarter"].into_iter().find(|n| tag.contains(&format!("#g-{n}\"")))?;
                Some((attr(tag, "x")?, name, (-2.0 * (attr(tag, "y")? - sys.staves[0])).round() as i32))
            })
            .collect();
        rests.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.2.cmp(&a.2)));
        rests.into_iter().map(|r| (r.1, r.2)).collect()
    }

    #[test]
    fn a_voices_bar_rest_is_left_out_where_another_voice_fills_the_bar() {
        assert_eq!(voice_rests("#voices[ r1 ][ f'4 g a b ]"), []);
        assert_eq!(voice_rests("#voices[ f'4 g a b ][ R ]"), []);
        // Rests of the playing voice count: it makes up the bar.
        assert_eq!(voice_rests("#voices[ r1 ][ r4 g' a b ]"), [("restQuarter", 0)]);
        // A voice that leaves part of the bar empty does not.
        assert_eq!(voice_rests("#voices[ r1 ][ c'4 d s2 ]").len(), 1);
        // A fermata of its own keeps it.
        assert_eq!(voice_rests("#voices[ r1 #fermata ][ c'4 d e f ]").len(), 1);
        assert_eq!(voice_rests_with("#set rests(voice-bar-rests: true)", "#voices[ r1 ][ c'4 d e f ]").len(), 1);
    }

    #[test]
    fn the_other_voice_takes_normal_stems_where_a_bar_rest_is_left_out() {
        // The staff reads as if the resting voice were not there.
        let svg = |music: &str| engrave(&format!("#part(violin)[ {music} ]"), &Options::default()).unwrap().systems[0].svg.clone();
        assert_eq!(svg("#voices[ r1 ][ c'4 d e f ]"), svg("c'4 d e f"));
        assert_eq!(svg("#voices[ a4 b8 c d2 ][ r1 ]"), svg("a4 b8 c d2"));
    }

    #[test]
    fn voices_that_rest_together_share_a_rest() {
        assert_eq!(voice_rests("#voices[ r1 ][ R ]"), [("restWhole", 2)]);
        assert_eq!(voice_rests("#voices[ r4 d'' e f ][ r4 f' g a ]"), [("restQuarter", 0)]);
        // Different values need their own rests, on their own sides.
        assert_eq!(voice_rests("#voices[ r2 d'' ][ r4 f' g a ]"), [("restHalf", 4), ("restQuarter", -4)]);
        // While a third voice sounds, only voices on the same side share.
        assert_eq!(voice_rests("#voices[ r2 d'' ][ c'1 ][ r2 f'' ]").len(), 1);
        assert_eq!(voice_rests("#voices[ r2 d'' ][ r2 c' ][ a'1 ]").len(), 2);
        // Strict counterpoint.
        assert_eq!(voice_rests_with("#set rests(share: false)", "#voices[ r1 ][ R ]").len(), 2);
        assert_eq!(voice_rests_with("#set rests(share: false)", "#voices[ r4 d'' e f ][ r4 f' g a ]").len(), 2);
    }

    #[test]
    fn multi_bar_rest_numbers_stand_clear_of_the_staff() {
        // Height of the number's middle above the staff's.
        let number = |part: &str, set: &str| -> f64 {
            let out = engrave(&format!("{set}\n#part({part})[ c4 d e f | R*7 | c1 ]"), &Options::default()).unwrap_or_else(|d| panic!("{d:?}"));
            let sys = &out.systems[0];
            let tag = sys.svg.split("<use").find(|t| t.contains("#g-timeSig7\"")).unwrap();
            sys.staves[0] - tag.split_once(" y=\"").unwrap().1.split('"').next().unwrap().parse::<f64>().unwrap()
        };
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.01, "{a} {b}");
        near(number("violin", ""), 3.6);
        near(number("violin", "#set rests(multi-rest-style: \"old-style\")"), 3.6);
        near(number("violin", "#set rests(number-gap: 1)"), 4.0);
        // Above the H-bar, which is taller than a single line.
        near(number("triangle", ""), 2.6);
    }

    #[test]
    fn old_style_multi_bar_rests_add_up_to_their_bars() {
        // The symbols and their heights (half-spaces above the middle line).
        let rest = |n: u32, set: &str, part: &str| -> Vec<(&'static str, i32)> {
            let src = format!("#set rests(multi-rest-style: \"old-style\"{set})\n#part({part})[ c4 d e f | R*{n} | c1 ]");
            let out = engrave(&src, &Options::default()).unwrap_or_else(|d| panic!("{d:?}"));
            let sys = &out.systems[0];
            let y = |tag: &str| tag.split_once(" y=\"")?.1.split('"').next()?.parse::<f64>().ok();
            let symbol = |tag: &str| ["restLonga", "restDoubleWhole", "restWhole"].into_iter().find(|n| tag.contains(&format!("#g-{n}\"")));
            sys.svg.split("<use").skip(1).filter_map(|tag| Some((symbol(tag)?, (-2.0 * (y(tag)? - sys.staves[0])).round() as i32))).collect()
        };
        const LONGA: (&str, i32) = ("restLonga", 0);
        const BREVE: (&str, i32) = ("restDoubleWhole", 0);
        const WHOLE: (&str, i32) = ("restWhole", 2);
        let violin = |n: u32| rest(n, "", "violin");
        assert_eq!(violin(2), [BREVE]);
        assert_eq!(violin(3), [BREVE, WHOLE]);
        assert_eq!(violin(4), [LONGA]);
        assert_eq!(violin(7), [LONGA, BREVE, WHOLE]);
        assert_eq!(violin(9), [LONGA, LONGA, WHOLE]);
        // Longer rests are H-bars, from the limit on.
        assert_eq!(violin(10), []);
        assert_eq!(rest(3, ", old-style-limit: 2", "violin"), []);
        assert_eq!(rest(12, ", old-style-limit: 12", "violin"), [LONGA; 3]);
        // A single line has no spaces for the symbols.
        assert_eq!(rest(4, "", "triangle"), []);
        // Off by default.
        let plain = engrave("#part(violin)[ c4 d e f | R*4 | c1 ]", &Options::default()).unwrap();
        assert!(!plain.systems[0].svg.contains("restLonga"));
    }

    #[test]
    fn capo_labels_clear_the_notes_under_them() {
        let label = |src: &str| texts(src, &Options::default()).into_iter().find(|t| t.text == "Capo V").unwrap();
        let low = label("#part(guitar)[ c4 d #capo(fret: 5) a d, ]");
        // `a''` is written above the staff, where the label would be.
        let high = label("#part(guitar)[ c4 d #capo(fret: 5) a''4 d,, ]");
        assert!(high.y < low.y - 1.0, "{} {}", high.y, low.y);
        // Over a tab staff's stems too.
        let tab = label("#part(guitar)[ #tab(show: tab) c4 d #capo(fret: 5) a d, ]");
        assert!(tab.y < low.y - 1.0, "{} {}", tab.y, low.y);
    }

    /// Length of each hyphen of the first system, and the gap between the
    /// syllables around it. Every syllable but the last must be hyphenated.
    fn hyphens(music: &str, lyrics: &str, set: &str) -> Vec<(f64, f64)> {
        let src = format!("{set}\n#part(soprano)[ {music} #lyrics[ {lyrics} ] ]");
        let out = engrave(&src, &Options::default()).unwrap_or_else(|d| panic!("{d:?}"));
        let sys = &out.systems[0];
        let mut ends: Vec<(f64, f64)> = sys
            .texts
            .iter()
            .filter(|t| t.role == "lyric")
            .map(|t| super::span_of(t.x, super::text_width(&t.text, t.size, false), t.anchor))
            .collect();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let attr = |l: &str, a: &str| l.split_once(&format!(" {a}=\"")).and_then(|(_, r)| r.split('"').next()?.parse::<f64>().ok());
        let lines: Vec<(f64, f64)> = sys.svg.split("<line").filter(|l| attr(l, "stroke-width").is_some_and(|w| (w - 0.192).abs() < 0.001)).filter_map(|l| Some((attr(l, "x1")?, attr(l, "x2")?))).collect();
        ends.windows(2)
            .map(|w| {
                let (a, b) = (w[0].1, w[1].0);
                let len = lines.iter().find(|l| l.0 >= a && l.1 <= b).map_or(0.0, |l| l.1 - l.0);
                (len, b - a)
            })
            .collect()
    }

    #[test]
    fn hyphens_have_room_between_close_syllables() {
        let words = "strength- strength- strength- strength- strength- strength- strength- strength";
        let one_bar = "#meter(2/4) g'16 a b a g a b c";
        let bars = "#meter(1/8) g'8 | a | b | a | g | a | b | c";
        for music in [one_bar, bars] {
            for (set, width) in [("", 0.6), ("#set lyrics(hyphen-width: 1.5)", 1.5)] {
                let found = hyphens(music, words, set);
                assert!(!found.is_empty());
                for (len, gap) in found {
                    assert!((len - width).abs() < 0.01, "{music} {set}: {len}");
                    assert!(gap > width + 1.2 - 0.02, "{music} {set}: {gap}");
                }
            }
        }
    }

    #[test]
    fn hyphens_without_room_shorten_and_then_disappear() {
        let st = crate::style::LyricStyle::default();
        let len = |gap| super::hyphen_length(gap, &st);
        assert_eq!(len(1.8), Some(0.6));
        assert_eq!(len(1.01), Some(0.6));
        assert!(len(0.8).is_some_and(|l| (l - 0.4).abs() < 1e-9));
        assert_eq!(len(0.6), None);
        assert_eq!(len(-1.0), None);
    }

    /// The number of notes in each automatic beam of the music.
    fn beam_sizes(music: &str) -> Vec<usize> {
        let (doc, mut diags, sources) = crate::parser::parse(&format!("#part(flute)[ {music} ]"));
        let (opts, style) = (Options::default(), crate::style::Style::default());
        let s = crate::model::build(&sources, &doc, &opts, &style, &mut diags);
        assert!(diags.is_empty(), "{music}: {diags:?}");
        super::beam_event_groups(&s.staves[0], 0, &style.beams).iter().map(Vec::len).collect()
    }

    #[test]
    fn beam_groups_for_each_note_value() {
        let eighths = "c8 d e f g a";
        let sixteenths = "c16 d e f g a b c d c b a";
        for (groups, music, sizes) in [
            // The whole bar of eighths, sixteenths by the beat.
            ("8: 6, 16: 4", eighths, vec![6]),
            ("8: 6, 16: 4", sixteenths, vec![4, 4, 4]),
            ("6, 16: 4", eighths, vec![6]),
            ("6, 16: 4", sixteenths, vec![4, 4, 4]),
            // Eighths alone: the others keep the meter's grouping.
            ("8: 6", sixteenths, vec![4, 4, 4]),
            ("8: 6", "c32 d e f g a b c c4 c", vec![8]),
            // Shorter notes go by the groups of sixteenths.
            ("6, 16: 4", "c32 d e f g a b c c d e f g a b c c4", vec![8, 8]),
            ("6, 16: 4, 32: 4", "c32 d e f g a b c c2", vec![4, 4]),
            // A beat with sixteenths stands alone; eighths beside it join.
            ("8: 6, 16: 4", "c8 d e f g16 a b c", vec![4, 4]),
            ("8: 6, 16: 4", "c8 d e16 f g a b8 c", vec![2, 4, 2]),
            ("8: 6, 16: 4", "c8. d16 e8 f g a", vec![2, 4]),
            ("8: 6, 16: 4", "c16 d e8 f g a b", vec![3, 4]),
            // Sixteenths may have longer groups than eighths.
            ("8: 2, 16: 12", eighths, vec![2, 2, 2]),
            ("8: 2, 16: 12", sixteenths, vec![12]),
            // Uneven groups, and lists that repeat.
            ("16: 3+3+2", sixteenths, vec![3, 3, 2, 3]),
            ("1", eighths, vec![2, 2, 2]),
            ("default", eighths, vec![2, 2, 2]),
            ("6, 16: default", sixteenths, vec![4, 4, 4]),
            // Rests, and beams written by hand.
            ("8: 6, 16: 4", "c8 d r e f g", vec![2, 3]),
            ("8: 6, 16: 4", "[c16 d e f g a] b c d c b a", vec![6, 2, 4]),
            // Each tuplet has its own beam.
            ("8: 6, 16: 4", "#tuplet(3)[c8 d e f g a] c8 d", vec![3, 3, 2]),
        ] {
            assert_eq!(beam_sizes(&format!("#meter(3/4) #beamgroups({groups}) {music}")), sizes, "{groups}: {music}");
        }
        assert_eq!(beam_sizes("#meter(4/4) #beamgroups(8: 8) c8 d e f g a b c | c16 d e f g a b c c2"), [8, 4, 4]);
        assert_eq!(beam_sizes("#meter(3/4) #partial(8) #beamgroups(8: 6, 16: 4) d8 | d a b g e c' | d4 d,16 c' d e f e f gs | a4 a,8 g f d'"), [6, 4, 4, 4]);
        // Without groups, as before.
        assert_eq!(beam_sizes("#meter(4/4) c8 d e f g16 a b c d8 e"), [4, 4, 2]);
        assert_eq!(beam_sizes("#meter(8/8) #beamgroups(3+3+2) c8 d e f g a b c | #beamgroups(default) c8 d e f g a b c"), [3, 3, 2, 2, 2, 2, 2]);
    }

    #[test]
    fn tuplet_numbers_are_centred_on_their_beam() {
        // Stems down and up, on flat and sloped beams.
        for music in ["g'8 a b", "f'8 a c", "c8 e g", "c8 c c"] {
            let out = engrave(&format!("#part(flute)[ #tuplet(3)[ {music} ] r4 r2 ]"), &Options::default()).unwrap();
            let sys = &out.systems[0];
            let n = sys.texts.iter().find(|t| t.role == "tuplet").unwrap();
            assert_eq!((n.text.as_str(), n.style, n.anchor), ("3", "italic", "middle"));
            let attr = |l: &str, a: &str| l.split_once(&format!(" {a}=\"")).and_then(|(_, r)| r.split('"').next()?.parse::<f64>().ok());
            let mut stems: Vec<f64> = sys.svg.split("<line").filter(|l| attr(l, "stroke-width") == Some(0.12) && attr(l, "x1") == attr(l, "x2")).filter_map(|l| attr(l, "x1")).collect();
            stems.sort_by(f64::total_cmp);
            assert_eq!(stems.len(), 3, "{music}: {stems:?}");
            assert!((n.x - (stems[0] + stems[2]) / 2.0).abs() < 0.01, "{music}: {} {stems:?}", n.x);
        }
    }

    /// Small glyphs (grace notes) of the first system, as (name, x, scale),
    /// left to right.
    fn small_glyphs(src: &str) -> Vec<(String, f64, f64)> {
        let out = engrave(src, &Options::default()).unwrap_or_else(|d| panic!("{d:?}"));
        let mut v: Vec<(String, f64, f64)> = out.systems[0]
            .svg
            .split("<use xlink:href=\"#g-")
            .skip(1)
            .filter_map(|t| {
                let num = |f: &str| t.split("/>").next()?.split_once(f)?.1.split(' ').next()?.parse::<f64>().ok();
                Some((t.split('"').next()?.to_string(), num("translate(")?, num("scale(")?))
            })
            .filter(|g| g.2 < 0.7)
            .collect();
        v.sort_by(|a, b| a.1.total_cmp(&b.1));
        v
    }

    #[test]
    fn grace_accidentals_are_drawn_like_main_ones() {
        let accidentals = |src: &str| small_glyphs(src).into_iter().filter(|g| g.0.starts_with("accidental")).collect::<Vec<_>>();
        let names = |src: &str| accidentals(src).into_iter().map(|g| g.0).collect::<Vec<_>>();
        // `?` puts them in parentheses.
        assert_eq!(names("#part(flute)[ #grace[f?16] g4 r r2 ]"), ["accidentalParensLeft", "accidentalNatural", "accidentalParensRight"]);
        // An archaic cancellation has its natural in front.
        let archaic = "#set accidentals(double-cancellation: archaic)\n#part(flute)[ fss4 #grace[fs16] g4 r2 ]";
        assert_eq!(names(archaic), ["accidentalNatural", "accidentalSharp"]);
        // `notes.accidental-scale` counts too.
        assert_eq!(accidentals("#set notes(accidental-scale: 0.5)\n#part(flute)[ #grace[fs16] g4 r r2 ]")[0].2, 0.31);
    }

    #[test]
    fn grace_accidentals_have_room() {
        // Every accidental stays right of the notehead before it.
        let g = small_glyphs("#part(flute)[ #grace[fs16 gs? as] b4 r r2 ]");
        let names: Vec<&str> = g.iter().map(|g| g.0.as_str()).collect();
        let (sharp, head) = ("accidentalSharp", "noteheadBlack");
        assert_eq!(names, [sharp, head, "accidentalParensLeft", sharp, "accidentalParensRight", head, sharp, head]);
        for w in g.windows(2) {
            let right = w[0].1 + super::glyph(&w[0].0).width() * w[0].2;
            assert!(w[1].1 > right - 0.01, "{w:?}");
        }
        // Left-hand fingerings of the main note stay clear of grace notes.
        let x = |src: &str| small_glyphs(src)[0].1;
        let main = |src: &str| {
            let svg = engrave(src, &Options::default()).unwrap().systems[0].svg.clone();
            svg.split_once("#g-noteheadBlack\"").and_then(|(_, t)| t.split_once("translate(")?.1.split(' ').next()?.parse::<f64>().ok()).unwrap()
        };
        let (plain, fingered) = ("#part(guitar)[ #tab(show: notation) #grace[c16] e4 r r2 ]", "#part(guitar)[ #tab(show: notation) #grace[c16] e4-2 r r2 ]");
        assert!(main(fingered) - x(fingered) > main(plain) - x(plain) + 0.5);
        // In a chord they stack in columns.
        let g = small_glyphs("#part(flute)[ #grace[<cs es>16] g4 r r2 ]");
        let sharps: Vec<f64> = g.iter().filter(|g| g.0 == sharp).map(|g| g.1).collect();
        assert!(sharps[1] - sharps[0] > super::glyph(sharp).width() * 0.62, "{sharps:?}");
    }

    #[test]
    fn tuplet_numbers_in_the_music_font() {
        let src = "#set tuplets(number-font: music)\n#part(flute)[ #tuplet(3)[ c8 d e ] r4 r2 ]";
        assert!(texts(src, &Options::default()).iter().all(|t| t.role != "tuplet"));
    }

    #[test]
    fn rehearsal_marks_sit_low_and_on_the_barline() {
        // A chord symbol at the start of bar 2 and a rehearsal mark there:
        // the mark sits beside the chord, not above it, centred on the barline.
        let src = r#"#part(violin)[ #chords[ s1 | s2 "D" s2 ] c1 | #mark d1 ]"#;
        let t = texts(src, &Options::default());
        let mark = t.iter().find(|t| t.role == "rehearsal").unwrap();
        let chord = t.iter().find(|t| t.role == "chord" && t.plain == "D").unwrap();
        assert_eq!(mark.anchor, "middle");
        assert!(mark.y > chord.y - chord.size, "mark {} stacked above chord {}", mark.y, chord.y);
        assert!(mark.y > -2.0 - 1.0 - 0.4 - mark.size, "mark too high: {}", mark.y);
        // `note`: at the bar's first note, as before.
        let t = texts(&format!("#set mark(align: note)\n{src}"), &Options::default());
        assert_eq!(t.iter().find(|t| t.role == "rehearsal").unwrap().anchor, "start");
        // A chord under the mark lifts it clear.
        let src = r#"#set mark(align: note)
#part(violin)[ #chords[ s1 | "D" s1 ] c1 | #mark d1 ]"#;
        let t = texts(src, &Options::default());
        let mark = t.iter().find(|t| t.role == "rehearsal").unwrap();
        let chord = t.iter().find(|t| t.role == "chord" && t.plain == "D").unwrap();
        assert!(mark.y + mark.size * 0.25 < chord.y - chord.size * 0.75, "mark {} collides with chord {}", mark.y, chord.y);
        assert_eq!(mark.size, 2.8);
    }

    #[test]
    fn system_chords_follow_the_setting() {
        // Flute and oboe share a bracket; the piano is a group of its own.
        let music = r#"#chords[ "Cmaj7" s1 ]
#part(flute)[ e1 ] #part(oboe)[ c1 ] #part(piano)[ #staff[ g1 ] #staff[ c,1 ] ]"#;
        let count = |system: &str| {
            let src = format!("#set chords(system: {system})\n{music}");
            texts(&src, &Options::default()).iter().filter(|t| t.role == "chord" && t.plain == "Cmaj7").count()
        };
        assert_eq!(count("groups"), 2);
        assert_eq!(count("top"), 1);
        assert_eq!(count("parts"), 3);
        assert_eq!(count("none"), 0);
    }

    /// The chord symbols of an output, as drawn.
    fn chord_texts(src: &str, part: Option<&str>) -> Vec<(String, f64)> {
        let opts = Options { part: part.map(String::from), ..Default::default() };
        let out = engrave(src, &opts).unwrap_or_else(|d| panic!("{src}: {d:?}"));
        assert!(out.diagnostics.is_empty(), "{src}: {:?}", out.diagnostics);
        out.systems.iter().flat_map(|s| &s.texts).filter(|t| t.role == "chord").map(|t| (t.plain.clone(), t.size)).collect()
    }

    #[test]
    fn system_chords_on_labelled_parts() {
        let music = r#"#chords[ C s1 ]
#part(horn)[ e1 ] #part(guitar)[ #tab(show: notation) c1 ] #part(piano)[ #staff[ g1 ] #staff[ c,1 ] ]"#;
        let count = |set: &str, part: Option<&str>| chord_texts(&format!("#set chords({set})\n{music}"), part).len();
        // The full score, and the horn's and the guitar's part scores.
        for (set, want) in [
            ("system: (@guitar, @piano)", [2, 0, 1]),
            ("system: @guitar", [1, 0, 1]),
            ("system: top", [1, 1, 1]),
            ("system: none", [0, 0, 0]),
            ("system: top, part-scores: (@guitar)", [1, 0, 1]),
            ("system: top, part-scores: none", [1, 0, 0]),
            ("system: none, part-scores: all", [0, 1, 1]),
            ("system: (@piano), part-scores: all", [1, 1, 1]),
        ] {
            assert_eq!([count(set, None), count(set, Some("horn")), count(set, Some("guitar"))], want, "{set}");
        }
        // In an output block, by category, and in a movement's part score.
        assert_eq!(chord_texts(&format!("#set part(layout: (chords: (system: (@guitar))))\n{music}"), Some("horn")).len(), 0);
        let work = format!("#set chords(part-scores: (@guitar))\n#movement[ {music} ]");
        assert_eq!([None, Some("horn"), Some("guitar")].map(|p| chord_texts(&work, p).len()), [3, 0, 1]);
        // A staff that players share shows it for any of them.
        let flutes = "#set condense(enabled: true)\n#set chords(system: (@flute2))\n#chords[ C s1 ]\n#part(flute1)[ e'1 ] #part(flute2)[ c'1 ] #part(cello)[ c1 ]";
        assert_eq!(chord_texts(flutes, None).len(), 1);
    }

    #[test]
    fn bars_without_shown_chords_rest_together() {
        let src = |set: &str| format!("{set}\n#chords[ C s1 | F s1 | G s1 | C s1 ]\n#part(horn)[ R | R | R | c1 ] #part(guitar)[ c1 | c | c | c ]");
        let width = |set: &str| engrave(&src(set), &Options { part: Some("horn".into()), ..Default::default() }).unwrap().systems[0].width;
        let (all, none) = (width(""), width("#set chords(part-scores: none)"));
        assert!(none < all, "{none} {all}");
        // `#show chords: none` keeps no room either.
        assert_eq!(width("#show chords: none"), none);
        assert_eq!(width("#show part: it => { show chords: none; it }"), none);
    }

    #[test]
    fn cue_chord_symbols() {
        let music = r#"#chords[ F s1 | C s2 Bb7/D s2 | F s1 ]
#part(horn)[ c1 | #cue(@tenor, chord-symbols: on)[ R ] | c1 ]
#part(tenor, instrument: tenor-sax)[ c1 | d1 | c1 ]"#;
        // At the cue's size and in the horn's transposition, in the middle of
        // the cued note too.
        let horn = |set: &str, music: &str| chord_texts(&format!("{set}\n{music}"), Some("horn"));
        let cue = 2.4 * 0.75;
        assert_eq!(horn("#set chords(part-scores: none)", music), [("G".to_string(), cue), ("F7/A".to_string(), cue)]);
        // Not a second time where the horn has the line itself…
        assert_eq!(horn("", music).iter().map(|c| c.1).collect::<Vec<_>>(), [2.4; 4]);
        // …or chord symbols of its own there.
        let own = music.replace("#part(horn)[ c1 |", "#part(horn)[ #chords[ s1 | A s1 ] c1 |");
        assert_eq!(horn("#set chords(part-scores: none)", &own), [("E".to_string(), 2.4)]);
        // The cued part's own line comes before the system-wide one, from its
        // sounding chords.
        let tenor = music.replace("tenor-sax)[ c1", "tenor-sax)[ #chords[ s1 | s4 D s2. ] c1");
        assert_eq!(horn("#set chords(part-scores: none)", &tenor), [("A".to_string(), cue)]);
        // In the pitch the cue is written in.
        let concert = music.replace("chord-symbols: on", "chord-symbols: on, transpose: concert");
        assert_eq!(horn("#set chords(part-scores: none)", &concert)[0].0, "C");
    }

    #[test]
    fn staff_chords_above_and_below() {
        let src = r#"#part(violin)[ #chords[ "A" s1 ] #voices[ c'1 ][ #chords(place: below)[ "B" s1 ] ] ]"#;
        let t = texts(src, &Options::default());
        let y = |s: &str| t.iter().find(|i| i.plain == s).unwrap_or_else(|| panic!("no {s:?} in {t:?}")).y;
        assert!(y("A") < -2.0 && y("B") > 2.0, "{t:?}");
    }

    /// The numerals or figures (by `group`) of an output: as written, with x
    /// and y, the side of the figures nearest a staff above or the numerals'
    /// baseline.
    fn analysis_of(group: &str, src: &str, part: Option<&str>) -> Vec<(String, f64, f64)> {
        let out = engrave(src, &Options { part: part.map(String::from), ..Default::default() }).unwrap_or_else(|d| panic!("{src}: {d:?}"));
        assert!(out.diagnostics.is_empty(), "{src}: {:?}", out.diagnostics);
        let links = out.systems.iter().flat_map(|s| &s.links).filter(|l| matches!(l.what, crate::render::Drawn::ChordSymbol | crate::render::Drawn::SystemChord(_)));
        links
            .map(|l| (&src[l.start..l.end], l.bbox))
            .filter(|(s, _)| (group == "figured-bass") == (s.starts_with('<') || s.starts_with("#figures")))
            .map(|(s, b)| (s.to_string(), b[0], if group == "figured-bass" { b[1] } else { b[3] }))
            .collect()
    }

    #[test]
    fn system_numerals_and_figures_follow_their_settings() {
        let music = "#numerals[ V7 1 ]\n#figured-bass[ <7>1 ]\n#part(flute)[ e'1 ] #part(oboe)[ c'1 ] #part(piano)[ #staff[ g'1 ] #staff[ c1 ] ]";
        for group in ["numerals", "figured-bass"] {
            let at = |set: &str| analysis_of(group, &format!("#set {group}({set})\n{music}"), None);
            for (system, want) in [("bottom", 1), ("top", 1), ("groups", 2), ("parts", 3), ("none", 0), ("(@oboe)", 1)] {
                assert_eq!(at(&format!("system: {system}")).len(), want, "{group} {system}");
            }
            let (bottom, top) = (at("")[0].2, at("system: top")[0].2);
            assert!(bottom > 30.0 && top < 6.0, "{group}: {bottom} {top}");
            // Hidden by a rule, and by itself.
            assert!(analysis_of(group, &format!("#show {group}: none\n{music}"), None).is_empty());
            let part = |set: &str| analysis_of(group, &format!("#set {group}({set})\n{music}"), Some("flute")).len();
            assert_eq!(["", "part-scores: none", "system: none, part-scores: all", "part-scores: (@oboe)"].map(part), [1, 0, 1, 0], "{group}");
        }
    }

    #[test]
    fn figures_numerals_and_chords_keep_their_rows() {
        let music = "#part(cello)[ #numerals[ I6 1 | V 1 ] #figured-bass[ <6>1 | <5 3>1 ] c1 | e ]";
        let y = |role| analysis_of(role, music, None).iter().map(|t| t.2).collect::<Vec<_>>();
        let (figures, numerals) = (y("figured-bass"), y("numerals"));
        // Figures nearest the staff, each line on one height, however low the
        // notes go.
        assert!(figures[0] > 4.0 && numerals[0] > figures[0] + 2.0, "{figures:?} {numerals:?}");
        assert!((figures[0] - figures[1]).abs() < 0.1 && numerals[0] == numerals[1]);
        // On the other side the order is the same from the staff outwards.
        let above = music.replace("numerals[", "numerals(place: above)[").replace("bass[", "bass(place: above)[");
        let y = |role| analysis_of(role, &above, None)[0].2;
        let (f, n) = (y("figured-bass"), y("numerals"));
        assert!(f < figures[0] && n < f - 0.5, "{f} {n}");
        // On notes they stand where a line's would.
        let on_notes = "#part(cello)[ c1 #numeral[I6] #figures[6] | e #numeral[V] #figures[5 3] ]";
        for role in ["numerals", "figured-bass"] {
            let at = |src| analysis_of(role, src, None).iter().map(|t| (t.1, t.2)).collect::<Vec<_>>();
            assert_eq!(at(music), at(on_notes));
        }
        // Beside the staves of a part they go with its lowest.
        let piano = analysis_of("numerals", "#part(piano)[ #staff[ g'1 ] #staff[ c1 ] #numerals[ I 1 ] ]", None);
        assert!(piano[0].2 > 12.0, "{piano:?}");
    }

    #[test]
    fn long_numerals_push_notes_apart() {
        let t = analysis_of("numerals", "#part(cello)[ #numerals[ \"a long word\" 8 \"another one\" 8 I 2. ] c8 c c2. ]", None);
        assert!(t[1].1 - t[0].1 > 10.0, "{t:?}");
    }

    #[test]
    fn hold_lines_go_on_over_a_system_break() {
        let src = |second: &str| format!("#set layout(bars-per-system: 1)\n#part(cello)[ #figured-bass[ <7 5>1 | {second} ] c1 | c ]");
        let lines = |second: &str| {
            let out = engrave(&src(second), &Options::default()).unwrap();
            assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
            out.systems.iter().map(|s| s.svg.matches("<line").count() + s.svg.matches("<rect").count() + s.svg.matches("<path").count()).collect::<Vec<_>>()
        };
        let (held, bare) = (lines("<- ->1"), lines("1"));
        assert_eq!(held.len(), 2);
        assert!(held[0] > bare[0] && held[1] > bare[1], "{held:?} {bare:?}");
    }

    #[test]
    fn staff_and_system_text_are_markup() {
        let src = r#"#global[ s1^#markup[*Fine*]_"attacca" ]
#part(violin)[ c'4^"dolce" d_"pizz." e #markup(fill: red, size: 2em)[x] f ]
#part(cello)[ c,1 ]"#;
        let t = texts(src, &Options::default());
        let find = |s: &str| t.iter().find(|i| i.text == s).unwrap_or_else(|| panic!("no {s:?} in {t:?}"));
        let (dolce, pizz, x) = (find("dolce"), find("pizz."), find("x"));
        // Plain text, upright and regular: nothing in the input asks for more.
        assert!(!dolce.markup && dolce.role == "expression" && dolce.style == "normal");
        assert!(dolce.y < 0.0 && pizz.y > dolce.y, "above and below");
        assert_eq!(x.args, "fill: red");
        assert!((x.size - 2.0 * dolce.size).abs() < 1e-9);
        let fine = find("*Fine*");
        assert!(fine.markup && !attacca_is_markup(&t));
        let attacca = find("attacca");
        assert_eq!((fine.role, attacca.role), ("system-text", "system-text"));
        // Below the system: under the cello staff, not the violin.
        assert!(attacca.y > pizz.y + 4.0, "{} vs {}", attacca.y, pizz.y);
    }

    #[test]
    fn dynamics_in_markup() {
        let out = engrave(r##"#part(violin)[ c'4_#markup[*sub.* #p] d_#markup[#mf espr. \#f] e_"#sfz" f ]"##, &Options::default()).unwrap();
        let names: Vec<&str> = out.systems[0].dynamics.keys().map(|k| k.as_str()).collect();
        assert_eq!(names, ["mf", "p"]);
        let p = &out.systems[0].dynamics["p"];
        assert!(p.svg.contains("dynamicPiano") || p.svg.contains("<path"));
        assert!(p.width > 0.0 && p.ascent > 0.0 && p.descent > 0.0);
    }

    #[test]
    fn dynamics_line_between_staves() {
        // Distances of the hairpin's middle from the outer lines it is between.
        let gaps = |upper: &str, lower: &str| {
            let src = format!("#part(piano)[ #staff[ {upper} ] #dynamics[ 2-< 2-! ] #staff[ {lower} ] ]");
            let out = crate::engrave(&src, &crate::Options::default()).unwrap();
            let sys = &out.systems[0];
            let b = sys.links.iter().find(|l| matches!(l.what, crate::render::Drawn::Hairpin(_))).unwrap().bbox;
            let y = (b[1] + b[3]) / 2.0;
            (y - sys.staves[0] - 2.0, sys.staves[1] - 2.0 - y)
        };
        let (above, below) = gaps("c''1", "c1");
        assert!((above - below).abs() < 0.2 && above > 2.0, "{above} {below}");
        // Low notes above it push it down, and the staves apart.
        let (low, rest) = gaps("#clef(treble) c,,1", "c1");
        assert!(low > rest + 0.5 && low + rest > above + below, "{low} {rest}");
    }

    /// The distances of each pedal mark from the harp's outer lines above and
    /// below it, and its box, by its place in the music.
    fn pedal_gaps(src: &str) -> Vec<(f64, f64, [f64; 4])> {
        let out = crate::engrave(src, &crate::Options::default()).unwrap();
        let sys = &out.systems[0];
        let mut boxes: Vec<[f64; 4]> = sys.links.iter().filter(|l| l.what == crate::render::Drawn::HarpPedals).map(|l| l.bbox).collect();
        boxes.sort_by(|a, b| a[0].total_cmp(&b[0]));
        boxes.into_iter().map(|b| (b[1] - sys.staves[0] - 2.0, sys.staves[1] - 2.0 - b[3], b)).collect()
    }

    #[test]
    fn harp_pedals_centred_between_staves() {
        let harp = |upper: &str, lower: &str| pedal_gaps(&format!("#part(harp)[ #staff[ {upper} ] #staff[ {lower} ] ]"));
        const SET: &str = "#pedals(\"d c b | e f g a\")";
        // Written in either staff, the diagram is in the same place.
        let a = harp(&format!("{SET} c''1"), "c1")[0];
        let b = harp("c''1", &format!("{SET} c1"))[0];
        assert!((a.0 - a.1).abs() < 0.05, "{a:?}");
        assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6, "{a:?} {b:?}");
        // Names are centred too, stacked or not.
        for style in ["", "#set pedals(stack: feet)\n", "#set pedals(enclosure: box)\n"] {
            let src = format!("{style}#part(harp)[ #staff[ {SET} c''1 | #pedals(\"cs fs\") cs''1 ] #staff[ c1 | e1 ] ]");
            let g = pedal_gaps(&src)[1];
            assert!((g.0 - g.1).abs() < 0.7, "{style} {g:?}");
        }
        // Low notes above push it down, and the staves apart.
        let low = harp(&format!("#clef(treble) {SET} c,,1"), "c1")[0];
        assert!(low.0 > low.1 + 0.5 && low.0 + low.1 > a.0 + a.1, "{low:?}");
        // Above or below its own staff when asked.
        assert!(harp(&format!("{} c''1", SET.replace(')', ", placement: above)")), "c1")[0].0 < -4.0);
        // Moved from there by its own adjustment.
        let moved = harp(&format!("{} c''1", SET.replace(')', ", dy: 1)")), "c1")[0];
        assert!((moved.0 - a.0 - 1.0).abs() < 1e-6, "{moved:?}");
    }

    #[test]
    fn harp_pedals_clear_one_another_and_the_dynamics() {
        // A change right after the diagram goes below it.
        let g = pedal_gaps("#part(harp)[ #staff[ #pedals(\"d c b | e f g a\") c''8 #pedals(\"fs\") d e f g2 ] #staff[ c1 ] ]");
        assert!(g[1].2[0] < g[0].2[2] && g[1].2[1] > g[0].2[3], "{g:?}");
        assert!(g[1].1 > 0.4, "{g:?}");
        // So does a diagram under a dynamics line.
        let src = "#part(harp)[ #staff[ #pedals(\"d c b | e f g a\") c''1 ] #dynamics[ 2-< 2-! ] #staff[ c1 ] ]";
        let out = crate::engrave(src, &crate::Options::default()).unwrap();
        let find = |f: fn(&crate::render::Drawn) -> bool| out.systems[0].links.iter().find(|l| f(&l.what)).unwrap().bbox;
        let hairpin = find(|w| matches!(w, crate::render::Drawn::Hairpin(_)));
        let pedals = find(|w| *w == crate::render::Drawn::HarpPedals);
        assert!(pedals[1] > hairpin[3], "{pedals:?} {hairpin:?}");
        assert!(pedals[3] < out.systems[0].staves[1] - 2.0);
    }

    #[test]
    fn octave_line_labels_are_glyphs() {
        let run = |src: &str| engrave(src, &Options::default()).unwrap();
        let music = |o: i8| format!("#part(piano)[ #ottava({o}) c1 | d ]");
        for (o, sign) in [(1, "ottavaAlta"), (-1, "ottavaBassaVb"), (2, "quindicesimaAlta"), (-2, "quindicesimaBassaMb")] {
            let sys = &run(&music(o)).systems[0];
            assert!(sys.svg.contains(sign), "{sign}");
            assert!(sys.texts.iter().all(|t| t.role != "ottava"));
        }
        // In brackets where the line goes on from the system before.
        let out = run("#part(violin)[ #ottava(1) c''1 | #break d | #ottava(0) c, ]");
        let brackets = |k: usize| out.systems[k].svg.contains("octaveParensLeft");
        assert!(!brackets(0) && brackets(1));
        // Text, for show rules to style.
        let out = run(&format!("#set ottava(label-font: \"text\")\n{}", music(1)));
        assert!(!out.systems[0].svg.contains("ottavaAlta"));
        assert_eq!(out.systems[0].texts.iter().find(|t| t.role == "ottava").unwrap().text, "8va");
    }

    #[test]
    fn dynamics_join_their_letters() {
        use super::{dynamic_layout, dynamic_width};
        use crate::glyphs::{self, glyph, GlyphData, MusicFont};
        let names = |d: &str| dynamic_layout(d).0.into_iter().map(|g| g.0).collect::<Vec<_>>();
        // Bravura has the precomposed glyphs, whose crossbars join.
        assert_eq!(names("ff"), ["dynamicFF"]);
        assert_eq!(names("fffff"), ["dynamicFFFFF"]);
        assert_eq!(names("sffz"), ["dynamicSforzatoFF"]);
        assert_eq!(names("f"), ["dynamicForte"]);
        assert!(dynamic_width("ff") < 2.0 * glyph("dynamicForte").advance - 0.3);
        // A font without them sets letters by advance and its own kerning,
        // and never borrows Bravura's precomposed glyphs.
        let letters: Vec<GlyphData> = glyphs::bravura()
            .glyphs
            .iter()
            .filter(|g| !g.name.starts_with("dynamic") || glyphs::DYNAMIC_LETTERS.contains(&g.name))
            .map(|g| GlyphData { name: g.name, codepoint: g.codepoint, path: g.path, bbox: g.bbox, advance: g.advance, anchors: g.anchors })
            .collect();
        let font: &'static MusicFont = Box::leak(Box::new(MusicFont {
            name: "Letters",
            key: "letters-only",
            glyphs: Box::leak(letters.into_boxed_slice()),
            defaults: glyphs::bravura().defaults,
            missing: &[],
            recommended: &[],
            has_metadata: true,
            dynamic_kerning: &[("dynamicForte", "dynamicForte", -0.5)],
        }));
        glyphs::with_font(font, || {
            let adv = glyph("dynamicForte").advance;
            let (gs, width) = dynamic_layout("fff");
            assert_eq!(gs.iter().map(|g| g.0).collect::<Vec<_>>(), ["dynamicForte"; 3]);
            assert!((gs[1].1 - (adv - 0.5)).abs() < 1e-9 && (width - (3.0 * adv - 1.0)).abs() < 1e-9);
            assert_eq!(names("sf"), ["dynamicSforzando", "dynamicForte"]);
        });
        // A font with only some of them: `sfff` splits after the `s`, not
        // between the `f`s.
        let some: Vec<GlyphData> = glyphs::bravura()
            .glyphs
            .iter()
            .filter(|g| !g.name.starts_with("dynamic") || glyphs::DYNAMIC_LETTERS.contains(&g.name) || ["dynamicFFF", "dynamicSforzando1"].contains(&g.name))
            .map(|g| GlyphData { name: g.name, codepoint: g.codepoint, path: g.path, bbox: g.bbox, advance: g.advance, anchors: g.anchors })
            .collect();
        let font: &'static MusicFont = Box::leak(Box::new(MusicFont { key: "some", glyphs: Box::leak(some.into_boxed_slice()), dynamic_kerning: &[], ..*font }));
        glyphs::with_font(font, || assert_eq!(names("sfff"), ["dynamicSforzando", "dynamicFFF"]));
    }

    #[test]
    fn system_text_is_in_every_part() {
        let src = r#"#global[ s1^"Fine" ]
#part(violin)[ c'1 ]
#part(cello)[ c,1 ]"#;
        let opts = Options { part: Some("cello".into()), ..Options::default() };
        assert!(texts(src, &opts).iter().any(|t| t.text == "Fine"));
    }

    #[test]
    fn text_clears_only_the_music_under_it() {
        // High notes in the first bar don't lift the text over the last bar.
        let t = texts(r#"#part(violin)[ a''4 b c d | g,,1^"dolce" ]"#, &Options::default());
        let dolce = t.iter().find(|t| t.text == "dolce").unwrap();
        assert!(dolce.y > -4.0, "{}", dolce.y);
    }

    #[test]
    fn cue_texts_sit_by_the_cue() {
        let src = |set: &str| format!(r#"{set}
#part(piccolo)[ R | g'4( a b c) | R*3 ]
#part(cello)[ R*2 | c,4^"pizz." e g c | e1 | R ]
#part(violin)[ c'1 | #cue(@piccolo)[R] | #cue(@cello, end-label: Play)[R*2] | c1 |. ]"#);
        let opts = Options { part: Some("violin".into()), ..Options::default() };
        let y = |set: &str, name: &str| {
            let t = texts(&src(set), &opts);
            let i = t.iter().find(|i| i.text == name).unwrap_or_else(|| panic!("{name}"));
            (i.y, i.size)
        };
        // Stems down: the text is below the staff, outside the cue's label.
        let ((pizz, size), (vc, vc_size)) = (y("", "pizz."), y("", "Vc."));
        assert!(pizz - size * 0.75 >= vc + vc_size * 0.25 + 0.5 - 1e-6, "{pizz} {vc}");
        // The end label is just over its note, not up with the piccolo's.
        let ((play, size), (picc, _)) = (y("", "Play"), y("", "Picc. 8va"));
        assert!(play < -2.0 && play > picc + 1.0, "{play} {picc}");
        // Both keep the cue label's distances.
        assert!((y("#set cues(label-gap: 1.5)", "Play").0 - (play - 1.0)).abs() < 1e-6);
        assert!((y("#set cues(label-staff-gap: 6)", "Play").0 - (-8.0 - size * 0.25)).abs() < 1e-6);
        assert!(y("#set cues(label-gap: 1.5)", "pizz.").0 > pizz + 0.9);
    }

    /// The texts of each system with their anchor and how far `x` is from the
    /// end of the system.
    fn at_ends(src: &str) -> Vec<Vec<(String, &'static str, f64)>> {
        let out = engrave(src, &Options::default()).unwrap();
        out.systems.iter().map(|s| s.texts.iter().filter(|t| matches!(t.role, "expression" | "system-text")).map(|t| (t.text.clone(), t.anchor, s.width - t.x)).collect()).collect()
    }

    #[test]
    fn a_text_at_a_barline_ends_at_it() {
        for src in [
            "#part(violin)[ c'4 d e f :|#markup[Fine] ]",
            "#part(violin)[ c'4 d e f |.^\"Fine\" ]",
            "#part(violin)[ c'4 d e f |. #markup(system: true)[Fine] ]",
            "#part(violin)[ c'1 ] #global[ *1 |._\"Fine\" ]",
        ] {
            let t = at_ends(src);
            assert!(matches!(&t[0][..], [(f, "end", x)] if f == "Fine" && x.abs() < 0.6), "{src}: {t:?}");
        }
        // With another alignment, at that side of the barline.
        let t = at_ends("#part(violin)[ c'4 d e f |.#markup(align: start)[Fine] ]");
        assert!(t[0][0].1 == "start" && t[0][0].2 > 0.3, "{t:?}");
    }

    #[test]
    fn a_text_between_joined_staves_is_clear_of_the_barline() {
        let x = |m: &str| at_ends(&format!("#part(piano)[ #staff[ c'1 |.{m} ] #staff[ c,1 ] ]"))[0][0].2;
        assert!(x("^\"a\"") < 0.6 && x("_\"a\"") > 1.0);
    }

    #[test]
    fn a_text_at_a_barline_stays_on_its_side_of_a_system_break() {
        let names = |src: &str| at_ends(src).iter().map(|s| s.iter().map(|t| format!("{} {}", t.0, t.1)).collect::<Vec<_>>().join(", ")).collect::<Vec<_>>();
        for sys in ["false", "true"] {
            let src = format!("#part(violin)[ c'1 |#markup(system: {sys})[a] #break d1 |:#markup(system: {sys})[b] #break e1 | f1 |. ]");
            assert_eq!(names(&src), ["a end", "", "b start"], "{src}");
        }
        // Held by a note that lasts beyond its bar, and by a rest.
        assert_eq!(names("#part(violin)[ c'1. d2 |^\"a\" #break e1 ]"), ["a end", ""]);
        assert_eq!(names("#part(violin)[ c'2 d1. |^\"a\" #break e1 ]"), ["a end", ""]);
        assert_eq!(names("#part(violin)[ c'1 |: #markup[a] R1*2 |^\"b\" R1*2 :| ]"), ["a start, b end"]);
    }

    #[test]
    fn nearby_texts_move_out_a_row() {
        let t = texts(r#"#part(violin)[ c'8^"molto espressivo" d^"dolce" e f g2 ]"#, &Options::default());
        let a = t.iter().find(|i| i.text == "molto espressivo").unwrap();
        let b = t.iter().find(|i| i.text == "dolce").unwrap();
        assert!(b.y < a.y, "the second text goes up a row");
    }

    #[test]
    fn lower_voice_text_goes_below() {
        let t = texts(r#"#part(violin)[ #voices[ c''4-"up" d e f ][ c'4-"down" d e f ] ]"#, &Options::default());
        let up = t.iter().find(|i| i.text == "up").unwrap();
        let down = t.iter().find(|i| i.text == "down").unwrap();
        assert!(up.y < 0.0 && down.y > 0.0);
    }
}

#[cfg(test)]
mod spacing_tests {
    use crate::model::Dir;
    use super::Springs;
    use crate::pitch::Frac;

    fn eighths(mins: Vec<(usize, usize, f64)>) -> Springs {
        Springs { times: (0..8).map(|i| (Frac::new(i, 8), 0.0)).collect(), lead: 1.0, lead_gap: 0.0, gaps: vec![3.0; 8], mins, tail: 0.0 }
    }

    fn steps(sp: &Springs, s: f64) -> Vec<f64> {
        let (cols, w) = sp.place(s);
        let mut x: Vec<f64> = cols.iter().map(|c| c.1).collect();
        x.push(w);
        x.windows(2).map(|w| w[1] - w[0]).collect()
    }

    #[test]
    fn wide_text_stretches_evenly() {
        // Lyrics needing 4 between two eighths: the whole unit widens at s = 4/3.
        let sp = eighths(vec![(2, 3, 4.0)]);
        let s = sp.needed_stretch();
        assert!((s - 4.0 / 3.0).abs() < 1e-9);
        for g in steps(&sp, s) {
            assert!((g - 4.0).abs() < 1e-9);
        }
    }

    #[test]
    fn capped_stretch_spreads_over_the_span() {
        // A syllable pair two gaps apart needing 10: both gaps grow alike.
        let sp = eighths(vec![(2, 4, 10.0)]);
        let g = steps(&sp, 1.0);
        assert!((g[2] - 5.0).abs() < 1e-9 && (g[3] - 5.0).abs() < 1e-9);
        assert!((g[0] - 3.0).abs() < 1e-9 && (g[7] - 3.0).abs() < 1e-9);
    }

    #[test]
    fn double_barline_before_a_mid_bar_key_change() {
        // Vertical staff-high lines (barlines) and noteheads, by x.
        let lines = |src: &str| -> (Vec<f64>, Vec<f64>) {
            let out = crate::engrave(src, &crate::Options::default()).unwrap();
            let svg = &out.systems[0].svg;
            let attr = |tag: &str, name: &str| -> f64 {
                let Some(i) = tag.find(&format!(" {name}=\"")) else { return 0.0 };
                tag[i + name.len() + 3..].split('"').next().unwrap().parse().unwrap()
            };
            let (mut bars, mut heads) = (vec![], vec![]);
            for tag in svg.split('<').skip(1) {
                if tag.starts_with("use") && tag.contains("#g-notehead") {
                    heads.push(match tag.find("translate(") {
                        Some(i) => tag[i + 10..].split(' ').next().unwrap().parse().unwrap(),
                        None => attr(tag, "x"),
                    });
                } else if tag.starts_with("line") && attr(tag, "x1") == attr(tag, "x2") && (attr(tag, "y2") - attr(tag, "y1")).abs() > 3.9 {
                    bars.push(attr(tag, "x1"));
                }
            }
            bars.sort_by(f64::total_cmp);
            heads.sort_by(f64::total_cmp);
            (bars, heads)
        };
        let src = "#part(flute)[ c4 d #key(D) e f | g1 ]";
        let (on, heads) = lines(src);
        let (off, _) = lines(&format!("#set barlines(double-before-mid-bar-key-change: false)\n{src}"));
        assert_eq!(on.len(), off.len() + 2, "{on:?} {off:?}");
        // The two new lines stand between the second and third notes.
        let inner: Vec<_> = on.iter().filter(|x| **x > heads[1] && **x < heads[2]).collect();
        assert_eq!(inner.len(), 2, "{on:?} {heads:?}");
    }

    #[test]
    fn wide_barlines_keep_the_last_note_clear() {
        // Bars ending with single, double, end-repeat and final barlines:
        // the last note of each keeps the same room before the barline's ink.
        let out = crate::engrave("#part(flute)[ b4 b b b | b b b b || b b b b :| b b b b ]", &crate::Options::default()).unwrap();
        let svg = &out.systems[0].svg;
        let attr = |tag: &str, name: &str| -> f64 {
            let Some(i) = tag.find(&format!(" {name}=\"")) else { return 0.0 };
            tag[i + name.len() + 3..].split('"').next().unwrap().parse().unwrap()
        };
        let (mut heads, mut ink) = (vec![], vec![]);
        for tag in svg.split('<').skip(1) {
            if tag.starts_with("use") && tag.contains("#g-notehead") {
                let x = match tag.find("translate(") {
                    Some(i) => tag[i + 10..].split(' ').next().unwrap().parse().unwrap(),
                    None => attr(tag, "x"),
                };
                heads.push(x);
            } else if tag.starts_with("use") && tag.contains("#g-repeatDot") {
                ink.push(attr(tag, "x"));
            } else if tag.starts_with("rect") {
                ink.push(attr(tag, "x"));
            } else if tag.starts_with("line") && attr(tag, "x1") == attr(tag, "x2") && attr(tag, "stroke-width") > 0.15 && (attr(tag, "y2") - attr(tag, "y1")).abs() > 3.9 {
                ink.push(attr(tag, "x1") - 0.08);
            }
        }
        heads.sort_by(f64::total_cmp);
        assert_eq!(heads.len(), 16, "{heads:?}");
        let gaps: Vec<f64> = (0..4)
            .map(|b| {
                let last = heads[b * 4 + 3];
                ink.iter().filter(|&&x| x > last).fold(f64::MAX, |a, &x| a.min(x)) - last
            })
            .collect();
        for g in &gaps[1..] {
            assert!((g - gaps[0]).abs() < 0.4, "{gaps:?}");
        }
    }

    /// Left edge of each voice's event `ei` in a two-voice bar: (voice 0, voice 1).
    fn voice_lefts(src: &str, ei: usize) -> (f64, f64) {
        use crate::{engrave, Options};
        let out = engrave(src, &Options::default()).unwrap_or_else(|d| panic!("{d:?}"));
        let left = |v: usize| out.systems[0].links.iter().find(|l| l.what == crate::render::Drawn::Event && l.voice == v && l.event == ei).map(|l| l.bbox[0]).unwrap();
        (left(0), left(1))
    }

    thread_local! {
        /// Each event's stem direction, by staff and voice, from the last layout.
        pub(super) static STEMS: std::cell::RefCell<Vec<Vec<Vec<Option<Dir>>>>> = const { std::cell::RefCell::new(vec![]) };
    }

    /// The stem directions of the notes of the first staff, voice by voice
    /// (each source must be new to the test run: layouts are memoized).
    fn stems(src: &str) -> Vec<Vec<Dir>> {
        use crate::{engrave, Options};
        engrave(src, &Options::default()).unwrap_or_else(|d| panic!("{d:?}"));
        STEMS.with(|x| x.borrow()[0].iter().map(|v| v.iter().flatten().copied().collect()).collect())
    }

    #[test]
    fn a_later_voices_block_keeps_its_second_voice_below() {
        // Two `#voices` in one bar: each block's second voice stems down.
        let s = stems("#part(violin)[ #voices[ c'8. b16 ][<c, a' f'>4] a gs a f #voices[ a8. gs16 ][<bs, f'>4] f es f c ]");
        assert_eq!(s.len(), 3, "{s:?}");
        assert_eq!(s[1], vec![Dir::Down], "{s:?}");
        assert_eq!(s[2], vec![Dir::Down], "{s:?}");
        assert!(s[0][..2].iter().all(|&d| d == Dir::Up), "{s:?}");
    }

    #[test]
    fn music_after_a_voice_stops_is_stemmed_as_one_voice() {
        // The lower voice ends on beat 1: the rest of the bar is one voice,
        // so notes on the top line stem down.
        let s = stems("#part(violin)[ #voices[f'8. gs16][<c gs'>] f es f ds es4. trill f8 ]");
        assert_eq!(s[0][..2], [Dir::Up, Dir::Up], "{s:?}");
        assert!(s[0][2..].iter().all(|&d| d == Dir::Down), "{s:?}");
        // Where the other voice has a rest, the voices keep their sides.
        let s = stems("#part(violin)[ #voices[ f'4 e f e ][ c4 r2 c4 ] ]");
        assert!(s[0].iter().all(|&d| d == Dir::Up), "{s:?}");
    }

    #[test]
    fn voice_seconds_put_the_down_stem_note_left() {
        // Upper voice a second above: the up-stem note goes right.
        let (up, down) = voice_lefts("#part(violin)[ #voices[ d4 ][ c4 ] ]", 0);
        assert!(up > down + 0.5, "up {up} down {down}");
        // Crossing voices: still down-stem left, up-stem right.
        let (up, down) = voice_lefts("#part(violin)[ #voices[ c4 ][ d4 ] ]", 0);
        assert!(up > down + 0.5, "up {up} down {down}");
        let (up, down) = voice_lefts("#part(violin)[ #voices[ c4 ][ e4 ] ]", 0);
        assert!(up > down + 0.5, "up {up} down {down}");
        // Crossed by a third or more, the heads nest closer than a second's.
        let (su, sd) = voice_lefts("#part(violin)[ #voices[ c4 ][ d4 ] ]", 0);
        assert!(up - down < su - sd - 0.2, "third {} second {}", up - down, su - sd);
    }

    #[test]
    fn voice_unisons() {
        // Black heads share, whatever their flags.
        let (up, down) = voice_lefts("#part(violin)[ #voices[ c4 ][ c8 ] ]", 0);
        assert!((up - down).abs() < 0.2, "up {up} down {down}");
        // A half against a quarter cannot share: the up-stem note goes right.
        let (up, down) = voice_lefts("#part(violin)[ #voices[ c2 ][ c4 ] ]", 0);
        assert!(up > down + 0.5, "up {up} down {down}");
        // A dotted note against an undotted one goes right.
        let (up, down) = voice_lefts("#part(violin)[ #voices[ c4 ][ c4. ] ]", 0);
        assert!(down > up + 0.5, "up {up} down {down}");
    }

    #[test]
    fn alternate_altered_unisons_start_away_from_the_stem_tip() {
        // Noteheads as (x, y), sorted left to right.
        let heads = |src: &str| -> Vec<(f64, f64)> {
            let out = crate::engrave(src, &crate::Options::default()).unwrap();
            let mut v: Vec<(f64, f64)> = out.systems[0]
                .svg
                .split('<')
                .filter(|t| t.starts_with("use") && t.contains("#g-notehead"))
                .map(|t| {
                    let i = t.find("translate(").unwrap();
                    let mut it = t[i + 10..].split([' ', ')']).map(|n| n.parse::<f64>().unwrap());
                    (it.next().unwrap(), it.next().unwrap())
                })
                .collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            v
        };
        let alt = "#set accidentals(altered-unison-chords: alternate)\n";
        // Stem down: the top unison goes right, the bottom one left (as Dorico).
        let h = heads(&format!("{alt}#part(violin)[ <bf' b df d>2 ]"));
        assert_eq!(h.len(), 4);
        assert!(h[0].1 > h[3].1, "{h:?}");
        // Stem up: mirrored, the bottom unison goes right.
        let h = heads(&format!("{alt}#part(violin)[ <e, es g gs>2 ]"));
        assert!(h[0].1 < h[3].1, "{h:?}");
    }

    #[test]
    fn voice_dotted_seconds() {
        // Only the down-stem note dotted: it goes right, clear of its dot.
        let (up, down) = voice_lefts("#part(violin)[ #voices[ d8 ][ c4. ] ]", 0);
        assert!(down > up + 0.5, "up {up} down {down}");
        // Both dotted: the usual order, without room for the left dot.
        let (up, down) = voice_lefts("#part(violin)[ #voices[ d4. ][ c4. ] ]", 0);
        assert!(up > down + 0.5 && up < down + 2.0, "up {up} down {down}");
    }
}

#[cfg(test)]
mod organ_tests {
    use crate::{engrave, Options};

    /// How many braces a score's first system has, and the lengths of its
    /// vertical lines at least a staff high (the system's own line first).
    fn drawn(src: &str) -> (usize, Vec<f64>) {
        let out = engrave(src, &Options::default()).unwrap();
        let svg = &out.systems[0].svg;
        let attr = |tag: &str, name: &str| -> f64 {
            let Some(i) = tag.find(&format!(" {name}=\"")) else { return 0.0 };
            tag[i + name.len() + 3..].split('"').next().unwrap().parse().unwrap()
        };
        let braces = svg.matches("<use xlink:href=\"#g-brace\"").count();
        let lines = svg.split('<').filter(|t| t.starts_with("line") && attr(t, "x1") == attr(t, "x2")).map(|t| attr(t, "y2") - attr(t, "y1")).filter(|h| *h > 3.9).collect();
        (braces, lines)
    }

    fn organ(set: &str, staves: &[&str]) -> (usize, Vec<f64>) {
        drawn(&format!("{set}\n#part(organ)[ {} ]", staves.iter().map(|m| format!("#staff[ {m} ]")).collect::<String>()))
    }

    #[test]
    fn the_pedal_staff_has_its_own_barlines_and_no_brace() {
        let (braces, l) = organ("", &["c4 d e f | g1", "c1 | c1", "c,1 | c1"]);
        assert_eq!(braces, 1);
        // The system's line, then each barline: the manuals', the pedals'.
        assert_eq!(l.len(), 5, "{l:?}");
        assert!(l[0] > l[1] && l[1] > 8.0 && (l[2] - 4.0).abs() < 0.01, "{l:?}");
        assert_eq!(l[1..3], l[3..5]);
        // `all` joins every staff.
        let (braces, l) = organ("#set barlines(connect: all)", &["c4 d e f | g1", "c1 | c1", "c,1 | c1"]);
        assert_eq!((braces, l.len()), (1, 3));
        assert!(l.iter().all(|h| *h == l[0]), "{l:?}");
    }

    #[test]
    fn barlines_inside_a_bar_leave_the_pedal_staff_apart() {
        let (_, l) = organ("", &["c4 d |! e f", "c2 |! c", "c,2 |! c"]);
        assert!(l[1..].iter().all(|h| *h < l[0]), "{l:?}");
    }

    #[test]
    fn organ_manuals_alone_are_joined() {
        let (braces, l) = organ("", &["c4 d e f | g1", "c1 | c1"]);
        assert_eq!((braces, l.len()), (1, 3));
        assert!(l.iter().all(|h| *h == l[0]), "{l:?}");
    }

    #[test]
    fn each_pair_of_manual_staves_is_a_group() {
        let (braces, l) = organ("", &["c1", "c1", "c1", "c1", "c,1"]);
        assert_eq!((braces, l.len()), (2, 4), "{l:?}");
        // Without pairs, the manuals stay together.
        assert_eq!(organ("", &["c1", "c1", "c1", "c,1"]).0, 1);
    }

    #[test]
    fn a_player_changing_to_the_organ_keeps_the_grouping() {
        let (braces, l) = drawn("#part(p, instrument: organ)[ #staff[ c1 | #instrument-change(piano) c1 ] #staff[ c1 | c1 ] #staff[ c,1 | r1 ] ]");
        assert!(braces >= 1 && l[1..].iter().all(|h| *h < l[0]), "{l:?}");
    }
}
