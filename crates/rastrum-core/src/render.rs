//! Drawing primitives and SVG serialization.
//!
//! Each engraved system becomes an SVG containing only paths (SMuFL glyphs are
//! embedded as `<path>` definitions), plus a list of [`TextItem`]s. Text is kept
//! out of the SVG so that the host (Typst) can typeset it in the document's own
//! fonts; set `embed_text` to also write `<text>` elements for standalone use.

use std::collections::BTreeSet;
use std::fmt::Write;

use serde::Serialize;

use crate::glyphs::{glyph, GlyphData};
use crate::measure::{Extent, Text};
use crate::rules::FieldValue;
use crate::tweak::{self, Tweak};
use crate::Diagnostic;

#[derive(Clone, Debug, Serialize)]
pub struct TextItem {
    pub x: f64,
    /// Baseline position.
    pub y: f64,
    /// How far it moves down when the staves are spread (see [`Spread`]).
    #[serde(skip_serializing_if = "is_still")]
    pub rise: f64,
    /// How far it moves up when they are as close as they may be.
    #[serde(skip_serializing_if = "is_still")]
    pub close: f64,
    pub text: String,
    /// Font size in staff spaces.
    pub size: f64,
    /// "start", "middle" or "end".
    pub anchor: &'static str,
    /// "normal", "italic", "bold" or "bold-italic".
    pub style: &'static str,
    /// Semantic role, so hosts can style categories: "lyric", "chord", "name",
    /// "tempo", "expression", "system-text", "measure-number", "rehearsal",
    /// "tuplet", "ottava", "volta".
    pub role: &'static str,
    /// `text` is Typst markup (`*bold*`, `_emphasis_`), not plain text.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub markup: bool,
    /// More named arguments for Typst's `text()`, as Typst source (`fill: red`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub args: String,
    /// The set and show rules that apply: an index into [`Output::scopes`].
    #[serde(skip_serializing_if = "is_zero")]
    pub scope: u32,
    /// A frame round the text (rehearsal marks, bar numbers), drawn by the
    /// host as part of the text, so that show rules reach it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enclosure: Option<Enclosure>,
    /// The text as plain characters, for hosts that cannot evaluate the
    /// markup (standalone SVG): chord symbols, whose markup draws them.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub plain: String,
    /// The key and size the text was laid out with (see [`crate::measure`]):
    /// an ossia staff is reduced afterwards.
    #[serde(skip)]
    pub(crate) probe: Option<(u128, f64)>,
    /// What show rules can select it by, besides what it says (see
    /// [`crate::rules::Field`]).
    #[serde(skip)]
    pub(crate) fields: Vec<(&'static str, FieldValue)>,
    /// The scope it was laid out with, where rules with fields gave it
    /// another one since (see `rules::resolve_fields`).
    #[serde(skip)]
    pub(crate) laid_out_scope: Option<u32>,
    /// How it is adjusted (see [`crate::tweak`]).
    #[serde(flatten)]
    pub fx: TextFx,
}

/// The adjustment of a text (`#text(rotate: 10deg, opacity: 50%)[dolce]`):
/// applied to the text as the host typeset it.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct TextFx {
    /// The matrix `[a, b, c, d]` (as in SVG) about the point the text is
    /// placed by, (`x`, `y`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<[f64; 4]>,
    /// `#rrggbb`: wins over the colour rules give it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
}

/// The adjustment of a line of text the host sets itself (`#attacca`), about
/// the end of its baseline.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct LineFx {
    /// Where that point moves to, in staff spaces.
    pub dx: f64,
    pub dy: f64,
    #[serde(flatten)]
    pub fx: TextFx,
}

impl LineFx {
    /// Size of the text in staff spaces, about.
    const SIZE: f64 = 2.2;

    /// `None` for a tweak that changes nothing.
    pub(crate) fn new(tweak: &Tweak, text: &str) -> Option<LineFx> {
        if tweak.is_plain() {
            return None;
        }
        let e = Text::plain("tacet", 0, text, Self::SIZE).extent();
        let [a, b, c, d, dx, dy] = tweak.matrix([-e.width, -e.above, 0.0, e.below], Some((0.0, 0.0)));
        let transform = ([a, b, c, d] != [1.0, 0.0, 0.0, 1.0]).then_some([a, b, c, d]);
        let opacity = if tweak.hide { 0.0 } else { tweak.opacity };
        Some(LineFx { dx, dy, fx: TextFx { transform, color: tweak.color.clone(), opacity: (opacity < 1.0).then_some(opacity) } })
    }
}

impl TextItem {
    /// What it says, without formatting.
    pub(crate) fn plain_text(&self) -> std::borrow::Cow<'_, str> {
        if !self.plain.is_empty() {
            self.plain.as_str().into()
        } else if self.markup {
            markup_plain(&self.text).into()
        } else {
            self.text.as_str().into()
        }
    }
}

/// The frame of an enclosed text, in staff spaces. The host draws it round
/// the text: `box` with `pad` (left, top, right, bottom) round the text's
/// cap height; `circle` as an ellipse of radii `rx`, `ry` centred on the
/// text, `cy` above the baseline. `rect` is the frame as the engraver
/// estimated it (left, top, right, bottom), for hosts that draw it themselves.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Enclosure {
    pub shape: &'static str,
    pub stroke: f64,
    pub pad: [f64; 4],
    pub rx: f64,
    pub ry: f64,
    pub cy: f64,
    pub rect: [f64; 4],
}

impl Enclosure {
    /// True for the shapes that draw something.
    pub(crate) fn draws(shape: &str) -> bool {
        matches!(shape, "box" | "circle")
    }

    /// The frame `shape` round a text of extent `t` at font size `size`, and
    /// how far it reaches above and below the text's baseline (without its
    /// stroke). `None` for a shape that draws nothing. Its `rect` is left for
    /// the caller, who knows where the text is.
    pub(crate) fn around(shape: &str, t: Extent, size: f64, stroke: f64, pad_x: f64) -> Option<(Self, f64, f64)> {
        let cap = size * 0.7;
        // What a show rule adds: a larger size, inside the enclosure, or a
        // frame of its own round it, which reaches below the baseline too.
        let (more, low) = ((t.above - size * 0.75).max(0.0), t.lower(size).max(0.0));
        match shape {
            "box" => {
                let pad = [pad_x, size * 0.15, pad_x, size * 0.25];
                Some((Enclosure { shape: "box", stroke, pad, rx: 0.0, ry: 0.0, cy: 0.0, rect: [0.0; 4] }, cap + pad[1] + more, pad[3] + low))
            }
            "circle" => {
                // A circle for one or two characters, an ellipse for longer
                // labels. The host enlarges it for larger letters.
                let ry = size * 0.62;
                let cy = size * 0.33;
                let k = 1.0 + (more - low).max(0.0) / cap;
                let rx = (t.width / 2.0 + pad_x + 0.05).max(ry * k);
                let pad = [rx - t.width / 2.0, cy + ry - cap, rx - t.width / 2.0, ry - cy];
                Some((Enclosure { shape: "circle", stroke, pad, rx, ry, cy, rect: [0.0; 4] }, (cy + ry) * k + more.min(low), (ry - cy) * k + low))
            }
            _ => None,
        }
    }
}

impl Enclosure {
    /// [`Enclosure::around`] a block of lines, with more room above and below.
    pub(crate) fn around_block(shape: &str, t: Extent, size: f64, stroke: f64, pad_x: f64) -> Option<(Self, f64, f64)> {
        let more = size * 0.15;
        Self::around(shape, t, size, stroke, pad_x).map(|(mut e, up, down)| {
            e.pad[1] += more;
            e.pad[3] += more;
            (e, up + more, down + more)
        })
    }
}

fn is_still(v: &f64) -> bool {
    *v == 0.0
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A dynamic (`p`, `sfz`) for use inside staff or system text (`#p` in
/// markup): SMuFL glyphs as an SVG, measured in staff spaces from the
/// baseline.
#[derive(Clone, Debug, Serialize)]
pub struct InlineGlyphs {
    /// The ink, from `left` to `left + ink`.
    pub svg: String,
    /// Advance width: where the text after it starts.
    pub width: f64,
    /// Left edge of the ink from the origin (negative when it hangs left).
    pub left: f64,
    pub ink: f64,
    pub ascent: f64,
    pub descent: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SystemOut {
    pub width: f64,
    pub height: f64,
    pub svg: String,
    pub texts: Vec<TextItem>,
    /// Vertical position of each staff's middle line within the system.
    pub staves: Vec<f64>,
    /// First and last measure numbers in this system.
    pub measures: (i32, i32),
    /// The system ends in the middle of a bar, in a part score: keep it on
    /// a page with the next, so that no bar is divided between two pages
    /// (Gould, p. 490).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_with_next: bool,
    /// How long the player has to turn the page after this system, in seconds
    /// at the tempo there: the rests at its end and at the start of the next.
    /// Only where pages end at rests (`layout.page-turns`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<f64>,
    /// The white space inside the system's top and bottom edges, on average
    /// over its width: how far off the music seems, where one high or low
    /// note makes the system taller. Pages are balanced by it (`page.justify`).
    pub air: (f64, f64),
    /// How to draw the system with its staves farther apart, where it has
    /// several and its page may be filled (`page.justify`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spread: Option<Spread>,
    /// The divider to draw between this system and the one above it, when
    /// both are on the same page (`system-dividers`). `None` for the first
    /// system of a movement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub divider: Option<InlineGlyphs>,
    /// Dynamics that this system's markup texts name (`#p`), by name.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub dynamics: std::collections::BTreeMap<String, InlineGlyphs>,
    /// Music font glyphs that chord symbols draw (`#cs-glyph("…")` in their
    /// markup), by SMuFL name, in staff spaces of the music font.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub glyphs: std::collections::BTreeMap<String, InlineGlyphs>,
    /// Where each note, rest and other event is drawn, and where it is written
    /// in the source: the preview's map from the page to the source and back.
    /// Hosts that need it (the CLI's preview, the language server) read it
    /// from the engraving; it is not serialized, so Typst never sees it.
    #[serde(skip)]
    pub links: Vec<SourceLink>,
}

/// How to draw a system with its staves farther apart, or closer, without the engraver:
/// the host decides how high systems are when it knows their pages. Spread by
/// `x` staff spaces, the system is `weight * x` higher, each number of the SVG
/// in `edits` grows by its rate times `x`, and texts move down by theirs
/// ([`TextItem::rise`]). Closed up by `x`, from 0 to 1 (as close as they may
/// be), it is `close * x` lower, and its numbers and texts go the other way by
/// their second rate ([`TextItem::close`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Spread {
    pub weight: f64,
    pub close: f64,
    /// Where the number starts and ends in the SVG (in bytes), its value, and
    /// how fast it grows, and shrinks when the staves close up.
    pub edits: Vec<(usize, usize, f64, f64, f64)>,
}

/// The attribute that names a system's SVG however far it is spread.
const SYSTEM_ID: &str = " data-system=\"";

impl Spread {
    /// Compare a system, the drawing `svg` of the canvas `near`, with the same
    /// one spread `by` times as far as each of the two ways say: by how much
    /// a system grows, its canvas and its drawing. Names the SVG (see
    /// [`system_id`]) and says how fast the texts and links of `near` move.
    pub(crate) fn between(svg: &mut String, near: &mut Canvas, ways: [(f64, Option<(Canvas, String)>); 2], by: f64) -> Option<Spread> {
        let id = format!("{SYSTEM_ID}{:032x}\"", crate::incremental::hash128(svg.as_str()));
        svg.insert_str("<svg".len(), &id);
        let [weight, close] = [ways[0].0, ways[1].0];
        let mut edits: std::collections::BTreeMap<usize, (usize, f64, [f64; 2])> = Default::default();
        for (k, (_, far)) in ways.into_iter().enumerate() {
            let Some((far, mut far_svg)) = far else { continue };
            far_svg.insert_str("<svg".len(), &id);
            let changes = number_changes(svg, &far_svg, by);
            debug_assert!(changes.is_some() && near.texts.len() == far.texts.len() && near.links.len() == far.links.len(), "a spread system is drawn otherwise");
            for (from, to, v, rate) in changes? {
                edits.entry(from).or_insert((to, v, [0.0; 2])).2[k] = rate;
            }
            for (t, g) in near.texts.iter_mut().zip(&far.texts) {
                *[&mut t.rise, &mut t.close][k] = (g.y - t.y) / by;
            }
            for (l, g) in near.links.iter_mut().zip(&far.links) {
                *[&mut l.rise, &mut l.close][k] = (g.bbox[1] - l.bbox[1]) / by;
            }
        }
        let edits = edits.into_iter().map(|(from, (to, v, [rise, close]))| (from, to, v, rise, close)).collect();
        Some(Spread { weight, close, edits })
    }

    /// The system's `svg` spread by `x`, or closed up by `-x` where that is
    /// negative.
    pub fn svg(&self, svg: &str, x: f64) -> String {
        let mut out = String::with_capacity(svg.len() + 64);
        let mut at = 0;
        for &(from, to, v, rise, close) in &self.edits {
            out.push_str(&svg[at..from]);
            out.push_str(&f(v + if x < 0.0 { close } else { rise } * x));
            at = to;
        }
        out.push_str(&svg[at..]);
        out
    }
}

/// The name of a system that can be spread, from its SVG: the same however
/// far it is.
pub fn system_id(svg: &[u8]) -> Option<u128> {
    let id = svg.strip_prefix(b"<svg")?.strip_prefix(SYSTEM_ID.as_bytes())?.get(..32)?;
    u128::from_str_radix(std::str::from_utf8(id).ok()?, 16).ok()
}

/// The numbers that differ between two drawings that are otherwise the same:
/// where each is in `a`, its value there, and the difference over `by`.
fn number_changes(a: &str, b: &str, by: f64) -> Option<Vec<(usize, usize, f64, f64)>> {
    let number = |s: &[u8], i: usize| {
        let len = s[i..].iter().take_while(|c| c.is_ascii_digit() || matches!(c, b'.' | b'-')).count();
        std::str::from_utf8(&s[i..i + len]).ok()?.parse::<f64>().ok().map(|v| (i + len, v))
    };
    let (x, y) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    let mut out = vec![];
    while i < x.len() && j < y.len() {
        match (number(x, i), number(y, j)) {
            (Some((ie, u)), Some((je, v))) => {
                if u != v {
                    out.push((i, ie, u, ((v - u) / by * 1e6).round() / 1e6));
                }
                (i, j) = (ie, je);
            }
            _ if x[i] == y[j] => (i, j) = (i + 1, j + 1),
            _ => return None,
        }
    }
    (i == x.len() && j == y.len()).then_some(out)
}

impl Output {
    /// What an engraving of a score says before it has any systems.
    pub(crate) fn of(score: &crate::model::Score, style: &crate::style::Style, page: &PageOut) -> Output {
        Output {
            width: page.line_width,
            systems: vec![],
            header: score.header.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect(),
            parts: score.parts.iter().map(|p| p.name.clone()).collect(),
            labels: vec![],
            part_scores: vec![],
            page: page.clone(),
            style: style.clone(),
            scopes: vec![],
            movements: vec![],
            typst: vec![],
            diagnostics: vec![],
            long_bars: vec![],
        }
    }
}

/// A drawn event and its place in the source. Coordinates are in staff
/// spaces from the system's top left, like the system's SVG.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SourceLink {
    /// The box around what was drawn (for an event: head, stem, dots,
    /// articulations): left, top, right, bottom.
    pub bbox: [f64; 4],
    /// How far it moves down when the staves are spread (see [`Spread`]).
    pub rise: f64,
    /// How far it moves up when they are as close as they may be.
    pub close: f64,
    /// Where in the laid-out score it comes from: the staff, voice and
    /// event (those that `what` needs), and what of them was drawn. Layout
    /// is reused across edits that move music in the source without
    /// changing it, so the source position is filled in after layout from
    /// the current score (see [`resolve_links`]).
    pub staff: usize,
    pub voice: usize,
    pub event: usize,
    #[serde(skip)]
    pub what: Drawn,
    /// File (relative to the main file's folder, "" for the main file),
    /// byte range in it, and line and column (from 1) of the start.
    pub file: String,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}

/// What a [`SourceLink`] points at. Event-bound ones name the event in the
/// link's `staff`, `voice` and `event`; voice-bound ones its `staff` and
/// `voice`; staff-bound ones its `staff`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Drawn {
    /// The event itself: a note, rest, chord, spacer or bar repeat.
    #[default]
    Event,
    /// Its `n`th dynamic, staff text or verse's syllable; its chord
    /// symbol, pedal mark, tie.
    Dynamic(usize),
    Text(usize),
    Lyric(usize),
    ChordSymbol,
    Pedal,
    Tie,
    /// Its `n`th playing technique (a slide, a bend).
    Technique(usize),
    HarpPedals,
    HarpLevers,
    /// Its `n`th drawbar setting; the ottava bracket starting at it; the
    /// label of the cue starting at it.
    Drawbars(usize),
    /// Its `n`th stop-jamb diagram.
    StopJamb(usize),
    Ottava,
    CueLabel,
    /// The `n`th slur, hairpin, line, vertical line, text line (`#sul`,
    /// `#barre`), tuplet or bar count of the voice.
    Slur(usize),
    Hairpin(usize),
    Line(usize),
    VLine(usize),
    TextLine(usize),
    Tuplet(usize),
    Count(usize),
    /// The staff's clef, key signature, meter or barline in effect at a time.
    Clef(crate::pitch::Frac),
    Key(crate::pitch::Frac),
    Time(crate::pitch::Frac),
    Barline(crate::pitch::Frac),
    /// The staff's part (its name, a clef nothing writes).
    Part,
    /// The tuning or capo label of the staff's part at a time.
    Tuning(crate::pitch::Frac),
    Capo(crate::pitch::Frac),
    /// The volta starting at the score's `n`th measure.
    Volta(usize),
    /// The score's `n`th mark (tempo, rehearsal mark, segno, coda, system
    /// text), its `n`th system-wide chord symbol, and the number of its
    /// `n`th measure (linked to the first note of the measure).
    Mark(usize),
    SystemChord(usize),
    BarNumber(usize),
}

/// Where a link's drawing is written in the source, if anywhere.
fn link_span(l: &SourceLink, score: &crate::model::Score) -> Option<crate::ast::Span> {
    use crate::model::StaffSources;
    let staff = score.staves.get(l.staff);
    let voice = staff.and_then(|s| s.voices.get(l.voice));
    let event = voice.and_then(|v| v.events.get(l.event));
    let ev_span = event.map(|e| e.span);
    let written = |s: crate::ast::Span| (s != crate::ast::Span::default()).then_some(s);
    let found = match l.what {
        Drawn::Event => ev_span,
        Drawn::Dynamic(n) => event.and_then(|e| e.dynamic_spans.get(n).copied()).and_then(written).or(ev_span),
        Drawn::Text(n) => event.and_then(|e| e.texts.get(n)).map(|m| m.span.0).and_then(written).or(ev_span),
        Drawn::Lyric(n) => event.and_then(|e| e.lyrics.get(n)).and_then(|l| l.as_ref()).map(|l| l.span).and_then(written).or(ev_span),
        Drawn::ChordSymbol => event.map(|e| e.chord_span).and_then(written).or(ev_span),
        Drawn::Pedal => event.map(|e| e.pedal_span).and_then(written).or(ev_span),
        Drawn::Technique(n) => event.and_then(|e| e.techniques.get(n)).map(|t| t.1).and_then(written).or(ev_span),
        Drawn::Tie => event.map(|e| e.tie_span).and_then(written).or(ev_span),
        Drawn::Drawbars(n) => event.and_then(|e| e.drawbar_spans.get(n).copied()).and_then(written).or(ev_span),
        Drawn::StopJamb(n) => event.and_then(|e| e.stop_jambs.get(n)).map(|j| j.1).and_then(written).or(ev_span),
        Drawn::Ottava => event.map(|e| e.ottava_span).and_then(written).or(ev_span),
        Drawn::CueLabel => event.map(|e| e.cue_span).and_then(written).or(ev_span),
        Drawn::HarpPedals => event.and_then(|e| e.harp_pedals.as_ref()).map(|p| p.span).and_then(written).or(ev_span),
        Drawn::HarpLevers => event.and_then(|e| e.levers.as_ref()).map(|l| l.span).and_then(written).or(ev_span),
        Drawn::Slur(n) => {
            let v = voice?;
            let &(a, _) = v.slurs.get(n)?;
            // The slurs from the same note are opened in the order they close.
            let k = v.slurs[..n].iter().filter(|s| s.0 == a).count();
            let e = v.events.get(a)?;
            e.slur_spans.get(k).or(e.slur_spans.first()).copied().or(Some(e.span))
        }
        Drawn::Hairpin(n) => voice.and_then(|v| v.hairpins.get(n)).map(|h| h.span),
        Drawn::Line(n) => voice.and_then(|v| v.lines.get(n)).map(|h| h.span),
        Drawn::VLine(n) => voice.and_then(|v| v.vlines.get(n)).map(|h| h.span),
        Drawn::TextLine(n) => voice.and_then(|v| v.text_lines.get(n)).map(|h| h.span),
        Drawn::Tuplet(n) => voice.and_then(|v| v.tuplets.get(n)).map(|h| h.span),
        Drawn::Count(n) => voice.and_then(|v| v.counts.get(n)).map(|h| h.span),
        Drawn::Clef(t) => staff.and_then(|s| StaffSources::at(&s.sources.clefs, t).or(Some(s.sources.part))),
        Drawn::Key(t) => staff.and_then(|s| StaffSources::at(&s.sources.keys, t)),
        Drawn::Time(t) => staff.and_then(|s| StaffSources::at(&s.sources.times, t)),
        Drawn::Barline(t) => staff.and_then(|s| s.sources.bars.iter().find(|b| b.0 == t).map(|b| b.1)),
        Drawn::Part => staff.map(|s| s.sources.part),
        Drawn::Tuning(t) | Drawn::Capo(t) => {
            let st = staff?;
            let part = score.parts.get(st.part)?;
            let Some(fr) = part.frets.as_ref() else {
                return part.bowed.iter().flat_map(|b| &b.1.tuning_spans).find(|x| x.0 == t).map(|x| x.1).or(Some(st.sources.part)).and_then(written);
            };
            let (first, second) = if matches!(l.what, Drawn::Tuning(_)) { (&fr.tuning_spans, &fr.capo_spans) } else { (&fr.capo_spans, &fr.tuning_spans) };
            // The opening label holds both: the tuning, else the capo.
            let exact = |list: &[(crate::pitch::Frac, crate::ast::Span)]| list.iter().find(|x| x.0 == t).map(|x| x.1);
            exact(first).or_else(|| exact(second)).or(Some(st.sources.part))
        }
        Drawn::Volta(m) => score.measures.get(m).map(|m| m.volta_span),
        Drawn::Mark(n) => score.mark_spans.get(n).copied().or_else(|| match score.marks.get(n) {
            Some((_, crate::model::Mark::Text(m))) => Some(m.span.0),
            _ => None,
        }),
        Drawn::SystemChord(n) => score.chord_spans.get(n).copied(),
        Drawn::BarNumber(m) => {
            // The first thing written in the measure, on the link's staff.
            let start = score.measures.get(m)?.start;
            staff?.voices.iter().flat_map(|v| &v.events).filter(|e| e.time == start && e.span != crate::ast::Span::default()).map(|e| e.span).min_by_key(|s| s.start)
        }
    };
    found.and_then(written)
}

/// Fill in each link's source position from the score its systems were laid
/// out from. Links to what has no place in the source are dropped.
pub fn resolve_links(systems: &mut [SystemOut], score: &crate::model::Score, sources: &crate::source::Sources) {
    for sys in systems {
        sys.links.retain_mut(|l| {
            let Some(span) = link_span(l, score) else { return false };
            let (file, line, column, start, end) = sources.locate(span.start, span.end);
            (l.file, l.line, l.column, l.start, l.end) = (file, line, column, start, end);
            true
        });
    }
}

/// Resolved page geometry (from the style's page settings).
#[derive(Clone, Debug, Serialize)]
pub struct PageOut {
    /// Paper size in mm; `None` = fit to the content (`auto`).
    pub width_mm: Option<f64>,
    pub height_mm: Option<f64>,
    pub margin_top_mm: f64,
    pub margin_right_mm: f64,
    pub margin_bottom_mm: f64,
    pub margin_left_mm: f64,
    /// Extra margin on the bound edge (`page.gutter`), with a binding.
    pub gutter_mm: f64,
    /// Staff space (rastral size) in mm.
    pub staff_space_mm: f64,
    /// Width available to each system, in staff spaces.
    pub line_width: f64,
    /// Systems are as wide as their content (auto page width).
    pub fit_width: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Output {
    /// System width used for line breaking, in staff spaces.
    pub width: f64,
    pub systems: Vec<SystemOut>,
    pub header: serde_json::Map<String, serde_json::Value>,
    /// Names of the engraved parts.
    pub parts: Vec<String>,
    /// Labels of every part in the project (`violin1`), engraved or not.
    pub labels: Vec<String>,
    /// Labels of the parts that get a part score (see `#set part(@a, @b, …)`).
    pub part_scores: Vec<String>,
    pub page: PageOut,
    /// The effective style (defaults + score + host overrides).
    pub style: crate::style::Style,
    /// The set and show rules for text: for each scope, the rules in effect,
    /// outermost first. Scope 0 holds Rastrum's default rules and the score's
    /// (the title block and bar numbers use it); texts under rules written
    /// in music name their scope in [`TextItem::scope`].
    pub scopes: Vec<Vec<crate::rules::RuleOut>>,
    /// In a work with movements, one entry per engraved movement, in order.
    /// Empty for a work written without `#movement` blocks.
    pub movements: Vec<MovementOut>,
    /// The ```` ```typst … ``` ```` blocks of the score, in the order the host
    /// evaluates them: each sees what those before it define, and the
    /// score's markup and rules see what all of them do.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub typst: Vec<crate::embed::TypstOut>,
    pub diagnostics: Vec<Diagnostic>,
    /// Bars too wide for a system, and where to divide each between
    /// systems (`layout.split-long-bars`): the host builds the score again
    /// with these breaks. Empty when every bar fits.
    #[serde(skip)]
    pub long_bars: Vec<crate::pitch::Frac>,
}

/// One movement of an engraved work: its heading and which systems are its.
#[derive(Clone, Debug, Serialize)]
pub struct MovementOut {
    /// Position in the work, from 1.
    pub number: usize,
    pub handle: Option<String>,
    /// The movement's full name (`Adagio`).
    pub title: Option<String>,
    /// The heading as printed: number and name (`II. Adagio`).
    pub heading: String,
    /// The movement's own header fields (`subtitle`, `composer`, `poet`, …).
    pub header: serde_json::Map<String, serde_json::Value>,
    /// Index of its first system in `systems`, and how many it has.
    pub first_system: usize,
    pub systems: usize,
    /// How it starts: `none` (the first), `system`, `page` or `odd-page`.
    pub start: String,
    /// In a part score: the player does not play in this movement.
    pub tacet: bool,
    /// Text printed instead of music for a tacet movement (a movement with no part for this player).
    pub tacet_text: String,
    /// A line naming the players who are tacet (`movements.tacet-list`).
    pub tacet_list: Option<String>,
    /// Text after the last bar when the movement ends `#attacca`.
    pub attacca: Option<String>,
    /// How that text is adjusted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attacca_fx: Option<LineFx>,
    /// Heading size in points and alignment, from the movement's style.
    pub heading_size: f64,
    pub heading_align: String,
    /// Extra space above the heading when it starts mid-page, in staff spaces.
    pub gap: f64,
    /// The rules for its heading: an index into [`Output::scopes`].
    pub scope: u32,
}

impl Output {
    /// All systems stacked into one standalone SVG with embedded text, `gap`
    /// staff spaces apart, `scale` output units per staff space. Used for the
    /// documentation and quick previews.
    pub fn to_combined_svg(&self, gap: f64, scale: f64) -> String {
        let width = self.systems.iter().map(|s| s.width).fold(0.0, f64::max);
        let mut y = 0.0;
        let mut defs = BTreeSet::new();
        let mut body = String::new();
        let font = escape(&self.style.text.font);
        for si in 0..=self.systems.len() {
            // Movement headings above each movement's first system (tacet
            // movements have none of their own).
            for m in self.movements.iter().filter(|m| m.first_system == si) {
                let line = if m.tacet { format!("{} – {}", m.heading, m.tacet_text) } else { m.heading.clone() };
                if line.is_empty() {
                    continue;
                }
                if y > 0.0 {
                    y += m.gap;
                }
                let size = 3.2;
                y += size;
                let (x, anchor) = if m.heading_align == "center" { (width / 2.0, r#" text-anchor="middle""#) } else { (0.0, "") };
                write!(body, r##"<text x="{}" y="{}"{anchor} font-family="{font}, serif" font-size="{}" font-weight="bold" fill="#000">{}</text>"##, f(x), f(y), f(size), escape(&line)).unwrap();
                y += size * 0.6;
            }
            let Some(sys) = self.systems.get(si) else { break };
            if let Some(d) = &sys.divider {
                // Midway between the systems, with room for the strokes.
                let h = d.ascent + d.descent;
                let extra = (h + 1.0 - gap).max(0.0);
                y += extra;
                let top = y - (gap + extra + h) / 2.0;
                if let Some((defs_in, rest)) = d.svg.split_once("<defs>").and_then(|x| x.1.split_once("</defs>")) {
                    defs.extend(defs_in.split("/>").filter(|p| !p.is_empty()).map(|p| format!("{p}/>")));
                    let inner = rest.strip_suffix("</svg>").unwrap_or(rest);
                    let side = self.style.system_dividers.side.as_str();
                    for (on, x) in [(side != "right", 0.0), (side != "left", width - d.ink)] {
                        if on {
                            write!(body, r#"<g transform="translate({} {})">{inner}</g>"#, f(x), f(top + d.ascent)).unwrap();
                        }
                    }
                }
            }
            if let Some((d, rest)) = sys.svg.split_once("<defs>").and_then(|x| x.1.split_once("</defs>")) {
                for p in d.split("/>").filter(|p| !p.is_empty()) {
                    defs.insert(format!("{p}/>"));
                }
                let inner = rest.strip_suffix("</svg>").unwrap_or(rest);
                write!(body, r#"<g transform="translate(0 {})">{inner}"#, f(y)).unwrap();
            }
            body.push_str(&text_elements(&sys.texts, &self.style.text.font));
            body.push_str("</g>");
            y += sys.height + gap;
            for m in self.movements.iter().filter(|m| m.systems > 0 && m.first_system + m.systems - 1 == si) {
                if let Some(t) = &m.attacca {
                    let (x, y0) = (sys.width, y - gap + 0.5);
                    if let Some(l) = &m.attacca_fx {
                        let [a, b, c, d] = l.fx.transform.unwrap_or([1.0, 0.0, 0.0, 1.0]);
                        let matrix = [a, b, c, d, x + l.dx - a * x - c * y0, y0 + l.dy - b * x - d * y0];
                        body.push_str(&open_group(&Fx { matrix, color: l.fx.color.clone(), opacity: l.fx.opacity.unwrap_or(1.0) }));
                    }
                    write!(body, r##"<text x="{}" y="{}" font-family="{font}, serif" font-size="2.2" font-style="italic" text-anchor="end"{}>{}</text>"##, f(x), f(y0), if m.attacca_fx.is_some() { "" } else { r##" fill="#000""## }, escape(t)).unwrap();
                    if m.attacca_fx.is_some() {
                        body.push_str("</g>");
                    }
                    y += 1.5;
                }
            }
        }
        let height = (y - if self.systems.is_empty() { 0.0 } else { gap }).max(1.0);
        let mut s = String::new();
        write!(
            s,
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 {} {}" width="{}" height="{}"><defs>"#,
            f(width), f(height), f(width * scale), f(height * scale)
        )
        .unwrap();
        for d in defs {
            s.push_str(&d);
        }
        s.push_str("</defs>");
        s.push_str(&body);
        s.push_str("</svg>");
        s
    }
}

/// `<text>` elements for text items (for standalone SVG).
pub fn text_elements(texts: &[TextItem], font: &str) -> String {
    let mut s = String::new();
    write!(s, r##"<g font-family="{}, serif" fill="#000">"##, escape(font)).unwrap();
    for t in texts {
        let style = match t.style {
            "italic" => r#" font-style="italic""#,
            "bold" => r#" font-weight="bold""#,
            "bold-italic" => r#" font-weight="bold" font-style="italic""#,
            _ => "",
        };
        let plain = if !t.plain.is_empty() { t.plain.clone() } else if t.markup { markup_plain(&t.text) } else { t.text.clone() };
        let adjusted = t.fx != TextFx::default();
        let ink = t.fx.color.as_deref().unwrap_or("#000");
        if adjusted {
            let m = t.fx.transform.unwrap_or([1.0, 0.0, 0.0, 1.0]);
            // About the text's own point.
            let m = [m[0], m[1], m[2], m[3], t.x - m[0] * t.x - m[2] * t.y, t.y - m[1] * t.x - m[3] * t.y];
            s.push_str(&open_group(&Fx { matrix: m, color: t.fx.color.clone(), opacity: t.fx.opacity.unwrap_or(1.0) }));
        }
        // The baseline of a block is its first line's.
        let lines: Vec<String> = if t.plain.is_empty() && t.markup { block_lines(t.role, &t.text).into_iter().map(|l| markup_plain(l).trim().to_string()).collect() } else { vec![plain] };
        for (i, line) in lines.iter().enumerate() {
            let y = t.y + i as f64 * LINE_PITCH * t.size;
            write!(s, r#"<text x="{}" y="{}" font-size="{}" text-anchor="{}"{style}>{}</text>"#, f(t.x), f(y), f(t.size), t.anchor, escape(line)).unwrap();
        }
        if let Some(e) = &t.enclosure {
            let [x0, y0, x1, y1] = e.rect;
            if e.shape == "circle" {
                write!(s, r##"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="none" stroke="{ink}" stroke-width="{}"/>"##, f((x0 + x1) / 2.0), f((y0 + y1) / 2.0), f(e.rx), f(e.ry), f(e.stroke)).unwrap();
            } else {
                write!(s, r##"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="{ink}" stroke-width="{}"/>"##, f(x0), f(y0), f(x1 - x0), f(y1 - y0), f(e.stroke)).unwrap();
            }
        }
        if adjusted {
            s.push_str("</g>");
        }
    }
    s.push_str("</g>");
    s
}

/// What a group of drawn elements is adjusted by.
#[derive(Clone, Debug, PartialEq)]
pub struct Fx {
    pub matrix: [f64; 6],
    /// Wins over the colours set inside the group.
    pub color: Option<String>,
    pub opacity: f64,
}

/// The opening tag of the group for `fx`.
fn open_group(fx: &Fx) -> String {
    let mut s = String::from("<g");
    let m = fx.matrix;
    if m != [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] {
        // More digits for the factors: they apply to coordinates of a
        // hundred staff spaces and more.
        let p = |v: f64| format!("{}", (v * 1e6).round() / 1e6 + 0.0);
        write!(s, r#" transform="matrix({} {} {} {} {} {})""#, p(m[0]), p(m[1]), p(m[2]), p(m[3]), f(m[4]), f(m[5])).unwrap();
    }
    if fx.opacity < 1.0 {
        write!(s, r#" opacity="{}""#, f(fx.opacity)).unwrap();
    }
    if let Some(c) = &fx.color {
        write!(s, r#" fill="{c}" color="{c}""#).unwrap();
    }
    s.push('>');
    s
}

/// How much a canvas held at some point (see [`Canvas::mark`]).
#[derive(Clone, Debug)]
pub struct Mark {
    els: usize,
    texts: usize,
    boxes: usize,
    links: usize,
    bounds: [f64; 4],
}

#[derive(Clone, Debug)]
pub enum El {
    Glyph { g: &'static GlyphData, x: f64, y: f64, sx: f64, sy: f64 },
    Line { x1: f64, y1: f64, x2: f64, y2: f64, w: f64, dash: Option<(f64, f64)> },
    Rect { x: f64, y: f64, w: f64, h: f64, stroke: Option<f64> },
    Path { d: String },
    /// A path drawn as a line (dashed slurs).
    Stroke { d: String, w: f64, dash: (f64, f64) },
    Poly { pts: Vec<(f64, f64)> },
    Ellipse { cx: f64, cy: f64, rx: f64, ry: f64, stroke: f64 },
    /// A white rectangle that hides what is under it (staff lines behind fret numbers).
    Erase { x: f64, y: f64, w: f64, h: f64 },
    /// An outlined rectangle with rounded corners.
    RoundRect { x: f64, y: f64, w: f64, h: f64, r: f64, stroke: f64 },
    /// What follows is drawn in this colour (`#rrggbb`), or in black again
    /// (`None`), until the next change.
    Color(Option<String>),
    /// What follows, up to its `Close`, is adjusted.
    Open(Box<Fx>),
    /// What follows, up to its `Close`, moves down by this much.
    Shift(f64),
    Close,
}

#[derive(Clone, Debug, Default)]
pub struct Canvas {
    pub els: Vec<El>,
    pub texts: Vec<TextItem>,
    pub min_y: f64,
    pub max_y: f64,
    pub min_x: f64,
    pub max_x: f64,
    /// The rules scope of the texts drawn now (see [`TextItem::scope`]).
    pub scope: u32,
    /// The fields of the texts drawn now (see [`TextItem::fields`]).
    pub(crate) fields: Vec<(&'static str, FieldValue)>,
    /// The box of everything drawn, (x0, y0, x1, y1), for skylines.
    pub boxes: Vec<[f64; 4]>,
    /// The colour drawn in now (`None`: black).
    pub color: Option<String>,
    /// Where each event was drawn (see [`SourceLink`]).
    pub links: Vec<SourceLink>,
}

/// The visible characters of Typst markup, roughly: what `*strong*`,
/// `_emph_`, escapes and `#func(…)[…]` calls leave on the page. Used for
/// width estimates and standalone SVG text.
pub fn markup_plain(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            }
            '*' | '_' | '[' | ']' | '`' => {}
            '#' if chars.peek() == Some(&'"') => {
                // `#"text"`: a string, printed as it is.
                chars.next();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => {
                            if let Some(n) = chars.next() {
                                out.push(n);
                            }
                        }
                        '"' => break,
                        c => out.push(c),
                    }
                }
            }
            '#' if chars.peek().is_some_and(|c| c.is_ascii_alphabetic()) => {
                // `#name`, `#name.field`, then any `(…)` arguments. A dynamic
                // (`#p`) is printed, about as wide as its letters.
                let mut name = String::new();
                while chars.peek().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
                    name.push(chars.next().unwrap());
                }
                if crate::commands::DYNAMICS.contains(&name.as_str()) {
                    out.push_str(&name);
                    continue;
                }
                if name == "glyph" {
                    // (About as wide as one.)
                    out.push_str("oo");
                }
                while chars.peek().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
                    chars.next();
                }
                if chars.peek() == Some(&'(') {
                    let mut depth = 0;
                    for c in chars.by_ref() {
                        match c {
                            '(' => depth += 1,
                            ')' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            '~' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// The distance between the lines of a block (a registration), in em:
/// Noto Serif's cap height and the leading lib.typ sets.
pub(crate) const LINE_PITCH: f64 = 1.214;

/// The lines of a text's markup: a registration's, else the text as one.
pub(crate) fn block_lines<'t>(role: &str, text: &'t str) -> Vec<&'t str> {
    if role == "registration" { text.split(crate::parser::LINE_BREAK).collect() } else { vec![text] }
}

/// Estimated advance width of text, in staff spaces. Calibrated for Noto
/// Serif (slightly wide for narrower fonts, the safe direction for spacing).
/// Advance widths (in em) of printable ASCII in Noto Serif, the default text
/// font, measured from the font files. Used to estimate text extents for
/// layout; the host sets the actual text.
mod noto_widths {
    pub const REGULAR: [f32; 95] = [0.26, 0.332, 0.408, 0.559, 0.559, 0.896, 0.742, 0.22, 0.346, 0.346, 0.5, 0.559, 0.25, 0.31, 0.25, 0.288, 0.559, 0.559, 0.559, 0.559, 0.559, 0.559, 0.559, 0.559, 0.559, 0.559, 0.286, 0.286, 0.559, 0.559, 0.559, 0.474, 0.921, 0.705, 0.654, 0.614, 0.727, 0.623, 0.59, 0.714, 0.793, 0.367, 0.357, 0.7, 0.623, 0.938, 0.763, 0.742, 0.604, 0.742, 0.656, 0.544, 0.613, 0.717, 0.675, 1.047, 0.66, 0.625, 0.592, 0.36, 0.288, 0.36, 0.559, 0.459, 0.274, 0.563, 0.614, 0.492, 0.614, 0.535, 0.369, 0.538, 0.635, 0.32, 0.3, 0.585, 0.31, 0.945, 0.645, 0.577, 0.614, 0.614, 0.471, 0.451, 0.352, 0.635, 0.579, 0.862, 0.578, 0.565, 0.511, 0.428, 0.559, 0.428, 0.559];
    pub const BOLD: [f32; 95] = [0.26, 0.382, 0.509, 0.565, 0.565, 0.906, 0.801, 0.29, 0.401, 0.401, 0.502, 0.565, 0.294, 0.31, 0.294, 0.288, 0.565, 0.565, 0.565, 0.565, 0.565, 0.565, 0.565, 0.565, 0.565, 0.565, 0.304, 0.304, 0.565, 0.565, 0.565, 0.55, 0.921, 0.753, 0.672, 0.669, 0.767, 0.653, 0.621, 0.77, 0.819, 0.401, 0.396, 0.734, 0.654, 0.952, 0.788, 0.787, 0.638, 0.787, 0.712, 0.579, 0.653, 0.747, 0.698, 1.067, 0.733, 0.693, 0.667, 0.415, 0.288, 0.415, 0.559, 0.459, 0.334, 0.6, 0.649, 0.527, 0.649, 0.572, 0.407, 0.56, 0.667, 0.352, 0.345, 0.637, 0.352, 0.986, 0.667, 0.614, 0.645, 0.648, 0.523, 0.481, 0.405, 0.667, 0.606, 0.856, 0.646, 0.579, 0.529, 0.442, 0.565, 0.442, 0.565];
}

/// Estimated width of `s` at `size` (staff spaces) in the default text font.
pub fn text_width(s: &str, size: f64, bold: bool) -> f64 {
    let table = if bold { &noto_widths::BOLD } else { &noto_widths::REGULAR };
    let w: f64 = s
        .chars()
        .map(|c| match c as u32 {
            32..=126 => table[(c as usize) - 32] as f64,
            0x2013 => 0.5,
            0x2014 => 1.0,
            0x2018 | 0x2019 => 0.26,
            // Music symbols (Noto Music, at the sizes lib.typ's
            // `_music-symbols` sets).
            0x2669 => 0.51,
            0x266A => 0.74,
            0x266B | 0x266C => 1.05,
            0x266D..=0x266F => 0.45,
            0x1D12A..=0x1D133 => 0.5,
            0x1D100..=0x1D1FF => 0.7,
            _ if c.is_lowercase() => 0.57,
            _ => 0.68,
        })
        .sum();
    w * size
}

impl Mark {
    /// The number of boxes at the mark.
    pub(crate) fn boxes(&self) -> usize {
        self.boxes
    }
}

impl Canvas {
    pub fn new() -> Canvas {
        Canvas { min_y: f64::INFINITY, max_y: f64::NEG_INFINITY, min_x: f64::INFINITY, max_x: f64::NEG_INFINITY, ..Default::default() }
    }

    fn grow(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.min_y = self.min_y.min(y0.min(y1));
        self.max_y = self.max_y.max(y0.max(y1));
        self.min_x = self.min_x.min(x0.min(x1));
        self.max_x = self.max_x.max(x0.max(x1));
        self.boxes.push([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]);
    }

    /// The mean distance of the ink between `x0` and `x1` from `top` and from
    /// `bottom` (see [`SystemOut::air`]).
    pub fn air(&self, x0: f64, x1: f64, top: f64, bottom: f64) -> (f64, f64) {
        const COLUMNS: usize = 64;
        let step = (x1 - x0) / COLUMNS as f64;
        if step <= 0.0 {
            return (0.0, 0.0);
        }
        // How far from the edges the ink starts in each column.
        let mut cols = [(bottom - top, bottom - top); COLUMNS];
        for b in &self.boxes {
            let at = |x: f64| ((x - x0) / step).clamp(0.0, COLUMNS as f64);
            for c in &mut cols[at(b[0]).floor() as usize..at(b[2]).ceil() as usize] {
                *c = (c.0.min(b[1] - top), c.1.min(bottom - b[3]));
            }
        }
        let mean = |f: fn(&(f64, f64)) -> f64| cols.iter().map(f).sum::<f64>().max(0.0) / COLUMNS as f64;
        (mean(|c| c.0), mean(|c| c.1))
    }

    /// The top of what is drawn between `x0` and `x1` (`+inf` if nothing).
    pub fn top_over(&self, x0: f64, x1: f64) -> f64 {
        self.boxes.iter().filter(|b| b[2] >= x0 && b[0] <= x1).map(|b| b[1]).fold(f64::INFINITY, f64::min)
    }

    /// The bottom of what is drawn between `x0` and `x1` (`-inf` if nothing).
    pub fn bottom_over(&self, x0: f64, x1: f64) -> f64 {
        self.boxes.iter().filter(|b| b[2] >= x0 && b[0] <= x1).map(|b| b[3]).fold(f64::NEG_INFINITY, f64::max)
    }

    /// Draw in `color` (`#rrggbb`, `None` for black) from here on. Returns
    /// the colour drawn in before, to set again afterwards.
    pub fn set_color(&mut self, color: Option<String>) -> Option<String> {
        if color == self.color {
            return color;
        }
        self.els.push(El::Color(color.clone()));
        std::mem::replace(&mut self.color, color)
    }

    /// Draw with `f` in `color`; `None` keeps the colour drawn in now.
    pub fn in_color(&mut self, color: Option<String>, f: impl FnOnce(&mut Canvas)) {
        let Some(color) = color else { return f(self) };
        let before = self.set_color(Some(color));
        f(self);
        self.set_color(before);
    }

    /// A point to adjust what is drawn after it from (see [`Canvas::adjust`]).
    pub fn mark(&self) -> Mark {
        Mark { els: self.els.len(), texts: self.texts.len(), boxes: self.boxes.len(), links: self.links.len(), bounds: [self.min_x, self.min_y, self.max_x, self.max_y] }
    }

    /// Draw with `f` and adjust what it drew by `tweak`. `anchor` is the
    /// point the object is placed by, if it is not its centre.
    pub fn tweaked<R>(&mut self, tweak: Option<&Tweak>, anchor: Option<(f64, f64)>, f: impl FnOnce(&mut Canvas) -> R) -> R {
        let mark = self.mark();
        let r = f(self);
        self.adjust(&mark, tweak, anchor);
        r
    }

    /// Adjust what was drawn since `mark` by `tweak` (see [`Canvas::tweaked`]).
    /// The colour drawn in must be the same as at the mark.
    pub fn adjust(&mut self, mark: &Mark, tweak: Option<&Tweak>, anchor: Option<(f64, f64)>) {
        let Some(tweak) = tweak.filter(|t| !t.is_plain()) else { return };
        let mut rect = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let include = |r: &mut [f64; 4], b: &[f64; 4]| *r = [r[0].min(b[0]), r[1].min(b[1]), r[2].max(b[2]), r[3].max(b[3])];
        for b in &self.boxes[mark.boxes..] {
            include(&mut rect, b);
        }
        if rect[0] > rect[2] {
            return;
        }
        let m = tweak.matrix(rect, anchor);
        let mut bounds = mark.bounds;
        for b in &mut self.boxes[mark.boxes..] {
            *b = tweak::transform_box(&m, *b);
            include(&mut bounds, b);
        }
        [self.min_x, self.min_y, self.max_x, self.max_y] = bounds;
        for l in &mut self.links[mark.links..] {
            l.bbox = tweak::transform_box(&m, l.bbox);
        }
        if tweak.hide {
            self.els.truncate(mark.els);
            self.texts.truncate(mark.texts);
            return;
        }
        if self.els.len() > mark.els {
            self.els.insert(mark.els, El::Open(Box::new(Fx { matrix: m, color: tweak.color.clone(), opacity: tweak.opacity })));
            self.els.push(El::Close);
        }
        for t in &mut self.texts[mark.texts..] {
            let (x, y) = tweak::apply(&m, (t.x, t.y));
            if let Some(e) = &mut t.enclosure {
                let (dx, dy) = (x - t.x, y - t.y);
                e.rect = [e.rect[0] + dx, e.rect[1] + dy, e.rect[2] + dx, e.rect[3] + dy];
            }
            (t.x, t.y) = (x, y);
            let inner = t.fx.transform.unwrap_or([1.0, 0.0, 0.0, 1.0]);
            let all = tweak::multiply(&m, &[inner[0], inner[1], inner[2], inner[3], 0.0, 0.0]);
            let all = [all[0], all[1], all[2], all[3]];
            t.fx.transform = (all != [1.0, 0.0, 0.0, 1.0]).then_some(all);
            if t.fx.color.is_none() {
                t.fx.color = tweak.color.clone();
            }
            if tweak.opacity < 1.0 {
                t.fx.opacity = Some(t.fx.opacity.unwrap_or(1.0) * tweak.opacity);
            }
        }
    }

    /// Record that what was drawn since `boxes` held `from` boxes is the event
    /// `(staff, voice, event)`.
    pub fn link(&mut self, from: usize, at: (usize, usize, usize)) {
        self.link_to(from, at, Drawn::Event);
    }

    /// Draw with `f` and record what it drew as `what` of `at` (staff,
    /// voice, event: those `what` needs, the rest 0).
    pub fn linked<R>(&mut self, at: (usize, usize, usize), what: Drawn, f: impl FnOnce(&mut Canvas) -> R) -> R {
        let from = self.boxes.len();
        let r = f(self);
        self.link_to(from, at, what);
        r
    }

    /// Record that what was drawn since `boxes` held `from` boxes is `what`.
    pub fn link_to(&mut self, from: usize, at: (usize, usize, usize), what: Drawn) {
        let drawn = &self.boxes[from.min(self.boxes.len())..];
        if drawn.is_empty() {
            return;
        }
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for d in drawn {
            b = [b[0].min(d[0]), b[1].min(d[1]), b[2].max(d[2]), b[3].max(d[3])];
        }
        self.links.push(SourceLink { bbox: b, staff: at.0, voice: at.1, event: at.2, what, ..Default::default() });
    }

    pub fn glyph(&mut self, name: &str, x: f64, y: f64) {
        self.glyph_scaled(name, x, y, 1.0, 1.0);
    }

    pub fn glyph_scaled(&mut self, name: &str, x: f64, y: f64, sx: f64, sy: f64) {
        let g = glyph(name);
        self.grow(x + g.bbox[0] * sx, y - g.bbox[3] * sy, x + g.bbox[2] * sx, y - g.bbox[1] * sy);
        self.els.push(El::Glyph { g, x, y, sx, sy });
    }

    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, w: f64) {
        self.grow(x1, y1 - w / 2.0, x2, y2 + w / 2.0);
        self.els.push(El::Line { x1, y1, x2, y2, w, dash: None });
    }

    pub fn dashed(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, w: f64, on: f64, off: f64) {
        self.grow(x1, y1, x2, y2);
        self.els.push(El::Line { x1, y1, x2, y2, w, dash: Some((on, off)) });
    }

    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.grow(x, y, x + w, y + h);
        self.els.push(El::Rect { x, y, w, h, stroke: None });
    }

    pub fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64, t: f64) {
        self.grow(x, y, x + w, y + h);
        self.els.push(El::Rect { x, y, w, h, stroke: Some(t) });
    }

    pub fn stroke_ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, t: f64) {
        self.grow(cx - rx, cy - ry, cx + rx, cy + ry);
        self.els.push(El::Ellipse { cx, cy, rx, ry, stroke: t });
    }

    pub fn erase(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.els.push(El::Erase { x, y, w, h });
    }

    pub fn stroke_round_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, t: f64) {
        self.grow(x, y, x + w, y + h);
        self.els.push(El::RoundRect { x, y, w, h, r, stroke: t });
    }

    pub fn poly(&mut self, pts: Vec<(f64, f64)>) {
        for p in &pts {
            self.grow(p.0, p.1, p.0, p.1);
        }
        self.els.push(El::Poly { pts });
    }

    /// A filled curved band (ties, slurs) from (x1,y1) to (x2,y2) bulging by `h`
    /// (negative = upwards), with the given mid and end thickness.
    pub fn curve(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, h: f64, mid: f64, end: f64) {
        let dx = x2 - x1;
        let (c1x, c2x) = (x1 + dx * 0.25, x2 - dx * 0.25);
        // Two Béziers: the band is `end` thick at the tips and about `mid` in the middle
        // (a cubic's midpoint moves 3/4 of its control-point offset).
        let (c1y, c2y) = (y1 + (y2 - y1) * 0.25 + h, y2 - (y2 - y1) * 0.25 + h);
        let e = end / 2.0;
        let k = mid * 2.0 / 3.0;
        let mut d = String::new();
        write!(
            d,
            "M{} {} C{} {} {} {} {} {} L{} {} C{} {} {} {} {} {} Z",
            f(x1), f(y1 - e), f(c1x), f(c1y - k), f(c2x), f(c2y - k), f(x2), f(y2 - e),
            f(x2), f(y2 + e), f(c2x), f(c2y + k), f(c1x), f(c1y + k), f(x1), f(y1 + e)
        )
        .unwrap();
        // Approximate the bounding box by the control polygon.
        self.grow(x1, y1, x2, y2);
        let peak = (y1 + y2) / 2.0 + h * 0.75;
        self.grow(x1, peak, x2, peak);
        self.els.push(El::Path { d });
    }

    /// A dashed or dotted curve (editorial ties and slurs) from (x1,y1) to
    /// (x2,y2) bulging by `h`, `w` thick, `on` and `off` the dash and gap.
    #[allow(clippy::too_many_arguments)]
    pub fn curve_dashed(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, h: f64, w: f64, on: f64, off: f64) {
        let dx = x2 - x1;
        let (c1y, c2y) = (y1 + (y2 - y1) * 0.25 + h, y2 - (y2 - y1) * 0.25 + h);
        let d = format!("M{} {} C{} {} {} {} {} {}", f(x1), f(y1), f(x1 + dx * 0.25), f(c1y), f(x2 - dx * 0.25), f(c2y), f(x2), f(y2));
        self.grow(x1, y1, x2, y2);
        let peak = (y1 + y2) / 2.0 + h * 0.75;
        self.grow(x1, peak, x2, peak);
        self.els.push(El::Stroke { d, w, dash: (on, off) });
    }

    pub fn text(&mut self, x: f64, y: f64, text: impl Into<String>, size: f64, anchor: &'static str, style: &'static str, role: &'static str) {
        self.enclosable(x, y, text.into(), size, anchor, style, role, "none");
    }

    /// Plain text that goes in an enclosure of `shape`, if that draws one.
    #[allow(clippy::too_many_arguments)]
    fn enclosable(&mut self, x: f64, y: f64, text: String, size: f64, anchor: &'static str, style: &'static str, role: &'static str, shape: &str) {
        let t = Text::plain(role, self.scope, &text, size).with(&self.fields).styled(style).enclosed(shape);
        let (e, probe) = (t.extent(), t.key().map(|k| (k, size)));
        self.grow_text(x, y, e, anchor);
        self.texts.push(TextItem { x, y, text, size, anchor, style, role, markup: false, args: String::new(), scope: self.scope, enclosure: None, plain: String::new(), probe, fields: self.fields.clone(), laid_out_scope: None, fx: TextFx::default(), rise: 0.0, close: 0.0 });
    }

    /// Staff or system text: plain or Typst markup, with extra `text()`
    /// arguments. Without a measured extent, the width of markup is estimated from
    /// its visible characters.
    pub fn markup(&mut self, x: f64, y: f64, text: &str, markup: bool, size: f64, anchor: &'static str, style: &'static str, role: &'static str, args: &str) {
        self.typeset(x, y, text, markup, size, anchor, style, role, args, "none");
    }

    /// [`Canvas::markup`] that goes in an enclosure of `shape`, if that draws
    /// one. Returns the text's extent.
    #[allow(clippy::too_many_arguments)]
    fn typeset(&mut self, x: f64, y: f64, text: &str, markup: bool, size: f64, anchor: &'static str, style: &'static str, role: &'static str, args: &str, shape: &str) -> Extent {
        let t = Text { role, style, scope: self.scope, text, markup, args, size, framed: false, fields: &self.fields }.enclosed(shape);
        let (e, probe) = (t.extent(), t.key().map(|k| (k, size)));
        self.grow_text(x, y, e, anchor);
        if markup && !markup_dynamics(text).is_empty() {
            // Dynamic glyphs (`#p`) hang further below the baseline than letters.
            self.grow(x, y, x, y + 0.9);
        }
        self.texts.push(TextItem { x, y, text: text.to_string(), size, anchor, style, role, markup, args: args.to_string(), scope: self.scope, enclosure: None, plain: String::new(), probe, fields: self.fields.clone(), laid_out_scope: None, fx: TextFx::default(), rise: 0.0, close: 0.0 });
        e
    }

    /// Draw texts with these fields (see [`crate::rules::Field`]).
    pub fn with_fields<R>(&mut self, fields: &[(&'static str, FieldValue)], f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = std::mem::replace(&mut self.fields, fields.to_vec());
        let r = f(self);
        self.fields = outer;
        r
    }

    /// Draw texts under the rules of `scope`.
    pub fn in_scope<R>(&mut self, scope: u32, f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = std::mem::replace(&mut self.scope, scope);
        let r = f(self);
        self.scope = outer;
        r
    }

    /// [`Canvas::text`] under the rules of `scope`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_in(&mut self, scope: u32, x: f64, y: f64, text: impl Into<String>, size: f64, anchor: &'static str, style: &'static str, role: &'static str) {
        let outer = std::mem::replace(&mut self.scope, scope);
        self.text(x, y, text, size, anchor, style, role);
        self.scope = outer;
    }

    /// [`Canvas::text_in`] with a frame round the text: `shape` is `box` or
    /// `circle`, `stroke` its thickness. Returns nothing for any other shape
    /// (`none`), after adding the plain text.
    #[allow(clippy::too_many_arguments)]
    pub fn enclosed_text(&mut self, scope: u32, x: f64, y: f64, text: impl Into<String>, size: f64, anchor: &'static str, style: &'static str, role: &'static str, shape: &str, stroke: f64, pad_x: f64) {
        let text = text.into();
        let extent = Text::plain(role, scope, &text, size).with(&self.fields).styled(style).enclosed(shape).extent();
        let outer = std::mem::replace(&mut self.scope, scope);
        self.enclosable(x, y, text, size, anchor, style, role, shape);
        self.scope = outer;
        self.frame_last(x, y, extent, anchor, Enclosure::around(shape, extent, size, stroke, pad_x));
    }

    /// A block of markup (a registration) in an enclosure of `shape`, its
    /// first baseline at `y`.
    #[allow(clippy::too_many_arguments)]
    pub fn block_in(&mut self, scope: u32, x: f64, y: f64, text: &str, size: f64, role: &'static str, shape: &str, stroke: f64, pad_x: f64) {
        let extent = self.in_scope(scope, |c| c.typeset(x, y, text, true, size, "start", "normal", role, "", shape));
        self.frame_last(x, y, extent, "start", Enclosure::around_block(shape, extent, size, stroke, pad_x));
    }

    /// Put the text drawn last, of this extent, in an enclosure.
    fn frame_last(&mut self, x: f64, y: f64, extent: Extent, anchor: &str, frame: Option<(Enclosure, f64, f64)>) {
        let w = extent.width;
        let left = match anchor {
            "middle" => x - w / 2.0,
            "end" => x - w,
            _ => x,
        };
        let Some((mut e, up, down)) = frame else { return };
        let stroke = e.stroke;
        let mid = left + w / 2.0;
        let reach = w / 2.0 + e.pad[0];
        e.rect = [mid - reach, y - up, mid + reach, y + down];
        self.grow(e.rect[0] - stroke, e.rect[1] - stroke, e.rect[2] + stroke, e.rect[3] + stroke);
        if let Some(t) = self.texts.last_mut() {
            t.enclosure = Some(e);
        }
    }

    /// [`Canvas::markup`] under the rules of `scope`.
    #[allow(clippy::too_many_arguments)]
    pub fn markup_in(&mut self, scope: u32, x: f64, y: f64, text: &str, markup: bool, size: f64, anchor: &'static str, style: &'static str, role: &'static str, args: &str) {
        let outer = std::mem::replace(&mut self.scope, scope);
        self.markup(x, y, text, markup, size, anchor, style, role, args);
        self.scope = outer;
    }

    /// A chord symbol drawn by [`crate::chord_symbols::render`], or numeral
    /// or figures drawn by theirs, its baseline at `y`.
    pub fn chord_symbol(&mut self, x: f64, y: f64, anchor: &'static str, d: &crate::chord_symbols::Drawn, size: f64) {
        let w = d.width * size;
        let x0 = match anchor {
            "middle" => x - w / 2.0,
            "end" => x - w,
            _ => x,
        };
        if !d.rows.is_empty() {
            for (r, (g, gx)) in d.rows.iter().flat_map(|r| r.glyphs.iter().map(move |g| (r, *g))) {
                self.glyph_scaled(g, x0 + gx * size, y - r.y * size, size / 4.0, size / 4.0);
            }
            return;
        }
        let probe = Text::symbol(d, size, self.scope).with(&self.fields).key().map(|k| (k, size));
        self.grow(x0, y - d.top.max(0.6) * size, x0 + w, y - d.bottom.min(0.0) * size);
        self.texts.push(TextItem { x, y, text: d.markup.clone(), size, anchor, style: "normal", role: d.kind.role(), markup: true, args: String::new(), scope: self.scope, enclosure: None, plain: d.plain.clone(), probe, fields: self.fields.clone(), laid_out_scope: None, fx: TextFx::default(), rise: 0.0, close: 0.0 });
    }

    fn grow_text(&mut self, x: f64, y: f64, e: Extent, anchor: &str) {
        let w = e.width;
        let x0 = match anchor {
            "middle" => x - w / 2.0,
            "end" => x - w,
            _ => x,
        };
        self.grow(x0, y - e.above, x0 + w, y + e.below);
    }

    /// Append another canvas translated by (dx, dy).
    pub fn append(&mut self, other: Canvas, dx: f64, dy: f64) {
        if other.min_y.is_finite() {
            self.min_y = self.min_y.min(other.min_y + dy);
            self.max_y = self.max_y.max(other.max_y + dy);
            self.min_x = self.min_x.min(other.min_x + dx);
            self.max_x = self.max_x.max(other.max_x + dx);
        }
        self.boxes.extend(other.boxes.iter().map(|b| [b[0] + dx, b[1] + dy, b[2] + dx, b[3] + dy]));
        for el in other.els {
            self.els.push(match el {
                El::Glyph { g, x, y, sx, sy } => El::Glyph { g, x: x + dx, y: y + dy, sx, sy },
                El::Line { x1, y1, x2, y2, w, dash } => El::Line { x1: x1 + dx, y1: y1 + dy, x2: x2 + dx, y2: y2 + dy, w, dash },
                El::Rect { x, y, w, h, stroke } => El::Rect { x: x + dx, y: y + dy, w, h, stroke },
                El::Path { d } => El::Path { d: translate_path(&d, dx, dy) },
                El::Stroke { d, w, dash } => El::Stroke { d: translate_path(&d, dx, dy), w, dash },
                El::Poly { pts } => El::Poly { pts: pts.into_iter().map(|(x, y)| (x + dx, y + dy)).collect() },
                El::Ellipse { cx, cy, rx, ry, stroke } => El::Ellipse { cx: cx + dx, cy: cy + dy, rx, ry, stroke },
                El::Erase { x, y, w, h } => El::Erase { x: x + dx, y: y + dy, w, h },
                El::RoundRect { x, y, w, h, r, stroke } => El::RoundRect { x: x + dx, y: y + dy, w, h, r, stroke },
                El::Color(c) => El::Color(c),
                El::Open(mut fx) => {
                    let m = tweak::multiply(&fx.matrix, &[1.0, 0.0, 0.0, 1.0, -dx, -dy]);
                    fx.matrix = tweak::multiply(&[1.0, 0.0, 0.0, 1.0, dx, dy], &m);
                    El::Open(fx)
                }
                El::Shift(d) => El::Shift(d),
                El::Close => El::Close,
            });
        }
        // The other canvas ends in its own colour: go back to this one's.
        if other.color != self.color {
            self.els.push(El::Color(self.color.clone()));
        }
        for mut t in other.texts {
            t.x += dx;
            t.y += dy;
            if let Some(e) = &mut t.enclosure {
                e.rect = [e.rect[0] + dx, e.rect[1] + dy, e.rect[2] + dx, e.rect[3] + dy];
            }
            self.texts.push(t);
        }
        for mut l in other.links {
            l.bbox = [l.bbox[0] + dx, l.bbox[1] + dy, l.bbox[2] + dx, l.bbox[3] + dy];
            self.links.push(l);
        }
    }

    /// Append a staff's canvas at `y`, moved down from there by `by`, in a
    /// group: one number says how far (see [`Spread`]).
    pub(crate) fn append_shifted(&mut self, other: Canvas, y: f64, by: f64) {
        let (texts, links, boxes) = (self.texts.len(), self.links.len(), self.boxes.len());
        let bottom = other.max_y + y + by;
        self.els.push(El::Shift(by));
        self.append(other, 0.0, y);
        self.els.push(El::Close);
        if bottom.is_finite() {
            self.max_y = self.max_y.max(bottom);
        }
        self.texts[texts..].iter_mut().for_each(|t| t.y += by);
        for b in self.links[links..].iter_mut().map(|l| &mut l.bbox).chain(&mut self.boxes[boxes..]) {
            b[1] += by;
            b[3] += by;
        }
    }

    /// This canvas scaled by `k` about the origin: positions, sizes and line
    /// widths (an ossia staff, drawn at full size and then reduced).
    pub fn scaled(self, k: f64) -> Canvas {
        let sc = |v: f64| v * k;
        let mut out = Canvas::new();
        out.scope = self.scope;
        out.color = self.color.clone();
        if self.min_y.is_finite() {
            out.min_y = self.min_y * k;
            out.max_y = self.max_y * k;
            out.min_x = self.min_x * k;
            out.max_x = self.max_x * k;
        }
        out.boxes = self.boxes.iter().map(|b| [sc(b[0]), sc(b[1]), sc(b[2]), sc(b[3])]).collect();
        out.els = self
            .els
            .into_iter()
            .map(|el| match el {
                El::Glyph { g, x, y, sx, sy } => El::Glyph { g, x: sc(x), y: sc(y), sx: sc(sx), sy: sc(sy) },
                El::Line { x1, y1, x2, y2, w, dash } => El::Line { x1: sc(x1), y1: sc(y1), x2: sc(x2), y2: sc(y2), w: sc(w), dash: dash.map(|(a, b)| (sc(a), sc(b))) },
                El::Rect { x, y, w, h, stroke } => El::Rect { x: sc(x), y: sc(y), w: sc(w), h: sc(h), stroke: stroke.map(sc) },
                El::Path { d } => El::Path { d: scale_path(&d, k) },
                El::Stroke { d, w, dash } => El::Stroke { d: scale_path(&d, k), w: sc(w), dash: (sc(dash.0), sc(dash.1)) },
                El::Poly { pts } => El::Poly { pts: pts.into_iter().map(|(x, y)| (sc(x), sc(y))).collect() },
                El::Ellipse { cx, cy, rx, ry, stroke } => El::Ellipse { cx: sc(cx), cy: sc(cy), rx: sc(rx), ry: sc(ry), stroke: sc(stroke) },
                El::Erase { x, y, w, h } => El::Erase { x: sc(x), y: sc(y), w: sc(w), h: sc(h) },
                El::RoundRect { x, y, w, h, r, stroke } => El::RoundRect { x: sc(x), y: sc(y), w: sc(w), h: sc(h), r: sc(r), stroke: sc(stroke) },
                El::Color(c) => El::Color(c),
                El::Open(mut fx) => {
                    fx.matrix[4] *= k;
                    fx.matrix[5] *= k;
                    El::Open(fx)
                }
                El::Shift(d) => El::Shift(d * k),
                El::Close => El::Close,
            })
            .collect();
        out.texts = self
            .texts
            .into_iter()
            .map(|mut t| {
                t.x *= k;
                t.y *= k;
                t.size *= k;
                if let Some(e) = &mut t.enclosure {
                    e.stroke *= k;
                    e.pad = e.pad.map(sc);
                    e.rx *= k;
                    e.ry *= k;
                    e.cy *= k;
                    e.rect = e.rect.map(sc);
                }
                t
            })
            .collect();
        out.links = self
            .links
            .into_iter()
            .map(|mut l| {
                l.bbox = l.bbox.map(sc);
                l
            })
            .collect();
        out
    }

    /// Serialize to SVG. `top`/`height` define the vertical viewport.
    pub fn to_svg(&self, width: f64, top: f64, height: f64, embed_text: bool, font: &str) -> String {
        let mut used = BTreeSet::new();
        for el in &self.els {
            if let El::Glyph { g, .. } = el {
                used.insert(g.name);
            }
        }
        let mut s = String::with_capacity(16 * 1024);
        write!(
            s,
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 {} {} {}" width="{}" height="{}">"#,
            f(top), f(width), f(height), f(width), f(height)
        )
        .unwrap();
        s.push_str("<defs>");
        for name in &used {
            let g = glyph(name);
            write!(s, r#"<path id="{}" d="{}"/>"#, glyph_id(name), g.path).unwrap();
        }
        s.push_str("</defs><g fill=\"#000\" stroke=\"none\" color=\"#000\">");
        // A colour is a group round what is drawn in it, inside the group of
        // an adjusted object, whose own colour wins.
        let mut ink: Option<&String> = None;
        let mut colored: Option<&String> = None;
        let mut groups: Vec<bool> = vec![];
        for el in &self.els {
            let want = match el {
                El::Color(c) => {
                    ink = c.as_ref();
                    continue;
                }
                El::Open(_) | El::Shift(_) | El::Close => None,
                _ if groups.last() == Some(&true) => None,
                _ => ink,
            };
            if want != colored {
                if colored.is_some() {
                    s.push_str("</g>");
                }
                if let Some(c) = want {
                    write!(s, r#"<g fill="{c}" color="{c}">"#).unwrap();
                }
                colored = want;
            }
            match el {
                El::Color(_) => {}
                El::Open(fx) => {
                    s.push_str(&open_group(fx));
                    groups.push(fx.color.is_some() || groups.last() == Some(&true));
                }
                El::Shift(d) => {
                    write!(s, r#"<g transform="translate(0 {})">"#, f(*d)).unwrap();
                    groups.push(groups.last() == Some(&true));
                }
                El::Close => {
                    s.push_str("</g>");
                    groups.pop();
                }
                El::Glyph { g, x, y, sx, sy } => {
                    if *sx == 1.0 && *sy == 1.0 {
                        write!(s, r##"<use xlink:href="#{}" x="{}" y="{}"/>"##, glyph_id(g.name), f(*x), f(*y)).unwrap();
                    } else {
                        write!(
                            s,
                            r##"<use xlink:href="#{}" transform="translate({} {}) scale({} {})"/>"##,
                            glyph_id(g.name), f(*x), f(*y), f(*sx), f(*sy)
                        )
                        .unwrap();
                    }
                }
                El::Line { x1, y1, x2, y2, w, dash } => {
                    write!(s, r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="currentColor" stroke-width="{}""##, f(*x1), f(*y1), f(*x2), f(*y2), f(*w)).unwrap();
                    if let Some((on, off)) = dash {
                        write!(s, r#" stroke-dasharray="{} {}""#, f(*on), f(*off)).unwrap();
                    }
                    s.push_str("/>");
                }
                El::Rect { x, y, w, h, stroke } => match stroke {
                    None => write!(s, r##"<rect x="{}" y="{}" width="{}" height="{}"/>"##, f(*x), f(*y), f(*w), f(*h)).unwrap(),
                    Some(t) => write!(
                        s,
                        r##"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="currentColor" stroke-width="{}"/>"##,
                        f(*x), f(*y), f(*w), f(*h), f(*t)
                    )
                    .unwrap(),
                },
                El::Path { d } => write!(s, r#"<path d="{d}"/>"#).unwrap(),
                El::Stroke { d, w, dash } => write!(
                    s,
                    r#"<path d="{d}" fill="none" stroke="currentColor" stroke-width="{}" stroke-linecap="{}" stroke-dasharray="{} {}"/>"#,
                    f(*w), if dash.0 == 0.0 { "round" } else { "butt" }, f(dash.0), f(dash.1)
                )
                .unwrap(),
                El::Ellipse { cx, cy, rx, ry, stroke } => write!(
                    s,
                    r##"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="none" stroke="currentColor" stroke-width="{}"/>"##,
                    f(*cx), f(*cy), f(*rx), f(*ry), f(*stroke)
                )
                .unwrap(),
                El::Erase { x, y, w, h } => write!(s, r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#fff"/>"##, f(*x), f(*y), f(*w), f(*h)).unwrap(),
                El::RoundRect { x, y, w, h, r, stroke } => write!(
                    s,
                    r##"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="none" stroke="currentColor" stroke-width="{}"/>"##,
                    f(*x), f(*y), f(*w), f(*h), f(*r), f(*stroke)
                )
                .unwrap(),
                El::Poly { pts } => {
                    s.push_str("<polygon points=\"");
                    for (i, (x, y)) in pts.iter().enumerate() {
                        if i > 0 {
                            s.push(' ');
                        }
                        write!(s, "{},{}", f(*x), f(*y)).unwrap();
                    }
                    s.push_str("\"/>");
                }
            }
        }
        if colored.is_some() {
            s.push_str("</g>");
        }
        s.push_str("</g>");
        if embed_text {
            s.push_str(&text_elements(&self.texts, font));
        }
        s.push_str("</svg>");
        s
    }
}

fn glyph_id(name: &str) -> String {
    format!("g-{name}")
}

pub fn f(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { "0".into() } else { format!("{r}") }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Translate absolute path commands (M, L, C, Z only – as produced by `Canvas::curve`).
fn scale_path(d: &str, k: f64) -> String {
    let mut out = String::with_capacity(d.len());
    for tok in d.split_whitespace() {
        let (prefix, num) = match tok.chars().next() {
            Some(c) if c.is_ascii_alphabetic() => (&tok[..1], &tok[1..]),
            _ => ("", tok),
        };
        out.push_str(prefix);
        if let Ok(v) = num.parse::<f64>() {
            out.push_str(&f(v * k));
        }
        out.push(' ');
    }
    out.trim_end().to_string()
}

fn translate_path(d: &str, dx: f64, dy: f64) -> String {
    let mut out = String::with_capacity(d.len());
    let mut is_x = true;
    for tok in d.split_whitespace() {
        let (prefix, num) = match tok.chars().next() {
            Some(c) if c.is_ascii_alphabetic() => (&tok[..1], &tok[1..]),
            _ => ("", tok),
        };
        out.push_str(prefix);
        if prefix == "Z" {
            out.push(' ');
            continue;
        }
        if !prefix.is_empty() {
            is_x = true;
        }
        if let Ok(v) = num.parse::<f64>() {
            out.push_str(&f(v + if is_x { dx } else { dy }));
            is_x = !is_x;
        }
        out.push(' ');
    }
    out.trim_end().to_string()
}

/// The glyphs named as `#glyph("…")` in Typst markup, and where each name is.
pub fn markup_glyphs(s: &str) -> Vec<(usize, &str)> {
    let mut out = vec![];
    for (i, _) in s.match_indices("glyph(\"") {
        // (Not `cs-glyph`, or a function of a similar name.)
        if s[..i].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.')) {
            continue;
        }
        let at = i + "glyph(\"".len();
        if let Some(n) = s[at..].find('"') {
            out.push((at, &s[at..at + n]));
        }
    }
    out
}

/// The dynamics named as `#p`, `#sfz` … in Typst markup.
pub fn markup_dynamics(s: &str) -> Vec<&str> {
    let mut out = vec![];
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'#' && (i == 0 || b[i - 1] != b'\\') {
            let start = i + 1;
            let mut j = start;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'-' || b[j] == b'_') {
                j += 1;
            }
            let name = &s[start..j];
            if crate::commands::DYNAMICS.contains(&name) && !out.contains(&name) {
                out.push(name);
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}
