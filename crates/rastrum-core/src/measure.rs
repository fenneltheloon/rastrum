//! Real widths and heights of text for layout.
//!
//! The engraver has no text fonts: it estimates a text's width from the
//! advance widths of Noto Serif ([`text_width`]), and its height from its size.
//! That is right for plain text in the default font, and a guess for
//! everything else: another font, italics, Typst markup (`#smallcaps[…]`,
//! `#h(1em)`, nested functions), and show rules that change the size, put the
//! text in a frame or replace it. Only the host, Typst, can tell how much room
//! those take ([`Extent`]). So a host that
//! wants texts to clear each other engraves twice:
//!
//! 1. Engrave, and ask [`text_requests`] which texts to measure: those whose
//!    estimate cannot be relied on.
//! 2. Measure them as they will be typeset, and engrave again with the extents
//!    in [`Options::text_extents`](crate::Options::text_extents).
//!
//! The score is parsed, evaluated, spaced and broken into systems once: the
//! second engraving starts from the layout of the first (see `Estimated`) and
//! draws again only the systems with a text whose extent differs from its
//! estimate. Only a text that the spacing makes room for (an instrument
//! change, which must fit in its bar) has the score spaced again.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::incremental::hash128;
use crate::layout::Laid;
use crate::model::Built;
use crate::render::{markup_plain, text_width, InlineGlyphs, Output, PageOut, TextItem};
use crate::rules::{FieldValue, RuleOut};
use crate::style::Style;
use crate::Options;

/// Roles whose layout does not use measured extents: the spacing of the music
/// is worked out from estimates (lyrics, chord symbols, names), or the text
/// is a few digits or letters.
const ESTIMATED: &[&str] = &[
    "lyric", "chord", "numeral", "figured-bass", "name", "measure-number", "tuplet", "count", "tab", "tuning", "volta", "ottava", "fingering", "pluck", "string-number", "bend", "slide", "slur-letter", "tacet",
];

/// Extents closer to the estimate than this (in staff spaces) change nothing
/// worth laying out again.
const TOLERANCE: f64 = 0.05;

/// The room a text takes, in staff spaces: its width, and its reach above and
/// below its baseline (that of its first line). As JSON, `[width, above, below]`.
///
/// `above` and `below` allow for ascenders and descenders whether or not the
/// text has any, so that texts line up: three quarters and a quarter of the
/// font size for a line of plain text.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f64; 3]", into = "[f64; 3]")]
pub struct Extent {
    pub width: f64,
    pub above: f64,
    pub below: f64,
}

impl From<[f64; 3]> for Extent {
    fn from([width, above, below]: [f64; 3]) -> Self {
        Extent { width, above, below }
    }
}

impl From<Extent> for [f64; 3] {
    fn from(e: Extent) -> Self {
        [e.width, e.above, e.below]
    }
}

impl Hash for Extent {
    fn hash<H: Hasher>(&self, state: &mut H) {
        <[f64; 3]>::from(*self).map(f64::to_bits).hash(state);
    }
}

impl Extent {
    /// One line of plain text of this width at font size `size`.
    pub fn line(width: f64, size: f64) -> Self {
        Extent { width, above: size * 0.75, below: size * 0.25 }
    }

    /// How much further below its baseline it reaches than a line of plain
    /// text at `size` (negative: less far).
    pub(crate) fn lower(&self, size: f64) -> f64 {
        self.below - size * 0.25
    }

    fn scaled(self, k: f64) -> Self {
        Extent { width: self.width * k, above: self.above * k, below: self.below * k }
    }

    fn is_finite(&self) -> bool {
        <[f64; 3]>::from(*self).iter().all(|v| v.is_finite())
    }

    fn differs(&self, o: &Extent) -> bool {
        <[f64; 3]>::from(*self).iter().zip(<[f64; 3]>::from(*o)).any(|(a, b)| (a - b).abs() > TOLERANCE)
    }
}

/// A text as it is typeset: everything its extent depends on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Text<'a> {
    pub role: &'a str,
    /// "normal", "italic", "bold" or "bold-italic".
    pub style: &'a str,
    pub scope: u32,
    pub text: &'a str,
    pub markup: bool,
    /// More arguments for Typst's `text()`, as in [`TextItem::args`].
    pub args: &'a str,
    pub size: f64,
    /// It has an enclosure (see `render::Enclosure`), whose room below the
    /// baseline holds the descenders.
    pub framed: bool,
    /// What show rules can select it by (see `rules::Field`).
    pub fields: &'a [(&'static str, FieldValue)],
}

impl<'a> Text<'a> {
    /// Plain text in the upright, regular style.
    pub fn plain(role: &'a str, scope: u32, text: &'a str, size: f64) -> Self {
        Text { role, style: "normal", scope, text, markup: false, args: "", size, framed: false, fields: &[] }
    }

    /// The same text with these fields.
    pub fn with(self, fields: &'a [(&'static str, FieldValue)]) -> Self {
        Text { fields, ..self }
    }

    /// The same text in `style`.
    pub fn styled(self, style: &'a str) -> Self {
        Text { style, ..self }
    }

    /// The same text in an enclosure of this shape, if it draws one.
    pub fn enclosed(self, shape: &str) -> Self {
        Text { framed: crate::render::Enclosure::draws(shape), ..self }
    }

    /// A text of a line (`#line`, `#cresc`).
    pub fn line(role: &'a str, scope: u32, t: &'a crate::ast::LineText, size: f64) -> Self {
        Text { markup: t.markup, ..Text::plain(role, scope, &t.text, size) }
    }

    pub(crate) fn key(&self) -> Option<u128> {
        (!ESTIMATED.contains(&self.role)).then(|| hash128(&(self.role, self.style, self.scope, self.text, self.markup, self.args, self.size.to_bits(), self.framed, self.fields)))
    }

    pub fn estimate(&self) -> f64 {
        let bold = self.style.starts_with("bold");
        if self.markup { text_width(&markup_plain(self.text), self.size, bold) } else { text_width(self.text, self.size, bold) }
    }

    /// The extent as [`Text::estimate`] has it. The baseline of a block of
    /// lines is its first line's.
    fn guess(&self) -> Extent {
        let lines = crate::render::block_lines(self.role, self.text);
        let width = lines.iter().map(|l| Text { text: l.trim(), ..*self }.estimate()).fold(0.0, f64::max);
        let line = Extent::line(if lines.len() > 1 { width } else { self.estimate() }, self.size);
        Extent { below: line.below + (lines.len() - 1) as f64 * crate::render::LINE_PITCH * self.size, ..line }
    }

    /// The extent the host measured, if it did.
    pub fn measured(&self) -> Option<Extent> {
        let extents = current();
        let noting = LOOKUPS.with(|l| l.borrow().is_some());
        if extents.0.is_empty() && !noting {
            return None;
        }
        let key = self.key()?;
        LOOKUPS.with(|l| l.borrow_mut().as_mut().map(|l| l.insert(key)));
        extents.0.get(&key).copied()
    }

    /// The measured extent, else the estimate, in staff spaces.
    pub fn extent(&self) -> Extent {
        self.measured().unwrap_or_else(|| self.guess())
    }

    /// The width of [`Text::extent`].
    pub fn width(&self) -> f64 {
        self.extent().width
    }
}

/// The measured extents of a layout, by the key of their text.
#[derive(Clone, Default)]
pub(crate) struct Extents(Rc<HashMap<u128, Extent>>);

#[comemo::track]
impl Extents {
    pub fn get(&self, key: u128) -> Option<Extent> {
        self.0.get(&key).copied()
    }
}

impl Extents {
    /// Whether the text was measured.
    pub fn has(&self, key: u128) -> bool {
        self.0.contains_key(&key)
    }
}

thread_local! {
    /// The measured extents of the layout running on this thread.
    static EXTENTS: RefCell<Extents> = RefCell::default();
    /// The texts looked up in them, while that is noted.
    static LOOKUPS: RefCell<Option<BTreeSet<u128>>> = const { RefCell::new(None) };
}

/// The measured extents of the layout running on this thread.
pub(crate) fn current() -> Extents {
    EXTENTS.with(|w| w.borrow().clone())
}

/// Run `f` and return the texts whose measured extents it looked up, whether
/// or not they had one.
pub(crate) fn noting_lookups<R>(f: impl FnOnce() -> R) -> (R, BTreeSet<u128>) {
    LOOKUPS.with(|l| l.replace(Some(BTreeSet::new())));
    let r = f();
    let asked = LOOKUPS.with(|l| l.take());
    (r, asked.unwrap_or_default())
}

fn name(key: u128) -> String {
    format!("{key:032x}")
}

/// Run a layout with the measured extents of its options.
pub(crate) fn with_extents<R>(extents: &BTreeMap<String, Extent>, f: impl FnOnce() -> R) -> R {
    struct Restore(Extents);
    impl Drop for Restore {
        fn drop(&mut self) {
            EXTENTS.with(|w| std::mem::swap(&mut *w.borrow_mut(), &mut self.0));
        }
    }
    let map = extents.iter().filter_map(|(k, w)| Some((u128::from_str_radix(k, 16).ok()?, *w))).collect();
    let _restore = Restore(EXTENTS.with(|w| w.replace(Extents(Rc::new(map)))));
    f()
}

/// A drawn text's key among the host's measurements. `scope` is added to its
/// own: the scopes of a movement follow those of the movements before it.
fn request_key(t: &TextItem, scope: u32) -> Option<u128> {
    // Rules with fields give a text another scope once it is laid out.
    let own = t.laid_out_scope.unwrap_or(t.scope);
    Text { role: t.role, style: t.style, scope: own + scope, text: &t.text, markup: t.markup, args: &t.args, size: t.size, framed: t.enclosure.is_some(), fields: &t.fields }.key()
}

/// A score laid out by the estimates, to finish once its texts are measured.
pub(crate) struct Estimated {
    score: Built,
    laid: Arc<Laid>,
    /// The score built again with its long bars divided between systems,
    /// when the first layout found any (see [`crate::split_long_bars`]).
    split: Option<(Built, Arc<Laid>)>,
}

/// What a score is laid out with.
#[derive(Clone, Copy)]
pub(crate) struct Setting<'a> {
    pub style: &'a Style,
    pub page: &'a PageOut,
    /// Without measured extents.
    pub opts: &'a Options,
}

impl Setting<'_> {
    fn layout(&self, score: &Built) -> Arc<Laid> {
        crate::incremental::layout(score, self.style, self.page, self.opts)
    }

    /// The layout with the measured extents that matter to it, if any do.
    fn measured(&self, score: &Built, laid: &Laid, own: Option<BTreeMap<String, Extent>>) -> Output {
        let Some(own) = own else { return laid.out.clone() };
        with_extents(&own, || {
            // (Without the caches, the long way, which the tests compare with.)
            if laid.spaced_by(&current()) || crate::incremental::bypassed() {
                let opts = Options { text_extents: own.clone(), ..self.opts.clone() };
                return crate::incremental::layout(score, self.style, self.page, &opts).out.clone();
            }
            laid.redrawn(score, self.style, self.page, self.opts)
        })
    }
}

impl Estimated {
    /// Lay out `score`. `build` builds it again with other options.
    pub fn new(score: Built, with: Setting, build: impl FnOnce(&Options) -> Built) -> Self {
        let laid = with.layout(&score);
        let split = crate::split_long_bars(&laid.out, with.opts, build).map(|s| {
            let laid = with.layout(&s);
            (s, laid)
        });
        Estimated { score, laid, split }
    }

    /// The engraving with the host's measured extents where they differ from
    /// the estimates, and the score it shows. `scope` is where the score's
    /// rule scopes start in the output's.
    pub fn output(&self, with: Setting, extents: &BTreeMap<String, Extent>, scope: u32, build: impl FnOnce(&Options) -> Built) -> (Output, Built) {
        let own = differing(&self.laid.out, extents, scope);
        // Which bars are too long goes by the spacing, which few texts change.
        let respaced = own.as_ref().is_some_and(|own| with_extents(own, || self.laid.spaced_by(&current())));
        if let Some((score, laid)) = self.split.as_ref().filter(|_| !respaced) {
            return (with.measured(score, laid, differing(&laid.out, extents, scope)), score.clone());
        }
        let out = with.measured(&self.score, &self.laid, own);
        match respaced.then(|| crate::split_long_bars(&out, with.opts, build)).flatten() {
            Some(score) => {
                let laid = with.layout(&score);
                (with.measured(&score, &laid, differing(&laid.out, extents, scope)), score)
            }
            None => (out, self.score.clone()),
        }
    }
}

/// The measured extents of the texts of `out`, laid out by the estimates, by
/// the keys its layout asks for. `None` if none differs from its estimate.
///
/// Only this score's texts, so that a text changed in another movement leaves
/// this one's cached layout valid.
fn differing(out: &Output, extents: &BTreeMap<String, Extent>, scope: u32) -> Option<BTreeMap<String, Extent>> {
    if extents.is_empty() {
        return None;
    }
    let mut own = BTreeMap::new();
    let mut differs = false;
    for t in out.systems.iter().flat_map(|s| &s.texts) {
        let (Some((key, size)), Some(asked)) = (t.probe, request_key(t, scope)) else { continue };
        let Some(e) = extents.get(&name(asked)).filter(|e| e.is_finite()) else { continue };
        // An ossia staff is laid out at full size and then reduced.
        let e = e.scaled(size / t.size);
        differs |= e.differs(&Text { style: t.style, markup: t.markup, ..Text::plain(t.role, 0, &t.text, size) }.guess());
        own.insert(name(key), e);
    }
    differs.then_some(own)
}

/// The texts of an engraving for the host to measure, with what it needs to
/// typeset them (the same as in [`Output`]).
#[derive(Clone, Debug, Serialize)]
pub struct TextRequests {
    pub texts: Vec<TextRequest>,
    pub scopes: Vec<Vec<RuleOut>>,
    pub dynamics: BTreeMap<String, InlineGlyphs>,
    pub style: TextOnly,
    pub staff_space_mm: f64,
}

/// The part of the effective style that text is typeset with, where
/// [`Output::style`] has it.
#[derive(Clone, Debug, Serialize)]
pub struct TextOnly {
    pub text: crate::style::TextStyle,
}

/// One text to measure: the fields of a [`TextItem`] that its extent depends
/// on. Its extent goes in
/// [`Options::text_extents`](crate::Options::text_extents) under `key`.
#[derive(Clone, Debug, Serialize)]
pub struct TextRequest {
    pub key: String,
    pub text: String,
    pub size: f64,
    pub style: &'static str,
    pub role: &'static str,
    pub markup: bool,
    pub args: String,
    pub scope: u32,
    /// The text goes in an enclosure, whose room below the baseline holds the
    /// descenders: `below` is 0.25 em and what hangs below the baseline
    /// besides (a frame of a show rule), not the descenders.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub framed: bool,
}

/// The texts of `out` whose extent the engraver could only guess, each once.
/// `all`: every text whose layout uses its extent, for a host that typesets
/// text in fonts or styles of its own.
pub fn text_requests(out: &Output, all: bool) -> TextRequests {
    let mut seen = std::collections::HashSet::new();
    let defaults = crate::rules::defaults();
    let default_font = out.style.text.font == Style::default().text.font;
    let mut texts = vec![];
    let mut dynamics = BTreeMap::new();
    for sys in &out.systems {
        for t in &sys.texts {
            let Some(key) = request_key(t, 0) else { continue };
            if !all && default_font && estimate_holds(t, out.scopes.get(t.scope as usize).map_or(&[], |v| v), &defaults) {
                continue;
            }
            if seen.insert(key) {
                texts.push(TextRequest { key: name(key), text: t.text.clone(), size: t.size, style: t.style, role: t.role, markup: t.markup, args: t.args.clone(), scope: t.scope, framed: t.enclosure.is_some() });
            }
        }
        dynamics.extend(sys.dynamics.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    TextRequests { texts, scopes: out.scopes.clone(), dynamics, style: TextOnly { text: out.style.text.clone() }, staff_space_mm: out.page.staff_space_mm }
}

/// True if a text in the default font is as large as its estimate says: plain
/// ASCII, upright, and under no rule but the default ones that make a text
/// bold that the engraver takes to be bold.
fn estimate_holds(t: &TextItem, rules: &[RuleOut], defaults: &[RuleOut]) -> bool {
    let bold = t.style == "bold";
    !t.markup
        && t.args.is_empty()
        && (bold || t.style == "normal")
        && t.text.bytes().all(|b| (b' '..=b'~').contains(&b))
        && rules.iter().filter(|r| r.applies(t.role)).all(|r| bold && defaults.contains(r) && r.body.contains("weight: \"bold\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(text_extents: BTreeMap<String, Extent>) -> Options {
        Options { width: Some(100.0), text_extents, ..Default::default() }
    }

    fn engrave(src: &str, extents: BTreeMap<String, Extent>) -> Output {
        crate::engrave(src, &opts(extents)).unwrap()
    }

    /// Engrave as a host does, whose font gives a text the width `f`.
    fn measured(src: &str, f: impl Fn(&TextRequest) -> f64) -> Output {
        sized(src, |t| Extent::line(f(t), t.size))
    }

    /// Engrave as a host does that gives a text the extent `f`.
    fn sized(src: &str, f: impl Fn(&TextRequest) -> Extent) -> Output {
        let req = text_requests(&engrave(src, BTreeMap::new()), false);
        engrave(src, req.texts.iter().map(|t| (t.key.clone(), f(t))).collect())
    }

    fn y(out: &Output, text: &str) -> f64 {
        out.systems.iter().flat_map(|s| s.texts.iter().map(|t| (t, s.staves[0]))).find(|(t, _)| t.text == text).map(|(t, mid)| t.y - mid).unwrap()
    }

    #[test]
    fn only_guesses_are_measured() {
        let asked = |src: &str| text_requests(&engrave(src, BTreeMap::new()), false).texts.into_iter().map(|t| t.text).collect::<Vec<_>>();
        assert_eq!(asked("#tempo(4=60)[Lento] #part(violin)[ c4^\"dolce\" d e f ]"), Vec::<String>::new());
        assert_eq!(asked("#part(violin)[ c4^\"dolce\" d^\"più\" e^#markup[*arco*] f^#markup(style: \"italic\")[sul G] ]").len(), 3);
        assert_eq!(asked("#part(violin)[ #show markup: set text(tracking: 1pt)\n c4^\"dolce\" d e f ]"), ["dolce"]);
        assert_eq!(asked("#set text(font: \"EB Garamond\")\n#tempo[Lento] #part(violin)[ c4^\"dolce\" d e f #lyrics[ a b c d ] ]"), ["dolce", "Lento"]);
        let out = engrave("#part(violin)[ c4^\"dolce\" d e f ]", BTreeMap::new());
        assert_eq!(text_requests(&out, true).texts.len(), 1, "a host with its own fonts measures them all");
    }

    #[test]
    fn staff_texts_stack_by_their_measured_width() {
        let src = "#part(violin)[ b4^#markup[#wide] b^#markup[x] b b ]";
        let level = |o: &Output| (y(o, "#wide") - y(o, "x")).abs() < 0.01;
        assert!(level(&measured(src, |_| 1.0)));
        let wide = measured(src, |t| if t.text == "#wide" { 30.0 } else { 1.0 });
        assert!(y(&wide, "x") < y(&wide, "#wide") - 1.0, "the second text clears the first");
        // The other way: markup estimated too wide leaves no gap.
        let src = "#part(violin)[ b4^#markup[#hide[a long text not shown]] b^#markup[x] b b ]";
        let hidden = "#hide[a long text not shown]";
        let est = engrave(src, BTreeMap::new());
        assert!(y(&est, "x") < y(&est, hidden) - 1.0);
        let real = measured(src, |_| 1.0);
        assert!((y(&real, "x") - y(&real, hidden)).abs() < 0.01);
    }

    #[test]
    fn system_texts_follow_a_measured_tempo() {
        let src = "#set text(font: \"Wide\")\n#global[ #tempo[Lento] #markup[x] s1 ]\n#part(violin)[ c1 ]";
        let x = |o: &Output, s: &str| o.systems[0].texts.iter().find(|t| t.text == s).unwrap().x;
        let out = measured(src, |t| if t.text == "Lento" { 40.0 } else { 1.0 });
        assert!(x(&out, "x") >= x(&out, "Lento") + 40.0, "{} {}", x(&out, "Lento"), x(&out, "x"));
    }

    #[test]
    fn movements_find_their_widths() {
        let m = |t: &str| format!("#movement[ #part(violin)[ #show markup: set text(tracking: {t})\n b4^\"wide\" b^\"x\" b b |. ] ]\n");
        let src = format!("{}{}", m("0pt"), m("9pt"));
        // The same text in two movements, under different rules.
        let out = measured(&src, |t| if t.text == "wide" && t.scope > 2 { 30.0 } else { 1.0 });
        let gap = |s: &crate::SystemOut| {
            let y = |n: &str| s.texts.iter().find(|t| t.text == n).unwrap().y;
            y("wide") - y("x")
        };
        assert!(gap(&out.systems[0]).abs() < 0.01 && gap(&out.systems[1]) > 1.0, "{} {}", gap(&out.systems[0]), gap(&out.systems[1]));
    }

    #[test]
    fn reduced_ossia_texts_keep_their_measured_width() {
        let src = "#part(violin)[ b4 b b b #ossia[ b4^#markup[#wide] b^#markup[x] b b ] | b1 ]";
        let raised = |w: f64| {
            let o = measured(src, |t| if t.text == "#wide" { w } else { 0.5 });
            y(&o, "x") < y(&o, "#wide") - 0.5
        };
        assert!(raised(30.0) && !raised(0.5));
    }

    /// A text in a frame that reaches `d` further up and down than its line.
    fn framed(t: &TextRequest, d: f64) -> Extent {
        let e = Extent::line(2.0, t.size);
        Extent { above: e.above + d, below: e.below + d, ..e }
    }

    #[test]
    fn tall_texts_move_away_from_the_music() {
        let at = |src: &str, text: &str, d: f64| y(&sized(src, |t| framed(t, if t.text == text { d } else { 0.0 })), text);
        // Above the staff a text rises by what hangs below its baseline, and
        // below it falls by what stands above.
        let rule = "#show markup: box.with(inset: 3pt)\n";
        for (src, dir) in [("b4^\"x\" b b b", -1.0), ("b4_\"x\" b b b", 1.0)] {
            let src = format!("{rule}#part(violin)[ {src} ]");
            assert!((at(&src, "x", 2.0) - at(&src, "x", 0.0) - 2.0 * dir).abs() < 1e-6, "{src}");
        }
        for (src, text, dir) in [
            ("#show tempo: box.with(inset: 3pt)\n#tempo[Lento] #part(violin)[ b1 ]", "Lento", -1.0),
            ("#show mark: box.with(inset: 3pt)\n#part(violin)[ #mark b1 ]", "A", -1.0),
            ("#show mark: box.with(inset: 3pt)\n#part(violin)[ #mark(enclosure: none) b1 ]", "A", -1.0),
            ("#show system-text: box.with(inset: 3pt)\n#global[ #markup[x] s1 ]\n#part(violin)[ b1 ]", "x", -1.0),
            ("#show system-text: box.with(inset: 3pt)\n#global[ s1_\"x\" ]\n#part(violin)[ b1 ]", "x", 1.0),
        ] {
            assert!((at(src, text, 2.0) - at(src, text, 0.0) - 2.0 * dir).abs() < 1e-6, "{src}");
        }
    }

    #[test]
    fn tall_texts_clear_each_other_and_the_next_staff() {
        let src = "#show markup: set text(size: 3em)\n#tempo[Allegro molto] #part(violin)[ b4^\"x\" b b b ] #part(viola)[ c4^\"z\" c c c ]";
        let out = |d: f64| sized(src, |t| framed(t, d));
        let (flat, tall) = (out(0.0), out(3.0));
        // The tempo mark goes above the staff text's top.
        let top = |o: &Output, d: f64| y(o, "x") - 0.75 * o.systems[0].texts.iter().find(|t| t.text == "x").unwrap().size - d;
        assert!(y(&tall, "Allegro molto") < top(&tall, 3.0), "{} {}", y(&tall, "Allegro molto"), top(&tall, 3.0));
        let apart = |o: &Output| o.systems[0].staves[1] - o.systems[0].staves[0];
        assert!(apart(&tall) > apart(&flat) + 3.0, "the staves make room for the viola's text");
        assert!(tall.systems[0].height > flat.systems[0].height + 6.0);
    }

    #[test]
    fn tall_line_texts_move_their_line() {
        let src = "#show line: set text(size: 3em)\n#part(violin)[ #line(text: \"rit.\")[ b4 b b b ] ]";
        let at = |d: f64| y(&sized(src, |t| framed(t, d)), "rit.");
        assert!((at(2.0) - at(0.0) + 2.0).abs() < 1e-6, "{} {}", at(0.0), at(2.0));
    }

    #[test]
    fn extents_are_json_triples() {
        let e: Extent = serde_json::from_str("[3.0, 1.2, 0.4]").unwrap();
        assert_eq!(e, Extent { width: 3.0, above: 1.2, below: 0.4 });
        assert_eq!(serde_json::to_string(&e).unwrap(), "[3.0,1.2,0.4]");
    }

    #[test]
    fn widths_near_the_estimate_change_nothing() {
        let src = "#part(violin)[ c''4^#markup[ab] d e f ]";
        let est = engrave(src, BTreeMap::new());
        let out = measured(src, |t| text_width("ab", t.size, false) + 0.01);
        assert_eq!(est.systems[0].svg, out.systems[0].svg);
    }
}
