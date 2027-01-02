//! Real widths and heights of text for layout.
//!
//! The engraver has no text fonts: it estimates a text's width from the
//! advance widths of Noto Serif ([`text_width`]), and its height from its size.
//! That is right for plain text in the default font, and a guess for
//! everything else: another font, italics, Typst markup (`#smallcaps[…]`,
//! `#h(1em)`, nested functions), and show rules that change the size, put the
//! text in a frame or replace it. Only the host, Typst, can tell how much room
//! those take ([`Extent`]). So a host that
//! wants texts to clear each other goes in two steps:
//!
//! 1. Have the score evaluated ([`crate::outline_project`]), and ask
//!    [`text_requests`] which of its texts to measure: those whose estimate
//!    cannot be relied on. Nothing is spaced or drawn for this.
//! 2. Measure them as they will be typeset, and engrave with the extents in
//!    [`Options::text_extents`](crate::Options::text_extents).
//!
//! The score is parsed and evaluated for the first step, and spaced, broken
//! into systems and drawn for the second, each once.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::incremental::hash128;
use crate::render::{markup_plain, text_width, InlineGlyphs, Output, TextItem};
use crate::rules::{FieldValue, RuleOut};
use crate::style::Style;

/// Roles whose layout does not use measured extents: the spacing of the music
/// is worked out from estimates (the words of figured bass), or the text is a
/// few digits or letters.
const ESTIMATED: &[&str] = &[
    "figured-bass", "measure-number", "tuplet", "count", "tab", "tuning", "volta", "ottava", "fingering", "pluck", "string-number", "bend", "slide", "slur-letter", "tacet",
];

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

    /// A chord symbol, numeral or figures.
    pub(crate) fn symbol(d: &'a crate::chord_symbols::Drawn, size: f64, scope: u32) -> Self {
        Text { markup: true, ..Text::plain(d.kind.role(), scope, &d.markup, size) }
    }

    /// Its name among the measured texts, if its layout uses its real extent.
    pub(crate) fn key(&self) -> Option<u128> {
        (!self.text.is_empty() && !ESTIMATED.contains(&self.role)).then(|| hash128(&(self.role, self.style, self.scope, self.text, self.markup, self.args, self.size.to_bits(), self.framed, self.fields)))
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
        #[cfg(debug_assertions)]
        self.assert_listed();
        let extents = current();
        let noting = LOOKUPS.with(|l| l.borrow().is_some());
        if extents.0.is_empty() && !noting {
            return None;
        }
        let key = self.key()?;
        LOOKUPS.with(|l| l.borrow_mut().as_mut().map(|l| l.insert(key)));
        extents.0.get(&key).copied()
    }

    /// Stop at a text that the host was not asked to measure: it has to be in
    /// `layout::texts` too.
    #[cfg(debug_assertions)]
    fn assert_listed(&self) {
        LISTED.with(|l| {
            if let (Some(l), Some(key)) = (&*l.borrow(), self.key()) {
                assert!(l.contains(&key), "a text to measure that `layout::texts` does not list: {self:?}");
            }
        });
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

thread_local! {
    /// The measured extents of the layout running on this thread.
    static EXTENTS: RefCell<Extents> = RefCell::default();
    /// The texts that were to be measured, while a layout is checked.
    #[cfg(debug_assertions)]
    static LISTED: RefCell<Option<BTreeSet<u128>>> = const { RefCell::new(None) };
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

/// Lay out with `f` a score whose texts to measure are `texts`, and with debug
/// assertions check that it asks for no others.
pub(crate) fn checking_lookups<R>(texts: &[TextItem], f: impl FnOnce() -> R) -> R {
    #[cfg(debug_assertions)]
    LISTED.with(|l| l.replace(Some(texts.iter().filter_map(|t| Some(t.probe?.0)).collect())));
    let _ = texts;
    let r = f();
    #[cfg(debug_assertions)]
    LISTED.with(|l| l.take());
    r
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

/// The host's measured extents of a score's `texts`, by the keys its layout
/// asks for. `scope` is where the score's rule scopes start in the output's.
///
/// Only this score's texts, so that a text changed in another movement leaves
/// this one's cached layout valid.
pub(crate) fn extents_of(texts: &[TextItem], extents: &BTreeMap<String, Extent>, scope: u32) -> BTreeMap<String, Extent> {
    if extents.is_empty() {
        return BTreeMap::new();
    }
    let measured = |t: &TextItem| {
        let ((key, size), asked) = (t.probe?, request_key(t, scope)?);
        let e = extents.get(&name(asked)).filter(|e| e.is_finite())?;
        // An ossia staff is laid out at full size and then reduced.
        Some((name(key), e.scaled(size / t.size)))
    };
    texts.iter().filter_map(measured).collect()
}

/// The texts of an engraving for the host to measure, with what it needs to
/// typeset them (the same as in [`Output`]).
#[derive(Clone, Debug, Serialize)]
pub struct TextRequests {
    pub texts: Vec<TextRequest>,
    pub scopes: Vec<Vec<RuleOut>>,
    pub dynamics: BTreeMap<String, InlineGlyphs>,
    /// The music font's glyphs in chord symbols and numerals.
    pub glyphs: BTreeMap<String, InlineGlyphs>,
    pub style: TextOnly,
    pub staff_space_mm: f64,
    /// The blocks whose definitions the texts may use (see [`Output::typst`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub typst: Vec<crate::embed::TypstOut>,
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

/// The texts of `out`, an outline or an engraving, whose extent the engraver
/// could only guess, each once.
/// `all`: every text whose layout uses its extent, for a host that typesets
/// text in fonts or styles of its own.
pub fn text_requests(out: &Output, all: bool) -> TextRequests {
    let mut seen = std::collections::HashSet::new();
    let defaults = crate::rules::defaults();
    let default_font = out.style.text.font == Style::default().text.font;
    let mut texts = vec![];
    let (mut dynamics, mut glyphs) = (BTreeMap::new(), BTreeMap::new());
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
        glyphs.extend(sys.glyphs.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    TextRequests { texts, scopes: out.scopes.clone(), dynamics, glyphs, style: TextOnly { text: out.style.text.clone() }, staff_space_mm: out.page.staff_space_mm, typst: out.typst.clone() }
}

/// True if a text in the default font is as large as its estimate says: plain
/// ASCII, upright, and under no rule but the default ones that make a text
/// bold that the engraver takes to be bold; or a chord symbol or numeral under
/// no rule.
fn estimate_holds(t: &TextItem, rules: &[RuleOut], defaults: &[RuleOut]) -> bool {
    let bold = t.style == "bold";
    let symbol = crate::ast::SymbolKind::is_role(t.role);
    (!t.markup || symbol)
        && t.args.is_empty()
        && (bold || t.style == "normal")
        && (symbol || t.text.bytes().all(|b| (b' '..=b'~').contains(&b)))
        && rules.iter().filter(|r| r.applies(t.role)).all(|r| bold && defaults.contains(r) && r.body.contains("weight: \"bold\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;

    fn opts(text_extents: BTreeMap<String, Extent>) -> Options {
        Options { width: Some(100.0), text_extents, ..Default::default() }
    }

    fn engrave(src: &str, extents: BTreeMap<String, Extent>) -> Output {
        crate::engrave(src, &opts(extents)).unwrap()
    }

    fn outline(src: &str) -> Output {
        crate::outline_project(src, &crate::source::no_loader, &opts(BTreeMap::new())).unwrap()
    }

    /// Engrave as a host does, whose font gives a text the width `f`.
    fn measured(src: &str, f: impl Fn(&TextRequest) -> f64) -> Output {
        sized(src, |t| Extent::line(f(t), t.size))
    }

    /// Engrave as a host does that gives a text the extent `f`.
    fn sized(src: &str, f: impl Fn(&TextRequest) -> Extent) -> Output {
        let req = text_requests(&outline(src), false);
        engrave(src, req.texts.iter().map(|t| (t.key.clone(), f(t))).collect())
    }

    fn y(out: &Output, text: &str) -> f64 {
        out.systems.iter().flat_map(|s| s.texts.iter().map(|t| (t, s.staves[0]))).find(|(t, _)| t.text == text).map(|(t, mid)| t.y - mid).unwrap()
    }

    #[test]
    fn only_guesses_are_measured() {
        let asked = |src: &str| text_requests(&outline(src), false).texts.into_iter().map(|t| t.text).collect::<Vec<_>>();
        assert_eq!(asked("#tempo(4=60)[Lento] #part(violin)[ c4^\"dolce\" d e f ]"), Vec::<String>::new());
        assert_eq!(asked("#part(violin)[ c4^\"dolce\" d^\"più\" e^#markup[*arco*] f^#markup(style: \"italic\")[sul G] ]").len(), 3);
        assert_eq!(asked("#part(violin)[ #show markup: set text(tracking: 1pt)\n c4^\"dolce\" d e f ]"), ["dolce"]);
        assert_eq!(asked("#set text(font: \"EB Garamond\")\n#tempo[Lento] #part(violin)[ c4^\"dolce\" d e f #lyrics[ a b c d ] ]"), ["a", "dolce", "b", "c", "d", "Violin", "Lento"]);
        // Chord symbols are markup, but of the engraver's own.
        let sung = "#chords[ C#m7b5 s1 ] #part(soprano)[ c4 d e f #lyrics[ one, two three four ] ]";
        assert_eq!(asked(sung), Vec::<String>::new());
        assert_eq!(asked(&format!("#show chords: set text(weight: \"bold\")\n{sung}")).len(), 1);
        assert_eq!(asked("#part(soprano)[ c4 d e f #lyrics[ für two three four ] ]"), ["für"]);
        let out = outline("#part(violin)[ c4^\"dolce\" d e f ]");
        assert_eq!(text_requests(&out, true).texts.len(), 2, "a host with its own fonts measures them all");
    }

    #[test]
    fn lyrics_chords_and_names_take_their_measured_width() {
        let src = "#set text(font: \"EB Garamond\")\n#chords[ C s4 G7 s2. ]\n#part(soprano, name: \"Solo\")[ c4 d e f #lyrics[ one \"two,\" three~four five ] ]\n#part(alto)[ c1 ]";
        // The distance between two notes' texts, and where the staves start.
        let gap = |o: &Output, a: &str, b: &str| {
            let x = |s: &str| o.systems[0].texts.iter().find(|t| t.text.contains(s)).unwrap().x;
            x(b) - x(a)
        };
        let guess = |r: &TextRequest| crate::render::text_width(&r.text, r.size, false);
        let plain = measured(src, guess);
        for (role, a, b) in [("lyric", "one", "two"), ("lyric", "three", "four"), ("chord", "C", "G")] {
            let wide = measured(src, |r| if r.role == role && (r.text.contains(a) || r.text.contains(b)) { 20.0 } else { guess(r) });
            assert!(gap(&wide, a, b) >= 20.0 && gap(&plain, a, b) < 20.0, "{role} {a}: {}", gap(&wide, a, b));
        }
        let wide = measured(src, |r| if r.role == "name" { 30.0 } else { guess(r) });
        let x = |o: &Output| o.systems[0].texts.iter().find(|t| t.role == "name").unwrap().x;
        assert!((x(&wide) - 30.0).abs() < 1.0 && x(&plain) < 15.0, "{}", x(&wide));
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
}
